//! The 64 MB flash, Winbond W25Q512JV, on one data line, and on four where the
//! board has them.

use crate::{memory::HOLDS_DATA, pattern, Delay, Step};

pub enum Data<'a> {
    None,
    Read(&'a mut [u8]),
    Write(&'a [u8]),
}

pub trait Flash: Delay {
    /// Are all four data lines wired to the main chip?
    const FOUR: bool;
    /// One command.  Opcode and address go out on one line; `four` puts the
    /// data on all four.  Addresses are 32 bits long.  `false`: the bus
    /// block in the main chip gave up.
    fn command(&mut self, op: u8, addr: Option<u32>, dummy: u8, four: bool, data: Data) -> bool;
}

const SECTOR: u32 = 4096;
/// Sectors written: the first, then one for each high address bit, then the
/// last, so a stuck address bit makes two of them clash.
pub const SECTORS: [u32; 5] = [0, 0x0100_0000, 0x0200_0000, 0x0010_0000, 0x0400_0000 - SECTOR];
const BUS: &str = "main chip's flash port gives up";

fn go(f: &mut impl Flash, op: u8, a: Option<u32>, dummy: u8, four: bool, d: Data) -> Step {
    f.command(op, a, dummy, four, d).then_some(()).ok_or(BUS)
}

fn status(f: &mut impl Flash, op: u8) -> Step<u8> {
    let mut b = [0u8];
    go(f, op, None, 0, false, Data::Read(&mut b))?;
    Ok(b[0])
}

fn ready(f: &mut impl Flash) -> Step {
    for _ in 0..10_000 {
        if status(f, 0x05)? & 1 == 0 {
            return Ok(());
        }
        f.delay_us(100);
    }
    Err("stays busy")
}

pub fn id(f: &mut impl Flash) -> Step<[u8; 3]> {
    let mut b = [0u8; 3];
    go(f, 0x9F, None, 0, false, Data::Read(&mut b))?;
    Ok(b)
}

fn verify(f: &mut impl Flash, a: u32, four: bool, want: impl Fn(u32) -> u8) -> Step<bool> {
    let mut b = [0u8; 256];
    // 13h: read, one line.  6Ch: read, four lines, eight waiting clocks.
    let (op, dummy) = if four { (0x6C, 8) } else { (0x13, 0) };
    go(f, op, Some(a), dummy, four, Data::Read(&mut b))?;
    Ok(b.iter().zip(a..).all(|(&x, i)| x == want(i)))
}

/// Sectors that hold anything but this test's own data are left alone, unless
/// `wipe` is set.
pub fn test<F: Flash>(f: &mut F, seed: u32, wipe: bool) -> Step {
    go(f, 0x66, None, 0, false, Data::None)?; // reset the chip
    go(f, 0x99, None, 0, false, Data::None)?;
    f.delay_us(100);
    match id(f)? {
        // IQ version (four lines on from the factory), or IM.
        [0xEF, 0x40 | 0x70, 0x20] => {}
        [0xFF, 0xFF, 0xFF] | [0, 0, 0] => return Err("no answer"),
        [0xEF, _, _] => return Err("wrong size or version"),
        _ => return Err("wrong ID"),
    }
    if F::FOUR && status(f, 0x35)? & 2 == 0 {
        return Err("four-line mode is off: wrong version fitted?");
    }
    for a in SECTORS {
        if wipe {
            break;
        }
        if !verify(f, a, false, |_| 0xFF)? && !verify(f, a, false, |i| pattern(seed, i))? {
            return Err(HOLDS_DATA);
        }
    }
    for a in SECTORS {
        go(f, 0x06, None, 0, false, Data::None)?;
        go(f, 0x21, Some(a), 0, false, Data::None)?;
        ready(f)?;
        if !verify(f, a, false, |_| 0xFF)? {
            return Err("doesn't erase");
        }
    }
    for a in SECTORS {
        let mut b = [0u8; 256];
        for (x, i) in b.iter_mut().zip(a..) {
            *x = pattern(seed, i);
        }
        go(f, 0x06, None, 0, false, Data::None)?;
        go(f, if F::FOUR { 0x34 } else { 0x12 }, Some(a), 0, F::FOUR, Data::Write(&b))?;
        ready(f)?;
    }
    // One line needs only IO0 and IO1, so the two reads tell what is wrong.
    for a in SECTORS {
        let one = verify(f, a, false, |i| pattern(seed, i))?;
        if !F::FOUR {
            if !one {
                return Err("read back wrong data");
            }
            continue;
        }
        let four = verify(f, a, true, |i| pattern(seed, i))?;
        match (one, four) {
            (true, true) => {}
            (true, false) => return Err("reading on four lines fails"),
            (false, true) => return Err("reading on one line fails"),
            (false, false) => return Err("read back wrong data: check IO2, IO3 and the address"),
        }
    }
    for a in SECTORS {
        go(f, 0x06, None, 0, false, Data::None)?;
        go(f, 0x21, Some(a), 0, false, Data::None)?;
        ready(f)?;
    }
    Ok(())
}
