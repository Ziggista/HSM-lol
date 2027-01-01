//! The W72.  A new chip has no program, so NXP's own loader in its ROM
//! answers on the same four wires.  A "ping" there proves its supply, reset,
//! clock and SPI wires without loading anything.
//!
//! A chip that already has firmware doesn't answer a ping; its own firmware
//! has to test it then.

use crate::{Delay, Fail, Outcome, Pass, Skip};

pub trait Link: Delay {
    /// Is DIP switch 6, its power, on?
    fn switch_on(&mut self) -> bool;
    /// Is the W72 on its power island getting 3.3 V?
    fn powered(&mut self) -> bool;
    fn reset(&mut self, on: bool);
    /// SPI clock mode, 0 or 3.
    fn mode(&mut self, mode: u8);
    /// Select, clock out and in, deselect.
    fn frame(&mut self, buf: &mut [u8]);
    /// The ready line, with the main chip pulling it down weakly.
    fn ready_high(&mut self) -> bool;
}

/// CRC-16/XMODEM.
pub fn crc(data: &[u8]) -> u16 {
    data.iter().fold(0, |mut c, &b| {
        c ^= u16::from(b) << 8;
        for _ in 0..8 {
            c = if c & 0x8000 != 0 { (c << 1) ^ 0x1021 } else { c << 1 };
        }
        c
    })
}

pub const OFF: &str = "DIP switch 6, its power, is off";

fn ping(l: &mut impl Link) -> Option<[u8; 10]> {
    l.frame(&mut [0x5A, 0xA6]);
    let mut a = [0u8; 10];
    let mut n = 0;
    for _ in 0..200 {
        l.delay_us(500);
        let mut b = [0];
        l.frame(&mut b);
        if n == 0 && b[0] != 0x5A {
            continue;
        }
        a[n] = b[0];
        n += 1;
        if n == a.len() {
            break;
        }
    }
    let good = n == 10 && a[1] == 0xA7 && a[5] == b'P' && crc(&a[..8]).to_le_bytes() == a[8..];
    good.then_some(a)
}

/// Also gives the loader's version, major, minor, bug fix.
pub fn test(l: &mut impl Link) -> (Outcome, Option<[u8; 3]>) {
    match (l.switch_on(), l.powered()) {
        (true, true) => {}
        (false, false) => return (Skip(OFF), None),
        (true, false) => return (Fail("has no power though DIP switch 6 is on: check Q1"), None),
        (false, true) => return (Fail("has power though DIP switch 6 is off: check Q1"), None),
    }
    // NXP's older loaders use mode 3.  Its manual for this one doesn't say,
    // so try both.
    for mode in [3, 0] {
        l.reset(true);
        l.mode(mode);
        l.delay_us(10_000);
        l.reset(false);
        l.delay_us(300_000);
        for _ in 0..3 {
            if let Some(a) = ping(l) {
                let v = Some([a[4], a[3], a[2]]);
                return match l.ready_high() {
                    true => (Pass, v),
                    false => (Fail("its ready line isn't pulled up"), v),
                };
            }
        }
    }
    (Fail("no answer from its loader (normal if it already has firmware)"), None)
}
