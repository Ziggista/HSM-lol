//! The key wires of "Large" rev C as a model: contacts, diodes, pull-ups.
//! From the board's netlist (hsm-board-v5c/scripts/keypad_check5c.py).  Also
//! used by the firmware's own tests.

use super::Matrix;

#[derive(Default)]
pub struct Wiring {
    /// Contacts that are closed: bit = row * 5 + key, and [`Wiring::ARM`].
    pub closed: u32,
    held: u32,
}

// Wires: three columns, four rows, then the five key lines behind the diodes.
const ROW: u32 = 3;
const LINE: u32 = 7;

impl Wiring {
    /// DIP switch 5, column 3 to row 4 through a diode of its own.
    pub const ARM: u32 = 1 << 20;

    /// Every wire that is low: a contact joins its two wires, and a diode
    /// pulls its anode down with its cathode.  A real diode leaves 0.3 to
    /// 0.7 V, so after several in a row the chip may no longer read "low";
    /// this model always does, which is the worse case.
    fn low(&self) -> u32 {
        let mut low = self.held;
        loop {
            let before = low;
            for k in (0..20).filter(|k| self.closed >> k & 1 != 0) {
                let both = 1 << (ROW + k / 5) | 1 << (LINE + k % 5);
                if low & both != 0 {
                    low |= both;
                }
            }
            for line in 0..5 {
                let (column, line) = (1 << (line / 2), (line % 2, 1 << (LINE + line)));
                // Lines 1, 3 and 5 are anodes, 2 and 4 cathodes.
                let (anode, cathode) = match line {
                    (0, line) => (line, column),
                    (_, line) => (column, line),
                };
                if low & cathode != 0 {
                    low |= anode;
                }
            }
            if self.closed & Self::ARM != 0 && low & 1 << (ROW + 3) != 0 {
                low |= 1 << 2;
            }
            if low == before {
                return low;
            }
        }
    }

    fn hold(&mut self, wire: u32, on: bool) {
        self.held = self.held & !(1 << wire) | u32::from(on) << wire;
    }
}

impl Matrix for Wiring {
    fn row(&mut self, row: usize, low: bool) {
        self.hold(ROW + row as u32, low);
    }
    fn column(&mut self, column: usize, low: bool) {
        self.hold(column as u32, low);
    }
    fn row_is_low(&mut self, row: usize) -> bool {
        self.low() >> (ROW + row as u32) & 1 != 0
    }
    fn column_is_low(&mut self, column: usize) -> bool {
        self.low() >> column & 1 != 0
    }
}
