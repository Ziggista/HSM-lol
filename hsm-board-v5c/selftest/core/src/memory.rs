//! The two backup chips, ST M95P08 (1 MB, plain SPI).

use crate::{pattern, Delay, Step};

pub trait Spi: Delay {
    /// Select the chip, clock `buf` out and in, deselect it.
    fn frame(&mut self, buf: &mut [u8]);
}

/// The last 512-byte page: the only part of the chip this touches.
pub const PAGE: u32 = 0x10_0000 - 512;
const POLL_US: u32 = 100;
const POLLS: u32 = 600;

fn at(op: u8, a: u32) -> [u8; 4] {
    [op, (a >> 16) as u8, (a >> 8) as u8, a as u8]
}

fn ready(s: &mut impl Spi) -> Step {
    for _ in 0..POLLS {
        let mut b = [0x05, 0];
        s.frame(&mut b);
        if b[1] & 1 == 0 {
            return Ok(());
        }
        s.delay_us(POLL_US);
    }
    Err("stays busy")
}

pub fn id(s: &mut impl Spi) -> [u8; 3] {
    let mut b = [0x9F, 0, 0, 0];
    s.frame(&mut b);
    [b[1], b[2], b[3]]
}

/// Is it there, and does it take data?  Leaves the page written, so that
/// [`finish`] can see whether the two chips are really two.
pub fn start(s: &mut impl Spi, seed: u32) -> Step {
    s.frame(&mut [0xAB]); // out of power-down, if it was in it
    s.delay_us(100);
    match id(s) {
        [0x20, 0x00, 0x14] => {}
        [0xFF, 0xFF, 0xFF] | [0, 0, 0] => return Err("no answer"),
        _ => return Err("wrong ID"),
    }
    ready(s)?;
    s.frame(&mut [0x06]);
    let mut b = [0u8; 4 + 512];
    b[..4].copy_from_slice(&at(0x02, PAGE));
    for (i, x) in b[4..].iter_mut().enumerate() {
        *x = pattern(seed, i as u32);
    }
    s.frame(&mut b);
    ready(s)?;
    check(s, |i| pattern(seed, i))
}

fn check(s: &mut impl Spi, want: impl Fn(u32) -> u8) -> Step {
    let mut b = [0u8; 4 + 512];
    b[..4].copy_from_slice(&at(0x03, PAGE));
    s.frame(&mut b);
    match b[4..].iter().enumerate().all(|(i, &x)| x == want(i as u32)) {
        true => Ok(()),
        false => Err("read back wrong data"),
    }
}

/// After both chips were started: still its own data, then wipe it.
pub fn finish(s: &mut impl Spi, seed: u32) -> Step {
    check(s, |i| pattern(seed, i)).map_err(|_| "shares its wires with the other chip")?;
    s.frame(&mut [0x06]);
    s.frame(&mut at(0xDB, PAGE)); // page erase
    ready(s)?;
    check(s, |_| 0xFF).map_err(|_| "doesn't erase")
}
