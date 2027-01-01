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

/// Show `bits` on the eight lights, 1 = lit.  Port 1 always stays an input:
/// one of its legs is grounded and one goes to a spare hole.
pub fn show(r: &mut impl Regs, bits: u8) -> bool {
    r.write(OUT, [!bits, 0xFF]) && r.write(DIR, [0, 0xFF])
}

pub fn test(r: &mut impl Regs) -> Step {
    const LOST: &str = "stopped answering";
    // First as inputs: its own pull-ups and the lights must hold all eight high.
    r.write(DIR, [0xFF, 0xFF]).then_some(()).ok_or("no answer")?;
    let v = r.read(IN).ok_or(LOST)?;
    if v[0] != 0xFF {
        return Err("a light's wire is stuck low");
    }
    for i in 0..8 {
        show(r, 1 << i).then_some(()).ok_or(LOST)?;
        if r.read(IN).ok_or(LOST)?[0] != !(1 << i) {
            return Err("two lights' wires touch");
        }
    }
    show(r, 0).then_some(()).ok_or(LOST)?;
    // Its last leg is grounded on this board; the others are open.
    match r.read(IN).ok_or(LOST)?[1] {
        0x7F => Ok(()),
        b if b & 0x80 != 0 => Err("its grounded leg 20 is open"),
        _ => Err("a spare leg is stuck low"),
    }
}
