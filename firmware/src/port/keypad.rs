//! The 20 keys of "Large" rev C: five on each of four rows, over seven wires.
//!
//! A column wire serves two keys of a row, each through a diode, one in each
//! direction.  So the rows are read with a column held low (keys 1, 3 and 5
//! of a row), and the columns with a row held low (keys 2 and 4).
//!
//! | Row | Keys |
//! | --- | --- |
//! | 1 | `0` `A` `B` `C` ENTER |
//! | 2 | `1` `2` `3` `D` DOWN |
//! | 3 | `4` `5` `6` `E` UP |
//! | 4 | `7` `8` `9` `F` BACK |
//!
//! Keys held together can look like one more key, never like one fewer.
//! [`Keys`] takes a key only when it is alone, so that does no harm.

pub const ROWS: usize = 4;
pub const COLUMNS: usize = 3;
const PER_ROW: usize = 5;

/// The seven wires, each with a pull-up.
pub trait Matrix {
    /// Hold one wire low (`true`) or let it go, and wait until it is so.
    fn row(&mut self, row: usize, low: bool);
    fn column(&mut self, column: usize, low: bool);
    fn row_is_low(&mut self, row: usize) -> bool;
    fn column_is_low(&mut self, column: usize) -> bool;
}

/// The keys that look closed, one bit each, row by row.
pub fn scan(m: &mut impl Matrix) -> u32 {
    let mut down = 0;
    for c in 0..COLUMNS {
        m.column(c, true);
        for r in 0..ROWS {
            down |= u32::from(m.row_is_low(r)) << (r * PER_ROW + 2 * c);
        }
        m.column(c, false);
    }
    for r in 0..ROWS {
        m.row(r, true);
        // The third column has no key here: on row 4 it is the switch that
        // arms the wipe (`Panel::armed`).
        for c in 0..COLUMNS - 1 {
            down |= u32::from(m.column_is_low(c)) << (r * PER_ROW + 2 * c + 1);
        }
        m.row(r, false);
    }
    down
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Key {
    Char(u8),
    Enter,
    Back,
    Up,
    Down,
}

/// The key of bit `i` of [`scan`].
pub fn key(i: usize) -> Option<Key> {
    Some(match *b"0ABC\r123Dv456E^789F<".get(i)? {
        b'\r' => Key::Enter,
        b'v' => Key::Down,
        b'^' => Key::Up,
        b'<' => Key::Back,
        c => Key::Char(c),
    })
}

/// Finds key presses in scans made every 5 ms.  A key counts once it has
/// been down alone for [`Keys::STABLE`] scans, with all keys up before it.
#[derive(Default)]
pub struct Keys {
    last: u32,
    same: u8,
    /// All keys have been up since the last one that counted.
    clear: bool,
}

impl Keys {
    pub const STABLE: u8 = 3;

    pub fn step(&mut self, down: u32) -> Option<Key> {
        if down != self.last {
            (self.last, self.same) = (down, 0);
        }
        self.same = self.same.saturating_add(1);
        if self.same < Self::STABLE {
            return None;
        }
        if down == 0 {
            self.clear = true;
            return None;
        }
        // Whatever is down now, the next key needs all of them up again.
        let counts = core::mem::take(&mut self.clear) && down.is_power_of_two();
        counts.then(|| key(down.trailing_zeros() as usize))?
    }
}

#[cfg(test)]
#[path = "../../../stm32u5/emu/src/wiring.rs"]
pub(crate) mod wiring;

#[cfg(test)]
mod tests {
    extern crate std;
    use super::{wiring::Wiring, *};
    use std::vec::Vec;

    const ALL: usize = ROWS * PER_ROW;

    /// Types what the scans of these closed contacts say, each for 20 ms.
    fn typed(steps: &[u32]) -> Vec<Key> {
        let (mut k, mut w) = (Keys::default(), Wiring::default());
        let mut out = Vec::new();
        for &closed in steps {
            w.closed = closed;
            for _ in 0..4 {
                out.extend(k.step(scan(&mut w)));
            }
        }
        out
    }

    #[test]
    fn every_key_is_itself() {
        for i in 0..ALL {
            let mut w = Wiring::default();
            w.closed = 1 << i;
            assert_eq!(scan(&mut w), 1 << i);
            assert_eq!(typed(&[0, 1 << i, 0]), [key(i).unwrap()]);
        }
        let all: Vec<_> = (0..ALL).filter_map(key).collect();
        for c in *b"0123456789ABCDEF" {
            assert_eq!(all.iter().filter(|k| **k == Key::Char(c)).count(), 1);
        }
        for k in [Key::Enter, Key::Back, Key::Up, Key::Down] {
            assert_eq!(all.iter().filter(|x| **x == k).count(), 1);
        }
        assert_eq!(key(ALL), None);
    }

    #[test]
    fn two_or_three_at_once_type_nothing() {
        let (mut sets, mut ghosts) = (0, 0);
        for a in 0..ALL {
            for b in 0..a {
                for c in 0..=b {
                    // c == b: a pair.  With the wipe switch on, too.
                    for arm in [0, Wiring::ARM] {
                        let keys = 1 << a | 1 << b | 1 << c;
                        let mut w = Wiring::default();
                        w.closed = keys | arm;
                        let seen = scan(&mut w);
                        assert_eq!(seen & keys, keys, "a key went missing");
                        assert!(c != b || arm != 0 || seen == keys, "a pair misread");
                        ghosts += u32::from(seen != keys);
                        assert_eq!(typed(&[0, keys | arm, 0]), []);
                        sets += 1;
                    }
                }
            }
        }
        assert_eq!(sets, 2 * (190 + 1140));
        assert!(ghosts > 0, "the model shows what diodes can't stop");
    }

    #[test]
    fn a_key_counts_once_and_only_from_all_up() {
        let (a, b) = (1 << 1, 1 << 2);
        assert_eq!(typed(&[a; 100]), [], "held since before");
        assert_eq!(typed(&[0, a, a, a, 0, a]), [Key::Char(b'A'); 2]);
        // The second goes down before the first is up: it has to be typed
        // again.
        assert_eq!(typed(&[0, a, a | b, b, 0]), [Key::Char(b'A')]);
        // Contacts that bounce for less than three scans.
        let mut k = Keys::default();
        let bounce = [0, 0, 0, a, 0, a, a, 0, a, a, a, a, 0, a, a, a, 0, 0, 0];
        let n = bounce.iter().filter(|&&s| k.step(s).is_some()).count();
        assert_eq!(n, 1);
    }
}
