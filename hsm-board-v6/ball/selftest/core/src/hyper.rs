//! The 100-leg board's 8 MB working memory, Infineon S27KL0642, on eight lines
//! of HyperBus.  It is used the way it wakes up: seven clocks' wait, twice.

use crate::psram::{march, walk, Found, Mem, BUS};
use crate::Step;

pub const SIZE: u32 = 8 << 20;

pub trait Ram: Mem {
    /// One of the chip's own registers, by its address in bytes, high byte
    /// first as the chip sends it.  `None`: no answer, as it gives no strobes.
    fn register(&mut self, at: u32) -> Option<[u8; 2]>;
    /// From here on `read` and `write` work.
    fn open(&mut self) -> bool;
    fn close(&mut self);
}

/// `size` is [`SIZE`]; the PC tests use less.
pub fn test(r: &mut impl Ram, size: u32, f: &mut Found) -> Step {
    r.delay_us(200); // it needs 150 after its reset
    const NOTHING: &str = "no answer";
    let id = [r.register(0).ok_or(NOTHING)?, r.register(2).ok_or(NOTHING)?];
    match id {
        // 13 row and 9 column bits, made by Infineon; HyperRAM 2.0.
        [[0x0C, 0x81], [0, 1]] => {}
        [[0, 0], _] | [[0xFF, 0xFF], _] => return Err(NOTHING),
        _ => return Err("wrong ID: another chip, or bad data wires"),
    }
    r.open().then_some(()).ok_or(BUS)?;
    let e = steps(r, size, f);
    r.close();
    e
}

fn steps(r: &mut impl Ram, size: u32, f: &mut Found) -> Step {
    f.wires = walk(r, 8)?;
    if f.wires != 0 {
        return Err("bad data wires");
    }
    march(r, size, f)
}
