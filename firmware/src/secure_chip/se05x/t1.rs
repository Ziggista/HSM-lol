//! T=1 over I2C as NXP's UM11225 has it: one frame per I2C write, and the
//! chip leaves its address unanswered until it has something to say.
//!
//! ```text
//! NAD (5A out, A5 in) | PCB | LEN | INF (0..=254) | CRC-16, low byte first
//! ```
//!
//! Commands go out in one frame, which is enough for all that this driver
//! sends; answers may come in several.

use super::{Bus, NoAnswer};

/// Longest command.
pub const MAX_INF: usize = 254;
const FRAME: usize = 3 + MAX_INF + 2;
const TO_CHIP: u8 = 0x5A;
const FROM_CHIP: u8 = 0xA5;

const S: u8 = 0xC0;
const S_ANSWER: u8 = 0x20;
const S_WAIT: u8 = 0x03;
/// Interface reset: both sides start counting at 0.
const S_RESET: u8 = 0x0F;
const R: u8 = 0x80;
const MORE: u8 = 0x20;

/// Attempts at one frame before the link is given up.
const RETRIES: u32 = 4;
/// The chip has 1 s for a frame (its BWT), or it asks for more time.
const POLLS: u32 = 2_000;
/// While it isn't known whether there is a chip at all.
const PROBE_POLLS: u32 = 100;
/// Requests for more time in one command, about 1 s each.
const MAX_WAITS: u32 = 60;

pub fn crc(data: &[u8]) -> [u8; 2] {
    let mut c = 0xFFFFu16;
    for &b in data {
        c ^= u16::from(b);
        for _ in 0..8 {
            c = (c >> 1) ^ (0x8408 * (c & 1));
        }
    }
    (!c).to_le_bytes()
}

#[derive(Default)]
pub struct T1 {
    /// Number of the next I-block out, and of the next one in.
    out: u8,
    next: u8,
}

enum Frame<'a> {
    I { n: u8, more: bool, inf: &'a [u8] },
    R { n: u8 },
    S { code: u8, inf: &'a [u8] },
}

impl T1 {
    /// Bring the link up from any state.
    pub fn open<B: Bus>(bus: &mut B) -> Result<Self, NoAnswer> {
        let mut buf = [0u8; FRAME];
        for _ in 0..RETRIES {
            // An answer that an earlier command left behind is read here
            // and dropped.
            send(bus, S | S_RESET, &[])?;
            for _ in 0..3 {
                match receive(bus, &mut buf, PROBE_POLLS) {
                    Ok(Frame::S { code, .. }) if code == S_ANSWER | S_RESET => {
                        return Ok(Self::default())
                    }
                    Ok(_) => {}
                    Err(NoAnswer) => break,
                }
            }
        }
        Err(NoAnswer)
    }

    /// Send a command and read its answer into `rx`.
    pub fn transceive<B: Bus>(
        &mut self,
        bus: &mut B,
        tx: &[u8],
        rx: &mut [u8],
    ) -> Result<usize, NoAnswer> {
        if tx.is_empty() || tx.len() > MAX_INF {
            return Err(NoAnswer);
        }
        let mut buf = [0u8; FRAME];
        let (mut len, mut errors, mut waits) = (0, 0, 0);
        // What was sent last, to repeat on request.
        let mut ack = None;
        send(bus, self.out << 6, tx)?;
        loop {
            match receive(bus, &mut buf, POLLS) {
                Ok(Frame::I { n, more, inf }) if n == self.next => {
                    rx.get_mut(len..len + inf.len())
                        .ok_or(NoAnswer)?
                        .copy_from_slice(inf);
                    len += inf.len();
                    self.next ^= 1;
                    if !more {
                        self.out ^= 1;
                        return Ok(len);
                    }
                    errors = 0;
                    ack = Some(R | (self.next << 4));
                    send(bus, R | (self.next << 4), &[])?;
                }
                Ok(Frame::S { code: S_WAIT, inf }) if waits < MAX_WAITS => {
                    waits += 1;
                    crate::secure_chip::busy();
                    let mut multiplier = [1u8];
                    if let [m] = inf {
                        multiplier = [*m];
                    }
                    send(bus, S | S_ANSWER | S_WAIT, &multiplier)?;
                }
                // The chip missed our last frame.
                Ok(Frame::R { n }) if errors < RETRIES => {
                    errors += 1;
                    match ack {
                        None if n == self.out => send(bus, self.out << 6, tx)?,
                        Some(a) => send(bus, a, &[])?,
                        None => send(bus, R | (self.next << 4) | 2, &[])?,
                    }
                }
                Err(NoAnswer) | Ok(Frame::I { .. }) if errors < RETRIES => {
                    errors += 1;
                    send(bus, R | (self.next << 4) | 2, &[])?;
                }
                _ => return Err(NoAnswer),
            }
        }
    }
}

fn send<B: Bus>(bus: &mut B, pcb: u8, inf: &[u8]) -> Result<(), NoAnswer> {
    let mut f = zeroize::Zeroizing::new([0u8; FRAME]);
    let n = 3 + inf.len();
    f[..3].copy_from_slice(&[TO_CHIP, pcb, inf.len() as u8]);
    f[3..n].copy_from_slice(inf);
    let c = crc(&f[..n]);
    f[n..n + 2].copy_from_slice(&c);
    // A chip that was asleep needs up to 5 ms to answer its address.
    for _ in 0..8 {
        if bus.write(&f[..n + 2]).is_ok() {
            return Ok(());
        }
        bus.sleep_ms(5);
    }
    Err(NoAnswer)
}

/// The next frame with a good CRC.
fn receive<'a, B: Bus>(
    bus: &mut B,
    f: &'a mut [u8; FRAME],
    polls: u32,
) -> Result<Frame<'a>, NoAnswer> {
    let mut left = polls;
    loop {
        left = left.checked_sub(1).ok_or(NoAnswer)?;
        if left % 256 == 0 {
            crate::secure_chip::busy();
        }
        bus.sleep_ms(1);
        if bus.read(&mut f[..2]).is_err() {
            continue;
        }
        if f[0] == FROM_CHIP {
            break;
        }
        if f[1] == FROM_CHIP {
            f[0] = FROM_CHIP;
            bus.read(&mut f[1..2]).map_err(|_| NoAnswer)?;
            break;
        }
    }
    bus.read(&mut f[2..3]).map_err(|_| NoAnswer)?;
    let end = 3 + usize::from(f[2]);
    if end + 2 > FRAME {
        return Err(NoAnswer);
    }
    bus.read(&mut f[3..end + 2]).map_err(|_| NoAnswer)?;
    if crc(&f[..end]) != f[end..end + 2] {
        return Err(NoAnswer);
    }
    let (pcb, inf) = (f[1], &f[3..end]);
    Ok(match pcb >> 6 {
        0 | 1 => Frame::I {
            n: pcb >> 6,
            more: pcb & MORE != 0,
            inf,
        },
        2 => Frame::R { n: pcb >> 4 & 1 },
        _ => Frame::S {
            code: pcb & 0x3F,
            inf,
        },
    })
}

#[test]
fn crc_matches_the_standard_check_value() {
    // CRC-16/X-25 of "123456789" is 906E.
    assert_eq!(crc(b"123456789"), [0x6E, 0x90]);
}
