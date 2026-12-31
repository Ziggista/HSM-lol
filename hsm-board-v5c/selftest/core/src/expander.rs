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
    /// Switch 6: the W72 has power.
    pub w72_on: bool,
    /// The LOADER pads are bridged.  Reads false without power.
    pub loader: bool,
    /// Switch 7, spare.
    pub spare: bool,
    /// Switch 8: the backup chips' W pins are low.
    pub locked: bool,
}

/// Pin 17 feeds both APPROVE lights.  It is the only leg of port 1 that may
/// ever be driven: three of the others are the switches.
const APPROVE: u8 = 0x10;

/// Show `bits` on the eight lights, 1 = lit, and set the APPROVE lights.
pub fn show(r: &mut impl Regs, bits: u8, approve: bool) -> bool {
    let p1 = if approve { 0xFF } else { !APPROVE };
    r.write(OUT, [!bits, p1]) && r.write(DIR, [0, !APPROVE])
}

pub fn test(r: &mut impl Regs) -> Step<Board> {
    const LOST: &str = "stopped answering";
    // First as inputs: its own pull-ups and the lights must hold all eight high.
    r.write(DIR, [0xFF, 0xFF]).then_some(()).ok_or("no answer")?;
    let v = r.read(IN).ok_or(LOST)?;
    if v[0] != 0xFF {
        return Err("a light's wire is stuck low");
    }
    // R117 has to win here, or the lights could glow before firmware runs.
    if v[1] & APPROVE != 0 {
        return Err("the APPROVE lights' wire isn't held low");
    }
    for i in 0..8 {
        show(r, 1 << i, false).then_some(()).ok_or(LOST)?;
        if r.read(IN).ok_or(LOST)?[0] != !(1 << i) {
            return Err("two lights' wires touch");
        }
    }
    show(r, 0, true).then_some(()).ok_or(LOST)?;
    if r.read(IN).ok_or(LOST)?[1] & APPROVE == 0 {
        return Err("the APPROVE lights' wire is stuck low");
    }
    show(r, 0, false).then_some(()).ok_or(LOST)?;
    let b = r.read(IN).ok_or(LOST)?[1];
    // Its last leg is grounded on rev C, the one beside it and the hole EN are open.
    if b & 0x80 != 0 {
        return Err("the rev C mark is missing");
    }
    if b & 0x48 != 0x48 {
        return Err("a spare leg is stuck low");
    }
    Ok(Board { w72_on: b & 1 == 0, loader: b & 2 != 0, spare: b & 0x20 == 0, locked: b & 4 == 0 })
}
