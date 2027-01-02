//! The checks of the family 6 self-test, for the ball board HSM6B and the 100-leg
//! board HSM6, without any register: each one works through a small trait, so a PC can run it against good and faulty
//! models of the chips (`tests/models.rs`).
#![cfg_attr(not(test), no_std)]

pub mod expander;
pub mod font;
pub mod guide;
pub mod hyper;
pub mod keys;
pub mod list;
pub mod memory;
pub mod note;
pub mod panel;
pub mod psram;
pub mod quad;
pub mod secure;
pub mod w72;

/// Built for the 100-leg board?  Otherwise for the ball board.
pub const LEGS: bool = cfg!(feature = "legs");
pub const BOARD: &str = if LEGS { "HSM6" } else { "HSM6B" };

/// What one check found.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Outcome {
    Pass,
    Fail(&'static str),
    /// Not tested, and why.  Never counts as a pass.
    Skip(&'static str),
}
pub use Outcome::*;

/// `Err` ends a check early.
pub type Step<T = ()> = Result<T, &'static str>;

pub fn outcome(r: Step) -> Outcome {
    match r {
        Ok(()) => Pass,
        Err(e) => Fail(e),
    }
}

pub trait Delay {
    fn delay_us(&mut self, us: u32);
}

/// Test data that differs at every address and for every `seed`, so that
/// swapped chips, stuck address lines and repeated blocks all show.
pub fn pattern(seed: u32, at: u32) -> u8 {
    let mut x = (at ^ seed.rotate_left(11)).wrapping_mul(0x9E37_79B1);
    x ^= x >> 15;
    x = x.wrapping_mul(0x85EB_CA77);
    (x ^ (x >> 13)) as u8
}

/// Is a measured clock within `ppm` of what it should be?
pub fn within_ppm(measured: u32, nominal: u32, ppm: u32) -> bool {
    u64::from(measured.abs_diff(nominal)) * 1_000_000 <= u64::from(nominal) * u64::from(ppm)
}

/// Supply in millivolts from a reading of the chip's own 1.2 V reference and
/// the reading ST took at 3.3 V; both 12 bits.  `None`: ST's number is not a
/// sensible one, so nothing can be said.
pub fn supply_mv(reading: u16, factory: u16) -> Option<u32> {
    if !(1300..=1700).contains(&factory) || reading == 0 {
        return None;
    }
    Some(3300 * u32::from(factory) / u32::from(reading))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn clock_limits() {
        assert!(within_ppm(160_000_000, 160_000_000, 0));
        assert!(within_ppm(160_031_000, 160_000_000, 200));
        assert!(!within_ppm(160_033_000, 160_000_000, 200));
        assert!(!within_ppm(159_967_000, 160_000_000, 200));
    }

    #[test]
    fn supply() {
        assert_eq!(supply_mv(1500, 1500), Some(3300));
        assert_eq!(supply_mv(0, 1500), None);
        assert_eq!(supply_mv(1500, 0xFFFF), None);
    }

    #[test]
    fn patterns_differ() {
        let row = |s, a: u32| (0..64).map(|i| pattern(s, a + i)).collect::<Vec<_>>();
        assert_ne!(row(1, 0), row(2, 0));
        for bit in 6..26 {
            assert_ne!(row(1, 0), row(1, 1 << bit), "address bit {bit}");
        }
    }
}
