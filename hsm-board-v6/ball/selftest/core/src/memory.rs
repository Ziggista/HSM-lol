//! The two backup chips, ST M95P32 (4 MB, plain SPI), and their lock wire.

use crate::{pattern, Delay, Step};

pub trait Spi: Delay {
    /// Select the chip, clock `buf` out and in, deselect it.
    fn frame(&mut self, buf: &mut [u8]);
}

/// The last 512-byte page: the only part of the chip this touches.
pub const PAGE: u32 = 0x40_0000 - 512;
/// Why a test leaves a memory alone.
pub const HOLDS_DATA: &str = "holds data, so it was left alone: to wipe it, hold APPROVE while plugging in";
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

/// Is it there, unlocked, and free to be written?  A page that holds anything
/// but what this test writes itself is left alone, unless `wipe` is set.
pub fn probe(s: &mut impl Spi, seed: u32, wipe: bool) -> Step {
    s.frame(&mut [0xAB]); // out of power-down, if it was in it
    s.delay_us(100);
    match id(s) {
        [0x20, 0x00, 0x16] => {}
        [0xFF, 0xFF, 0xFF] | [0, 0, 0] => return Err("no answer"),
        _ => return Err("wrong ID"),
    }
    ready(s)?;
    if status(s) != 0 {
        // A lock test that was cut short leaves it locked.
        set_status(s, 0)?;
        if status(s) != 0 {
            return Err("is write-protected: turn DIP switch 8 off");
        }
    }
    if !wipe && check(s, |_| 0xFF).is_err() && check(s, |i| pattern(seed, i)).is_err() {
        return Err(HOLDS_DATA);
    }
    Ok(())
}

/// Does it take data?  Leaves the page written, so that [`finish`] can see
/// whether the two chips are really two.  [`probe`] both chips before.
pub fn start(s: &mut impl Spi, seed: u32) -> Step {
    s.frame(&mut [0x06]);
    write(s, seed);
    ready(s)?;
    check(s, |i| pattern(seed, i))
}

/// Opcode 02h erases the page before it writes.
fn write(s: &mut impl Spi, seed: u32) {
    let mut b = [0u8; 4 + 512];
    b[..4].copy_from_slice(&at(0x02, PAGE));
    for (i, x) in b[4..].iter_mut().enumerate() {
        *x = pattern(seed, i as u32);
    }
    s.frame(&mut b);
}

fn status(s: &mut impl Spi) -> u8 {
    let mut b = [0x05, 0];
    s.frame(&mut b);
    b[1]
}

fn set_status(s: &mut impl Spi, v: u8) -> Step {
    s.frame(&mut [0x06]);
    s.frame(&mut [0x01, v]);
    ready(s)
}

/// Status register frozen while W is low, and all blocks protected.
const LOCKED: u8 = 0x9C;
/// The bits that stay: the two above and the top/bottom choice.
const STAYS: u8 = 0xBC;

/// Does the lock work?  `hold` pulls the W wire of both chips low, as DIP
/// switch 8 does.  The chip must refuse a write while it is protected, and
/// must refuse to give the protection up while W is low.  It ends unlocked.
/// Call it after [`finish`], with the switch off.
pub fn lock(s: &mut impl Spi, seed: u32, mut hold: impl FnMut(bool)) -> Step {
    let r = lock_steps(s, seed, &mut hold);
    hold(false);
    s.delay_us(100);
    set_status(s, 0)?;
    if status(s) & STAYS != 0 {
        return Err("stays locked");
    }
    r
}

fn lock_steps(s: &mut impl Spi, seed: u32, hold: &mut impl FnMut(bool)) -> Step {
    set_status(s, LOCKED)?;
    if status(s) & STAYS != LOCKED {
        return Err("doesn't take the lock: is its W wire stuck low?");
    }
    s.frame(&mut [0x06]);
    write(s, seed);
    ready(s)?;
    if check(s, |_| 0xFF).is_err() {
        return Err("takes data while it is locked");
    }
    hold(true);
    s.delay_us(100);
    set_status(s, 0)?;
    if status(s) & STAYS != LOCKED {
        return Err("the lock wire doesn't reach it");
    }
    Ok(())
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
