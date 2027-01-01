//! The key wires.  Each column pin is split in two by a double diode: on the
//! A half a key pulls a row down while the column is low, on the B half it
//! pulls the column down while the row is low.

use crate::{Fail, Outcome, Pass, Skip};

pub const COLS: usize = 3;
pub const ROWS: usize = 4;

pub trait Lines {
    /// Pull all seven pins up, then this one low (`None`: none of them).
    fn col_low(&mut self, col: usize);
    fn row_low(&mut self, row: usize);
    fn release(&mut self);
    /// Reads, true = high.
    fn row(&mut self, row: usize) -> bool;
    fn col(&mut self, col: usize) -> bool;
    fn ok(&mut self) -> bool;
}

/// Bit `half * 12 + col * 4 + row`; half 0 is A.
pub type Places = u32;
pub const fn place(half: usize, col: usize, row: usize) -> Places {
    1 << (half * 12 + col * ROWS + row)
}
/// The 20 keys: every place but those of 3B, which doesn't leave the board.
pub const ALL: Places = (1 << 20) - 1;
/// DIP switch 5, zeroise arm, sits at 3B row 4, where no key can reach.
pub const ARM: Places = place(1, 2, 3);

pub fn scan(l: &mut impl Lines) -> Places {
    let mut p = 0;
    for c in 0..COLS {
        l.col_low(c);
        for r in 0..ROWS {
            if !l.row(r) {
                p |= place(0, c, r);
            }
        }
    }
    for r in 0..ROWS {
        l.row_low(r);
        for c in 0..COLS {
            if !l.col(c) {
                p |= place(1, c, r);
            }
        }
    }
    l.release();
    p
}

/// What the test plug makes: `1A-R1-3A`, `1B-R2`, `2A-R3`, `2B-R4`, `OK-GND`.
pub const PLUG: Places =
    place(0, 0, 0) | place(1, 0, 1) | place(0, 1, 2) | place(1, 1, 3) | place(0, 2, 0);

/// The wires before anybody presses a key: stuck or joined ones, and the test
/// plug if it is in.  DIP switch 5 may be on or off.  A `Skip` leaves the
/// keys to the operator.
pub fn test(l: &mut impl Lines) -> Outcome {
    l.release();
    let idle = (0..ROWS).all(|r| l.row(r)) && (0..COLS).all(|c| l.col(c));
    if !idle {
        return Fail("a key wire is stuck low");
    }
    match (scan(l) & ALL, l.ok()) {
        (PLUG, false) => Pass,
        (0, true) => Skip("press all 20 keys and APPROVE, or fit the test plug"),
        (PLUG, true) => Fail("the OK wire is open"),
        (0, false) => Fail("OK is stuck low, or the test plug isn't in properly"),
        (p, _) if p & PLUG == p => Fail("a key wire is open, or a key is stuck"),
        _ => Fail("key wires are joined or swapped"),
    }
}
