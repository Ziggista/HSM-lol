//! Puts the first loader and firmware onto a family 6 ball board.
//!
//! ST's own loader reaches only the 64 KB inside the chip, and the firmware
//! belongs on the 64 MB flash outside.  So the PC (`tools/python/
//! first_load.py`) has ST's loader put this program into RAM and start it,
//! over `SERIAL USB`, and then sends it both parts.
//!
//! It writes to the firmware's megabyte on the 64 MB flash and to the
//! loader's six sectors inside the chip, sets the option word that says how
//! the chip's memory is shared out, and writes **nothing else**: keys, the
//! backup chips, the version log and the other option bytes stay as they are.  It
//! judges no image; the loader does that at every start.
//!
//! # On the wire
//! 115200 baud, 8 bits, no parity.  The PC asks, this answers:
//! ```text
//! A5 5A | command | argument u32 | length u16 | data   | CRC-32 of all from command
//! A5    | status  |                length u8  | data   | CRC-32 of all from status
//! ```
//! Numbers are little-endian.  A damaged or cut question gets [`AGAIN`], and
//! each one may be asked twice.
#![no_std]
#![no_main]

use cortex_m_rt::{entry, exception};
use hw_h7::mpu::{window, Window};
use hw_h7::xspi::Flash;
use hw_h7::{flash::Internal, locks, serial, start as chip, watchdog};
use pico2hsm_u5boot::flash::{PageFlash, PAGE, QUAD};
use pico2hsm_u5boot::outside::{IMAGE_AT, IMAGE_MAX, LOADER_PAGES, SECTOR, VERSION};
use pico2hsm_u5boot::version::single;

const DONE: u8 = 0;
/// It was there already; nothing was written.
const SAME: u8 = 1;
const AGAIN: u8 = 2;
/// No such command, or an address that isn't this program's to write.
const REFUSED: u8 = 3;
/// The memory didn't take it, or reads back as something else.
const FAILED: u8 = 4;

/// Of these questions and answers.
const VERSION_OF_TALK: u8 = 2;
const PAGE_LEN: usize = PAGE as usize;

/// CRC-32 as zlib counts it.
struct Crc(u32);
impl Crc {
    fn add(&mut self, data: &[u8]) {
        for &b in data {
            self.0 ^= u32::from(b);
            for _ in 0..8 {
                self.0 = self.0 >> 1 ^ 0xEDB8_8320 * (self.0 & 1);
            }
        }
    }
}
fn crc(parts: &[&[u8]]) -> u32 {
    let mut c = Crc(!0);
    for p in parts {
        c.add(p);
    }
    !c.0
}

fn answer(status: u8, data: &[u8]) {
    let head = [0xA5, status, data.len() as u8];
    let code = crc(&[&head[1..], data]).to_le_bytes();
    for b in head.iter().chain(data).chain(&code) {
        serial::send(*b);
    }
}

// ─── The 64 MB flash ─────────────────────────────────────────────────────────

/// Long enough for the slowest sector erase, 400 ms.
fn settled(f: &mut Flash) -> bool {
    for _ in 0..100_000 {
        let mut s = [0xFF];
        if f.answer(0x05, &mut s) && s[0] & 1 == 0 {
            return true;
        }
        watchdog::feed();
        cortex_m::asm::delay(4_000);
    }
    false
}

/// Maker, kind and size.
fn who(f: &mut Flash) -> [u8; 3] {
    // Out of whatever a cut start left it in.
    let _ = f.send(0xAB, None, &[]);
    cortex_m::asm::delay(40_000);
    let _ = f.send(0x66, None, &[]) && f.send(0x99, None, &[]);
    cortex_m::asm::delay(40_000);
    let mut id = [0; 3];
    let _ = settled(f) && f.answer(0x9F, &mut id);
    id
}

fn change(f: &mut Flash, op: u8, at: u32, data: &[u8]) -> bool {
    settled(f) && f.send(0x06, None, &[]) && f.send(op, Some(at), data) && settled(f)
}

fn holds(f: &mut Flash, at: u32, data: &[u8]) -> bool {
    let mut back = [0; 256];
    data.chunks(256).enumerate().all(|(i, c)| {
        let back = &mut back[..c.len()];
        f.read_plain(at + 256 * i as u32, back) && *back == *c
    })
}

fn put_sector(f: &mut Flash, sector: u32, data: &[u8]) -> u8 {
    if sector >= IMAGE_MAX / SECTOR as u32 || data.len() != SECTOR {
        return REFUSED;
    }
    let at = IMAGE_AT + sector * SECTOR as u32;
    if !settled(f) {
        return FAILED;
    }
    if holds(f, at, data) {
        return SAME;
    }
    let ok = change(f, 0x21, at, &[])
        && data
            .chunks(256)
            .enumerate()
            .filter(|(_, c)| c.iter().any(|&b| b != 0xFF))
            .all(|(i, c)| change(f, 0x12, at + 256 * i as u32, c))
        && holds(f, at, data);
    if ok {
        DONE
    } else {
        FAILED
    }
}

// ─── The flash inside ────────────────────────────────────────────────────────

fn page_holds(page: u32, data: &[u8]) -> bool {
    let mut back = [0; 256];
    data.chunks(256).enumerate().all(|(i, c)| {
        let back = &mut back[..c.len()];
        Internal.read(page * PAGE + 256 * i as u32, back) && *back == *c
    })
}

fn put_page(page: u32, data: &[u8]) -> u8 {
    if page >= LOADER_PAGES || data.len() != PAGE_LEN {
        return REFUSED;
    }
    if page_holds(page, data) {
        return SAME;
    }
    let ok = Internal.erase(page)
        && data.chunks(QUAD).enumerate().all(|(i, q)| {
            let Ok(q) = <&[u8; QUAD]>::try_from(q) else {
                return false;
            };
            *q == [0xFF; QUAD] || Internal.program(page * PAGE + (i * QUAD) as u32, q)
        })
        && page_holds(page, data);
    if ok {
        DONE
    } else {
        FAILED
    }
}

// ─── Questions ───────────────────────────────────────────────────────────────

/// What the board is, for the PC to judge.
fn about(f: &mut Flash) {
    let mut b = [0u8; 18];
    b[0] = VERSION_OF_TALK;
    b[1] = locks::read().closed.into();
    b[2..5].copy_from_slice(&who(f));
    // Bit 0: a key store was here once.
    let mut first = [0; 8];
    b[5] = (0..32u32)
        .any(|s| f.read_plain((512 + s) * SECTOR as u32, &mut first) && first == *b"HSM6ROOT")
        as u8;
    b[6..10].copy_from_slice(&single::floor(&Internal, VERSION).to_le_bytes());
    b[10..].copy_from_slice(&hw_h7::chip_id().to_le_bytes());
    answer(DONE, &b);
}

/// CRC-32 of the first `len` bytes of the image, from the flash itself.
fn check(f: &mut Flash, len: u32) {
    if len > IMAGE_MAX {
        return answer(REFUSED, &[]);
    }
    let (mut c, mut buf, mut at) = (Crc(!0), [0; 256], 0);
    while at < len {
        let n = (len - at).min(256) as usize;
        watchdog::feed();
        if !f.read_plain(IMAGE_AT + at, &mut buf[..n]) {
            return answer(FAILED, &[]);
        }
        c.add(&buf[..n]);
        at += n as u32;
    }
    answer(DONE, &(!c.0).to_le_bytes());
}

/// The next question whose start was seen: its head, and how much data it
/// has if it is whole.
fn listen(head: &mut [u8; 7], data: &mut [u8; PAGE_LEN]) -> Option<usize> {
    loop {
        watchdog::feed();
        if serial::receive() == Some(0xA5) && serial::receive() == Some(0x5A) {
            break;
        }
    }
    for b in &mut *head {
        *b = serial::receive()?;
    }
    let len = usize::from(u16::from_le_bytes([head[5], head[6]]));
    let data = data.get_mut(..len)?;
    for b in &mut *data {
        *b = serial::receive()?;
    }
    let mut code = [0; 4];
    for b in &mut code {
        *b = serial::receive()?;
    }
    (crc(&[head, data]) == u32::from_le_bytes(code)).then_some(len)
}

#[entry]
fn main() -> ! {
    window(Window::Shut);
    // As a reset leaves them: what ST's loader used is unknown.
    chip::after_another();
    chip::ports();
    chip::clocks();
    serial::open();
    let mut f = Flash::open();
    let (mut head, mut data) = ([0; 7], [0; PAGE_LEN]);
    chip::red(true);
    loop {
        let Some(len) = listen(&mut head, &mut data) else {
            // Wait for the line to fall quiet, so that the rest of a cut
            // question isn't taken for a new one.
            while serial::receive().is_some() {}
            answer(AGAIN, &[]);
            continue;
        };
        let arg = u32::from_le_bytes([head[1], head[2], head[3], head[4]]);
        let data = &data[..len];
        match head[0] {
            b'I' => about(&mut f),
            b'S' => answer(put_sector(&mut f, arg, data), &[]),
            b'L' => answer(put_page(arg, data), &[]),
            b'C' => check(&mut f, arg),
            b'O' if locks::read().memory => answer(SAME, &[]),
            b'O' => answer(if locks::share_memory() { DONE } else { FAILED }, &[]),
            b'R' => {
                answer(DONE, &[]);
                serial::finish();
                cortex_m::peripheral::SCB::sys_reset()
            }
            _ => answer(REFUSED, &[]),
        }
    }
}

/// The light stays red and the PC gets no answer.
#[exception]
unsafe fn HardFault(_: &cortex_m_rt::ExceptionFrame) -> ! {
    loop {
        watchdog::feed();
    }
}

#[panic_handler]
fn panic(_: &core::panic::PanicInfo<'_>) -> ! {
    loop {
        watchdog::feed();
    }
}
