//! The 32 MB working memory, AP Memory APS256XXN-OB9-BG, on 16 lines.
//!
//! Its registers always answer on lines 0 to 7.  Data goes over those eight
//! first and then over all sixteen, so a failure can name the wire.

use crate::{Delay, Step};

pub const SIZE: u32 = 32 << 20;
/// One transfer.
pub const BLOCK: usize = 64;
pub type Block = [u8; BLOCK];

/// Any outside memory, once it is set up.
pub trait Mem: Delay {
    /// `false`: the bus block in the main chip gave up.
    fn read(&mut self, at: u32, b: &mut Block) -> bool;
    fn write(&mut self, at: u32, b: &Block) -> bool;
    /// Something happens: the watchdog may be fed.
    fn alive(&mut self) {}
}

pub trait Ram: Mem {
    /// The memory's own reset command.  `false` from any of these: the bus
    /// block in the main chip gave up.
    fn reset(&mut self) -> bool;
    fn register(&mut self, r: u32) -> Option<u8>;
    fn set_register(&mut self, r: u32, v: u8) -> bool;
    /// From here on data uses 8 or 16 lines.
    fn lines(&mut self, sixteen: bool) -> bool;
}

pub(crate) const BUS: &str = "main chip's memory port gives up";

fn put(r: &mut impl Mem, at: u32, b: &Block) -> Step {
    r.write(at, b).then_some(()).ok_or(BUS)
}
fn get(r: &mut impl Mem, at: u32) -> Step<Block> {
    let mut b = [0; BLOCK];
    r.read(at, &mut b).then_some(b).ok_or(BUS)
}

/// Every wire alone high, then alone low.  Gives the wires that were wrong.
pub(crate) fn walk(r: &mut impl Mem, lines: usize) -> Step<u16> {
    let mut want = [0u8; BLOCK];
    for (i, c) in want.chunks_exact_mut(2).enumerate() {
        let w = match lines {
            16 => 1u16 << (i % 16) ^ if i < 16 { 0 } else { 0xFFFF },
            // The two bytes of a clock go over the same eight wires.
            _ => (1 << (i % 8)) as u16 * 0x0101 ^ if i & 8 == 0 { 0 } else { 0xFFFF },
        };
        c.copy_from_slice(&w.to_le_bytes());
    }
    put(r, 0, &want)?;
    // Something else on the wires in between, so they can't just remember.
    put(r, BLOCK as u32, &[0x5A; BLOCK])?;
    let got = get(r, 0)?;
    let mut bad = [0u8; 2];
    for (i, (a, b)) in got.iter().zip(&want).enumerate() {
        bad[i % 2] |= a ^ b;
    }
    Ok(match lines {
        16 => u16::from_le_bytes(bad),
        _ => (bad[0] | bad[1]).into(),
    })
}

fn mix(at: u32, flip: bool) -> Block {
    let mut b = [0; BLOCK];
    for (i, c) in b.chunks_exact_mut(4).enumerate() {
        let w = (at + 4 * i as u32).wrapping_mul(0x9E37_79B1).rotate_left(7) ^ if flip { !0 } else { 0 };
        c.copy_from_slice(&w.to_le_bytes());
    }
    b
}

/// Where and on which wires a test failed, for the report.
#[derive(Default, Debug, PartialEq, Eq)]
pub struct Found {
    pub wires: u16,
    pub at: Option<u32>,
}

/// `size` is [`SIZE`]; the PC tests use less.
pub fn test(r: &mut impl Ram, size: u32, f: &mut Found) -> Step {
    let e = steps(r, size, f);
    r.reset(); // back to what it is after power-on
    e
}

fn steps(r: &mut impl Ram, size: u32, f: &mut Found) -> Step {
    let ok = |b: bool| b.then_some(()).ok_or(BUS);
    ok(r.reset())?;
    r.delay_us(200);
    ok(r.lines(false))?;
    let id = [r.register(1).ok_or(BUS)?, r.register(2).ok_or(BUS)?];
    match (id[0] & 0x1F, id[1] & 7) {
        (0x0D, 7) => {}
        _ if id == [0; 2] || id == [0xFF; 2] => return Err("no answer: check its 1.8 V"),
        (0x0D, _) => return Err("wrong size"),
        _ => return Err("wrong ID"),
    }
    f.wires = walk(r, 8)?;
    if f.wires != 0 {
        return Err("bad data wires");
    }
    let mode = r.register(8).ok_or(BUS)?;
    ok(r.set_register(8, mode | 0x40))?;
    if r.register(8).ok_or(BUS)? & 0x40 == 0 {
        return Err("doesn't go to 16 lines");
    }
    ok(r.lines(true))?;
    f.wires = walk(r, 16)?;
    if f.wires != 0 {
        return Err("bad data wires");
    }
    march(r, size, f)
}

pub(crate) fn march(r: &mut impl Mem, size: u32, f: &mut Found) -> Step {
    // Each block holds what belongs to its address; then up with the
    // opposite, and down again.  That finds every stuck or joined address
    // bit, every dead cell and cells that disturb each other.
    let n = size / BLOCK as u32;
    pass(r, n, false, None, Some(false), &mut f.at)?;
    pass(r, n, false, Some(false), Some(true), &mut f.at)?;
    pass(r, n, true, Some(true), Some(false), &mut f.at)?;
    // Long enough to lose its data if it didn't refresh itself.
    for _ in 0..10 {
        r.delay_us(100_000);
        r.alive();
    }
    pass(r, n, false, Some(false), None, &mut f.at)
}

/// Over `n` blocks: read what should be there, write the next.
fn pass(r: &mut impl Mem, n: u32, down: bool, old: Option<bool>, new: Option<bool>, at: &mut Option<u32>) -> Step {
    for i in 0..n {
        let a = if down { n - 1 - i } else { i } * BLOCK as u32;
        if i % 8192 == 0 {
            r.alive();
        }
        if let Some(o) = old {
            if get(r, a)? != mix(a, o) {
                *at = Some(a);
                return Err("read back wrong data");
            }
        }
        if let Some(w) = new {
            put(r, a, &mix(a, w))?;
        }
    }
    Ok(())
}
