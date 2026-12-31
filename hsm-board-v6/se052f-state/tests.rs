//! Tests of `state.rs` on the driver's SE052F model.

use super::super::state::*;
use super::*;
extern crate std;
use std::vec::Vec;

const K: [u8; 32] = [0x11; 32];
const K2: [u8; 32] = [0x22; 32];

/// The outside flash.  Whoever holds the box can copy it and put it back.
#[derive(Clone, Default, Debug, PartialEq)]
struct Flash(Vec<Change>);

impl Flash {
    fn root(&self, n: usize) -> [u8; 32] {
        self.0[..n].iter().fold([0; 32], |r, c| chain(&r, c))
    }
    fn head(&self) -> (u32, [u8; 32]) {
        (self.0.last().map_or(0, |c| c.number), self.root(self.0.len()))
    }
    fn before(&self) -> Option<[u8; 32]> {
        self.0.len().checked_sub(1).map(|n| self.root(n))
    }
}

struct Box {
    flash: Flash,
    chip: Se05x<Model>,
}

impl Box {
    fn new() -> Self {
        let mut b = Box {
            flash: Flash::default(),
            chip: chip(),
        };
        b.change(1, &K).unwrap();
        b
    }

    /// Flash first, then the chip, then "done" to the caller.
    fn change(&mut self, what: u8, key: &[u8; 32]) -> Result<(), ChipError> {
        let number = self.flash.head().0 + 1;
        self.flash.0.push(Change {
            number,
            what: [what; 32],
        });
        self.anchor(key)
    }

    fn anchor(&mut self, key: &[u8; 32]) -> Result<(), ChipError> {
        let (number, root) = self.flash.head();
        self.chip.commit(&State {
            number,
            root,
            key: Zeroizing::new(*key),
        })
    }

    fn cut_power(&mut self) {
        self.chip.bus.fault = None;
        restart(&mut self.chip);
    }

    /// What happens at each start.
    fn start(&mut self) -> Verdict {
        let s = self.chip.state().unwrap();
        let v = judge(&s, self.flash.head(), self.flash.before());
        if v == Verdict::Finish {
            self.anchor(&s.key).unwrap();
        }
        v
    }
}

#[test]
fn a_power_cut_anywhere_in_a_change_loses_nothing_that_was_confirmed() {
    let mut seen = std::collections::BTreeSet::new();
    // Changes 2 and 3, so that each slot is once the new one and once old.
    for changes in [1u8, 2] {
        for at in 0..12 {
            for f in [Fault::CutBefore(at), Fault::CutAfter(at)] {
                let mut b = Box::new();
                for c in 1..changes {
                    b.change(c + 1, &K).unwrap();
                }
                let old = b.flash.head();
                b.cut_power();
                b.chip.bus.fault = Some(f);
                let done = b.change(9, &K);
                let was_cut = b.chip.bus.fault.is_none();
                assert_eq!(done.is_err(), was_cut);
                b.cut_power();
                let v = b.start();
                seen.insert(std::format!("{v:?}"));
                assert!(matches!(v, Verdict::Good | Verdict::Finish), "{f:?}: {v:?}");
                // The next start finds everything in order, and work goes on.
                b.cut_power();
                assert_eq!(b.start(), Verdict::Good);
                assert_eq!(b.flash.head().0, old.0 + 1);
                b.change(10, &K).unwrap();
                assert_eq!(b.start(), Verdict::Good);
            }
        }
    }
    // Both kinds of cut were met: before and after the counter moved.
    assert_eq!(seen.len(), 2, "{seen:?}");
}

/// The power goes a second time, while the first cut is being repaired.
#[test]
fn a_second_power_cut_during_the_repair_changes_nothing() {
    for at in 0..12 {
        for f in [Fault::CutBefore(at), Fault::CutAfter(at)] {
            let mut b = Box::new();
            b.flash.0.push(Change {
                number: 2,
                what: [9; 32],
            });
            b.cut_power();
            b.chip.bus.fault = Some(f);
            let _ = b.anchor(&K);
            b.cut_power();
            assert!(matches!(b.start(), Verdict::Good | Verdict::Finish));
            b.cut_power();
            assert_eq!(b.start(), Verdict::Good);
        }
    }
}

#[test]
fn every_old_copy_of_the_flash_is_refused() {
    let mut b = Box::new();
    let mut copies = Vec::new();
    for i in 0..20 {
        copies.push(b.flash.clone());
        b.change(i, &K).unwrap();
    }
    let good = b.flash.clone();
    for (i, old) in copies.into_iter().enumerate() {
        b.flash = old;
        b.cut_power();
        assert_eq!(b.start(), Verdict::Old(20 - i as u32));
    }
    b.flash = good;
    assert_eq!(b.start(), Verdict::Good);
}

/// Pull the plug just before the chip hears of a change, keep that flash,
/// put the older one back and let the box make another change.  Both now
/// have the same number, so a bare counter could not tell them apart.
#[test]
fn a_second_history_with_the_same_number_is_refused() {
    let mut b = Box::new();
    let older = b.flash.clone();
    b.chip.bus.fault = Some(Fault::CutBefore(1));
    assert!(b.change(5, &K).is_err());
    b.cut_power();
    let kept = std::mem::replace(&mut b.flash, older);
    assert_eq!(b.start(), Verdict::Good);
    b.change(6, &K).unwrap();
    b.flash = kept;
    assert_eq!(b.flash.head().0, b.chip.counter().unwrap());
    assert_eq!(b.start(), Verdict::Foreign);
}

#[test]
fn a_change_the_chip_never_saw_the_start_of_is_refused() {
    let mut b = Box::new();
    for n in [2, 3] {
        b.flash.0.push(Change {
            number: n,
            what: [n as u8; 32],
        });
    }
    assert_eq!(b.start(), Verdict::Foreign);
}

/// A new store key is in force at once, and the old one leaves the chip,
/// also if the power goes in between.
#[test]
fn an_old_store_key_leaves_the_chip() {
    for at in 0..14 {
        for f in [Fault::CutBefore(at), Fault::CutAfter(at)] {
            let mut b = Box::new();
            b.change(2, &K).unwrap();
            b.cut_power();
            b.chip.bus.fault = Some(f);
            let done = b.change(3, &K2).and_then(|_| b.chip.forget_old_key());
            b.cut_power();
            let s = b.chip.state().unwrap();
            let changed = *s.key == K2;
            if done.is_ok() {
                assert!(changed);
            }
            b.chip.forget_old_key().unwrap();
            let old = if changed { K } else { K2 };
            assert!(!b.chip.bus.holds(&old), "{f:?}");
            assert_eq!(b.chip.state().unwrap(), s);
        }
    }
}

#[test]
fn a_wipe_leaves_no_store_key_and_the_counter_where_it_was() {
    let mut b = Box::new();
    b.change(2, &K).unwrap();
    b.chip.forget_all_keys().unwrap();
    assert!(!b.chip.bus.holds(&K));
    assert_eq!(b.chip.counter().unwrap(), 2);
    assert_eq!(b.chip.state(), Err(ChipError::Refused));
    // A new store starts above the old number.
    b.chip
        .commit(&State {
            number: 3,
            root: [3; 32],
            key: Zeroizing::new(K2),
        })
        .unwrap();
    assert_eq!(b.chip.state().unwrap().number, 3);
}

#[test]
fn a_repair_can_only_go_up() {
    let mut b = Box::new();
    b.change(2, &K).unwrap();
    let at = |number| State {
        number,
        root: [7; 32],
        key: Zeroizing::new(K),
    };
    for n in [0, 1, 2, 4] {
        assert_eq!(b.chip.commit(&at(n)), Err(ChipError::Refused), "{n}");
    }
    b.chip.commit(&at(5)).unwrap();
    assert_eq!(b.start(), Verdict::Old(3));
    // The last number there is.
    b.chip.commit(&at(u32::MAX - 1)).unwrap();
    b.chip.commit(&at(u32::MAX)).unwrap();
    assert_eq!(b.chip.commit(&at(u32::MAX)), Err(ChipError::Refused));
}

#[test]
fn six_pins_count_for_themselves_and_ignore_the_flash() {
    let mut b = Box::new();
    for (i, g) in Gate::ALL.into_iter().enumerate() {
        b.chip.seal(g, &[i as u8; 16], 3, &[i as u8; 32]).unwrap();
    }
    let copy = b.flash.clone();
    for g in Gate::ALL {
        assert_eq!(b.chip.open(g, &[99; 16]), Err(ChipError::Wrong(2)));
        assert_eq!(b.chip.open(g, &[99; 16]), Err(ChipError::Wrong(1)));
        b.flash = copy.clone();
        b.cut_power();
        assert_eq!(b.start(), Verdict::Good);
        assert_eq!(b.chip.open(g, &[99; 16]), Err(ChipError::Blocked));
    }
}

/// PIV: the PUK brings out the same secret, which goes behind a new PIN.
#[test]
fn an_unblocking_code_sets_a_new_pin() {
    let mut c = chip();
    let (pin, puk) = (Gate::PivPin, Gate::PivPuk);
    c.seal(pin, &P, 1, &K).unwrap();
    c.seal(puk, &Q, 3, &K).unwrap();
    assert_eq!(c.open(pin, &Q), Err(ChipError::Blocked));
    let s = c.open(puk, &Q).unwrap();
    c.seal(pin, &[5; 16], 3, &s).unwrap();
    assert_eq!(*c.open(pin, &[5; 16]).unwrap(), K);
}

#[test]
fn older_firmware_is_told_so() {
    let mut c = chip();
    c.check_version(7).unwrap();
    restart(&mut c);
    c.check_version(7).unwrap();
    c.check_version(9).unwrap();
    assert_eq!(c.check_version(8), Err(ChipError::Refused));
}

/// A main chip that is given up hands its secure chip on.
#[test]
fn a_wiped_chip_can_move_to_another_main_chip() {
    let mut b = Box::new();
    b.chip.take_over().unwrap();
    b.chip.seal(USER, &P, 3, &K).unwrap();
    // Not while it still guards something.
    assert_eq!(b.chip.let_go(), Err(ChipError::Refused));
    b.chip.erase(USER).unwrap();
    b.chip.let_go().unwrap();
    let other = Keys {
        enc: [7; 16],
        mac: [8; 16],
        dek: [9; 16],
    };
    let mut new = Se05x::new(b.chip.bus, other, true);
    assert_eq!(new.probe(), Ok(KeySet::Factory));
    new.take_over().unwrap();
    assert!(!new.bus.holds(&K));
    assert_eq!(new.counter().unwrap(), 1);
    assert_eq!(new.open(USER, &P), Err(ChipError::Empty));
    new.seal(USER, &Q, 3, &K2).unwrap();
    assert_eq!(*new.open(USER, &Q).unwrap(), K2);
    assert_eq!(new.bus.failed_auth, 0);
}

/// Figures for the design document.
#[test]
fn figures() {
    let mut b = Box::new();
    for g in Gate::ALL {
        b.chip.seal(g, &P, 3, &K).unwrap();
    }
    b.chip.check_version(1).unwrap();
    b.change(2, &K).unwrap();
    let start = 100_000 - b.chip.bus.free;
    let mut count = |what: &str, f: &mut dyn FnMut(&mut Box)| {
        let (c, w) = (b.chip.bus.commands, b.chip.bus.writes);
        f(&mut b);
        let (c, w) = (b.chip.bus.commands - c, b.chip.bus.writes - w);
        std::println!("{what}: {c} commands, {w} writes");
    };
    count("change", &mut |b| b.change(3, &K).unwrap());
    count("login", &mut |b| drop(b.chip.open(USER, &P).unwrap()));
    count("wrong PIN", &mut |b| drop(b.chip.open(USER, &Q)));
    count("start", &mut |b| {
        b.cut_power();
        b.chip.check_version(1).unwrap();
        assert_eq!(b.start(), Verdict::Good);
        b.chip.forget_old_key().unwrap();
    });
    let mut n = 0;
    while b.chip.seal(USER, &P, 3, &K).is_ok() {
        n += 1;
    }
    std::println!("set-up takes {start} bytes, then {n} PIN changes fit");
    let c = b.chip.bus.commands;
    b.chip.open(USER, &P).unwrap();
    std::println!("login on a full chip: {} commands", b.chip.bus.commands - c);
    // A full chip still takes changes to the store.
    b.change(4, &K).unwrap();
    assert_eq!(b.start(), Verdict::Good);
}
