extern crate std;
use super::*;
use pico2hsm_core::error::StorageError;
use pico2hsm_u5boot::model::Model;
use std::cell::Cell;
use std::vec::Vec;

// ─── Switch and button ───────────────────────────────────────────────────────

/// `(armed, locked, down, milliseconds)`, sampled every 5 ms.
fn run(parts: &[(bool, bool, bool, u64)]) -> Vec<Step> {
    let (mut a, mut t, mut out) = (Arming::default(), 1_000_000, Vec::new());
    for &(armed, locked, down, ms) in parts {
        for _ in 0..ms / 5 {
            t += 5;
            let s = a.step(t, armed, locked, down);
            if out.last() != Some(&s) {
                out.push(s);
            }
        }
    }
    out
}

const LONG: u64 = 60_000;

#[test]
fn only_the_switch_and_then_a_full_hold_wipe() {
    let good = run(&[(true, false, false, 100), (true, false, true, 10_100)]);
    assert_eq!(good.last(), Some(&Step::Go));
    let count: Vec<_> = (1..=10).rev().map(Step::Counting).collect();
    assert!(good.windows(10).any(|w| w == count), "{good:?}");

    for (what, parts) in [
        ("the switch alone", &[(true, false, false, LONG)][..]),
        (
            "the button alone",
            &[(false, false, false, 100), (false, false, true, LONG)],
        ),
        (
            "held since before the switch",
            &[(false, false, true, 100), (true, false, true, LONG)],
        ),
        (
            "let go too early",
            &[
                (true, false, false, 100),
                (true, false, true, 9_900),
                (true, false, false, LONG),
            ],
        ),
        (
            "two halves",
            &[
                (true, false, false, 100),
                (true, false, true, 6_000),
                (true, false, false, 50),
                (true, false, true, 6_000),
            ],
        ),
        (
            "switch turned off",
            &[
                (true, false, false, 100),
                (true, false, true, 6_000),
                (false, false, true, 50),
                (true, false, true, LONG),
            ],
        ),
        (
            "backups locked",
            &[(true, true, false, 100), (true, true, true, LONG)],
        ),
        (
            "lock turned on",
            &[
                (true, false, false, 100),
                (true, false, true, 6_000),
                (true, true, true, LONG),
            ],
        ),
    ] {
        assert!(!run(parts).contains(&Step::Go), "{what}");
    }
    // A bounce of the contact doesn't stop it.
    let bounce = [
        (true, false, false, 100),
        (true, false, true, 5_000),
        (true, false, false, 10),
        (true, false, true, 5_200),
    ];
    assert_eq!(run(&bounce).last(), Some(&Step::Go));
}

#[test]
fn a_gap_between_samples_is_not_a_hold() {
    let mut a = Arming::default();
    for t in 0..20 {
        a.step(1000 + t * 5, true, false, false);
    }
    for t in 0..20 {
        a.step(1100 + t * 5, true, false, true);
    }
    assert_eq!(a.step(12_000, true, false, true), Step::Armed(false));
}

#[test]
fn every_text_fits() {
    for s in [
        Step::Locked,
        Step::Armed(true),
        Step::Counting(10),
        Step::Go,
    ] {
        assert!(text(s).iter().filter(|l| !l.is_empty()).count() >= 3);
    }
    use Wiped::*;
    for backups in [
        [Yes, Yes],
        [Locked, Locked],
        [NoAnswer, Failed],
        [Yes, Locked],
    ] {
        for i in 0..32 {
            let bit = |n: u8| i >> n & 1 == 1;
            let r = Report {
                internal: bit(0),
                backups,
                secure_chip: bit(1),
                secure_chip_used: bit(2),
                bulk: Some(bit(3)),
                unreadable: bit(4),
            };
            for w72 in [W72::Nothing, W72::Untouched, W72::NotReached] {
                let t = r.text(w72);
                assert_eq!(t[0] == "ALL KEYS WIPED", r.complete());
                assert!(!t[2].is_empty() && !t[3].is_empty());
                assert!(r.complete() || !t[1].is_empty());
                assert!(!r.complete() || t[1].contains("W72") == (w72 != W72::Nothing));
                assert!(r.complete() || t[2].contains("Switch 8") == backups.contains(&Locked));
                assert!(t[0] != "KEYS DESTROYED" || r.secure_chip && r.unreadable);
                assert!(!r.waits_for_lock() || t[0] == "KEYS DESTROYED");
            }
        }
    }
}

// ─── The wipe ────────────────────────────────────────────────────────────────

/// An M95P08: bytes, status register, W pin.
struct Chip {
    mem: Vec<u8>,
    status: u8,
    w_low: bool,
    enabled: bool,
    frame: Vec<u8>,
    selected: bool,
    /// Erases until the W pin goes low (someone turns the switch on).
    lock_after: Option<u32>,
    dead: bool,
}
impl Chip {
    fn new() -> Self {
        Chip {
            mem: (0..1 << 20).map(|i| (i * 7) as u8).collect(),
            status: 0,
            w_low: false,
            enabled: false,
            frame: Vec::new(),
            selected: false,
            lock_after: None,
            dead: false,
        }
    }
    fn at(&self) -> usize {
        self.frame[1..4]
            .iter()
            .fold(0, |a, &b| a << 8 | usize::from(b))
    }
    fn blank(&self) -> bool {
        self.mem.iter().all(|&b| b == 0xFF)
    }
}
impl SpiPort for Chip {
    fn select(&mut self, on: bool) {
        if self.selected && !on && !self.frame.is_empty() {
            match (self.frame[0], self.enabled) {
                (0x06, _) => self.enabled = true,
                (0x01, true) => {
                    if !(self.w_low && self.status & 0x80 != 0) {
                        self.status = self.frame[1] & 0xDC;
                    }
                    self.enabled = false;
                }
                (0x20, true) => {
                    if let Some(n) = self.lock_after.as_mut() {
                        *n -= 1;
                        if *n == 0 {
                            (self.w_low, self.status) = (true, 0x9C);
                        }
                    }
                    if self.status & 0x1C == 0 {
                        let s = self.at() & !4095;
                        self.mem[s..s + 4096].fill(0xFF);
                    }
                    self.enabled = false;
                }
                _ => {}
            }
        }
        self.selected = on;
        self.frame.clear();
    }
    fn transfer(&mut self, buf: &mut [u8]) -> Result<(), StorageError> {
        for b in buf {
            let n = self.frame.len();
            self.frame.push(*b);
            *b = match (self.frame[0], n) {
                _ if self.dead => 0xFF,
                (0x05, 1..) => self.status | u8::from(self.enabled) << 1,
                (0x9F, 1..=3) => [0x20, 0x00, 0x14][n - 1],
                (0x03, 4..) => self.mem[self.at() + n - 4],
                _ => 0,
            };
        }
        Ok(())
    }
    fn delay_us(&mut self, _: u32) {}
}

struct Big {
    mem: Vec<u8>,
    busy: u32,
    erases: u32,
}
impl Bulk for Big {
    fn probe(&mut self) -> Option<u32> {
        Some(self.mem.len() as u32)
    }
    fn read(&mut self, at: u32, buf: &mut [u8]) -> bool {
        buf.copy_from_slice(&self.mem[at as usize..][..buf.len()]);
        true
    }
    fn erase(&mut self) -> bool {
        (self.busy, self.erases) = (20, self.erases + 1);
        true
    }
    fn busy(&mut self) -> bool {
        self.busy -= 1;
        if self.busy == 0 {
            self.mem.fill(0xFF);
        }
        self.busy > 0
    }
    fn sleep_ms(&mut self, _: u32) {}
}

struct Box_ {
    flash: &'static Model,
    a: M95p<Chip>,
    b: M95p<Chip>,
    big: Big,
}
const USED: Job = Job { secure_chip: true };

impl Box_ {
    fn new() -> Self {
        let flash = Model::leak(map::END);
        for page in (map::STORE..map::WIPE).chain(map::KEYSTORE..map::END) {
            assert!(flash.program(page * PAGE + 4096, &[page as u8; QUAD]));
        }
        flash.tear(map::KEYSTORE * PAGE);
        let mut mem = std::vec![0xFF; 1 << 16];
        mem[40_000] = 0;
        Box_ {
            flash,
            a: M95p(Chip::new()),
            b: M95p(Chip::new()),
            big: Big {
                mem,
                busy: 0,
                erases: 0,
            },
        }
    }
    fn wipe(&mut self, secure_chip: bool) -> Report {
        wipe(
            USED,
            &mut Targets {
                flash: self.flash,
                a: &mut self.a,
                b: &mut self.b,
                secure_chip: &mut || secure_chip,
                bulk: Some(&mut self.big),
            },
            &mut |_| {},
        )
    }
    fn internal_blank(&self) -> bool {
        (map::STORE..map::WIPE)
            .chain(map::KEYSTORE..map::END)
            .all(|p| blank(self.flash, p))
    }
}

#[test]
fn everything_goes_and_the_rest_stays() {
    let mut d = Box_::new();
    let keep = map::IMAGE * PAGE;
    assert!(d.flash.program(keep, &[1; QUAD]));
    let r = d.wipe(true);
    assert!(r.complete() && r.bulk == Some(true), "{r:?}");
    assert!(d.internal_blank() && d.a.0.blank() && d.b.0.blank());
    let mut q = [0; QUAD];
    assert!(
        d.flash.read(keep, &mut q) && q == [1; QUAD],
        "the firmware itself"
    );
    assert_eq!(d.big.erases, 1);
    // A blank big chip isn't erased again.
    assert!(d.wipe(true).complete());
    assert_eq!(d.big.erases, 1);
}

#[test]
fn a_copy_left_behind_is_never_called_done() {
    // Locked by the switch from the start.
    let mut d = Box_::new();
    d.b.0.status = 0x9C;
    d.b.0.w_low = true;
    let r = d.wipe(true);
    assert_eq!(
        (r.backups, r.complete()),
        ([Wiped::Yes, Wiped::Locked], false)
    );
    assert!(!d.b.0.blank());
    assert_eq!(r.text(W72::Nothing)[1], "B ");
    // The switch goes off: the next try does it.
    d.b.0.w_low = false;
    assert!(d.wipe(true).complete() && d.b.0.blank());

    // Turned on halfway through.
    let mut d = Box_::new();
    d.a.0.lock_after = Some(100);
    assert_eq!(d.wipe(true).backups[0], Wiped::Locked);

    // No answer from a chip; none from a secure chip that was in use.
    let mut d = Box_::new();
    d.a.0.dead = true;
    let r = d.wipe(true);
    assert_eq!((r.backups[0], r.complete()), (Wiped::NoAnswer, false));
    let mut d = Box_::new();
    assert!(!d.wipe(false).complete());
}

/// Family 6: a locked backup holds the wipe up only until the lock goes off,
/// and only if its keys are known to be gone.
#[test]
fn locked_copies_wait_only_if_nobody_can_read_them() {
    use Wiped::*;
    let good = Report {
        internal: true,
        backups: [Locked, Yes],
        secure_chip: true,
        secure_chip_used: true,
        bulk: None,
        unreadable: true,
    };
    assert!(good.waits_for_lock() && !good.complete());
    assert_eq!(good.text(W72::Nothing)[0], "KEYS DESTROYED");
    for r in [
        Report {
            internal: false,
            ..good
        },
        Report {
            backups: [Locked, NoAnswer],
            ..good
        },
        Report {
            backups: [Failed, Yes],
            ..good
        },
        Report {
            backups: [Yes, Yes],
            ..good
        },
        Report {
            secure_chip: false,
            ..good
        },
        Report {
            unreadable: false,
            ..good
        },
    ] {
        assert!(!r.waits_for_lock(), "{r:?}");
    }
    for r in [
        Report {
            secure_chip: false,
            ..good
        },
        Report {
            unreadable: false,
            ..good
        },
    ] {
        assert_eq!(r.text(W72::Nothing)[0], "WIPE NOT DONE");
    }
}

#[test]
fn protection_holds_only_with_the_switch() {
    use crate::storage::mirror::MirrorChip;
    let mut c = M95p(Chip::new());
    c.protect(true).unwrap();
    assert!(c.write(0, &[1; 8]).is_err() && c.erase_sector(0).is_err());
    c.protect(false).unwrap();
    c.erase_sector(0).unwrap();
    // The switch may come first: the pin does nothing until SRWD is set.
    c.0.w_low = true;
    c.protect(true).unwrap();
    assert!(c.protect(false).is_err() && c.erase_sector(1).is_err());
    c.0.w_low = false;
    c.protect(false).unwrap();
}

// ─── The mark, and power cuts ────────────────────────────────────────────────

#[test]
fn the_mark_is_all_or_nothing() {
    for job in [USED, Job { secure_chip: false }] {
        let f = Model::leak(map::END);
        assert_eq!(requested(f), None);
        assert!(request(f, job));
        assert_eq!(requested(f), Some(job));
        assert!(finish(f));
        assert_eq!(requested(f), None);
        assert_eq!(f.refused(), 0);
    }
    // Torn: no wipe, and the next countdown can write it again.
    let f = Model::leak(map::END);
    f.cut_after(Some(1));
    assert!(!request(f, USED));
    f.cut_after(None);
    assert_eq!(requested(f), None);
    assert!(request(f, USED));
}

#[test]
fn a_cut_anywhere_only_delays_it() {
    let cuts = Cell::new(0);
    for n in (1..320).step_by(7) {
        let mut d = Box_::new();
        assert!(request(d.flash, USED));
        d.flash.cut_after(Some(n));
        let done = d.wipe(true).complete() && finish(d.flash);
        d.flash.cut_after(None);
        if done {
            continue;
        }
        cuts.set(cuts.get() + 1);
        match requested(d.flash) {
            Some(job) => {
                assert_eq!(job, USED);
                assert!(d.wipe(true).complete() && finish(d.flash));
            }
            // Cut while the mark went: all else was gone by then.
            None => {}
        }
        assert!(d.internal_blank() && d.a.0.blank() && d.b.0.blank(), "{n}");
        assert_eq!(requested(d.flash), None);
    }
    assert!(cuts.get() > 30);
}
