//! The checks of the "Large" rev C self-test, without any register: each one
//! works through a small trait, so a PC can run it against good and faulty
//! models of the chips (`tests/models.rs`).
#![cfg_attr(not(test), no_std)]

pub mod expander;
pub mod font;
pub mod keys;
pub mod memory;
pub mod quad;
pub mod secure;
pub mod w72;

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

/// The verdict over all checks, which the lights show.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Verdict {
    /// Everything was tested and passed: steady green.
    Pass,
    /// Nothing failed, but something wasn't tested: green, blinking.
    Partial,
    /// Steady red.
    Fail,
}

#[derive(Clone, Copy, Default, Debug, PartialEq, Eq)]
pub struct Tally {
    pub pass: u32,
    pub fail: u32,
    pub skip: u32,
}

impl Tally {
    pub fn add(&mut self, o: Outcome) {
        match o {
            Pass => self.pass += 1,
            Fail(_) => self.fail += 1,
            Skip(_) => self.skip += 1,
        }
    }
    pub fn verdict(&self) -> Verdict {
        if self.fail > 0 || self.pass == 0 {
            Verdict::Fail
        } else if self.skip > 0 {
            Verdict::Partial
        } else {
            Verdict::Pass
        }
    }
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
/// the reading ST took at 3.0 V; both 14 bits.  `None`: ST's number is not a
/// sensible one, so nothing can be said.
pub fn supply_mv(reading: u16, factory: u16) -> Option<u32> {
    if !(6000..=7300).contains(&factory) || reading == 0 {
        return None;
    }
    Some(3000 * u32::from(factory) / u32::from(reading))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_skip_is_never_a_pass() {
        let mut t = Tally::default();
        assert_eq!(t.verdict(), Verdict::Fail); // nothing ran
        t.add(Pass);
        assert_eq!(t.verdict(), Verdict::Pass);
        t.add(Skip(""));
        assert_eq!(t.verdict(), Verdict::Partial);
        t.add(Fail(""));
        assert_eq!(t.verdict(), Verdict::Fail);
    }

    #[test]
    fn clock_limits() {
        assert!(within_ppm(160_000_000, 160_000_000, 0));
        assert!(within_ppm(160_031_000, 160_000_000, 200));
        assert!(!within_ppm(160_033_000, 160_000_000, 200));
        assert!(!within_ppm(159_967_000, 160_000_000, 200));
    }

    #[test]
    fn supply() {
        assert_eq!(supply_mv(6000, 6600), Some(3300));
        assert_eq!(supply_mv(0, 6600), None);
        assert_eq!(supply_mv(6000, 0xFFFF), None);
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
