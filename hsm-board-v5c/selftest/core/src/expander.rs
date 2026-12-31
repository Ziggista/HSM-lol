//! The debug light chip, TI TCA9555, on the screen's two wires.

use crate::Step;

pub const ADDRESS: u8 = 0x20;

pub trait Regs {
    /// Two registers at once, port 0 then port 1.  `None`: no answer.
    fn read(&mut self, reg: u8) -> Option<[u8; 2]>;
    fn write(&mut self, reg: u8, v: [u8; 2]) -> bool;
}

const IN: u8 = 0;
const OUT: u8 = 2;
const DIR: u8 = 6;

/// What the board says about itself.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Board {
    /// The spare switches 6, 7 and 8, bits 0 to 2, 1 = on.
    pub settings: u8,
}

/// Show `bits` on the eight lights, 1 = lit.
pub fn show(r: &mut impl Regs, bits: u8) -> bool {
    r.write(OUT, [!bits, 0xFF]) && r.write(DIR, [0, 0xFF])
}

pub fn test(r: &mut impl Regs) -> Step<Board> {
    const LOST: &str = "stopped answering";
    // First as inputs: its own pull-ups and the lights must hold all eight high.
    r.write(DIR, [0xFF, 0xFF]).then_some(()).ok_or("no answer")?;
    if r.read(IN).ok_or(LOST)?[0] != 0xFF {
        return Err("a light's wire is stuck low");
    }
    for i in 0..8 {
        show(r, 1 << i).then_some(()).ok_or(LOST)?;
        if r.read(IN).ok_or(LOST)?[0] != !(1 << i) {
            return Err("two lights' wires touch");
        }
    }
    show(r, 0).then_some(()).ok_or(LOST)?;
    let b = r.read(IN).ok_or(LOST)?[1];
    // Its last leg is grounded on rev C, the four beside it are open.
    if b & 0x80 != 0 {
        return Err("the rev C mark is missing");
    }
    if b & 0x78 != 0x78 {
        return Err("a spare leg is stuck low");
    }
    Ok(Board { settings: !b & 7 })
}
