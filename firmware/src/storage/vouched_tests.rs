//! Three made-up memories and a made-up secure chip, with power cuts,
//! dead chips, damage, and old copies put back.

extern crate std;
use super::*;
use std::cell::Cell;
use std::{format, vec, vec::Vec};
use zeroize::Zeroizing;

std::thread_local! {
    /// Writes left before the power goes.
    static LEFT: Cell<Option<u32>> = const { Cell::new(None) };
    static OFF: Cell<bool> = const { Cell::new(false) };
    static WRITES: Cell<u32> = const { Cell::new(0) };
}

/// Count one write.  `None`: no power.  `Some(false)`: it goes during this.
pub(crate) fn op() -> Option<bool> {
    if OFF.get() {
        return None;
    }
    WRITES.set(WRITES.get() + 1);
    match LEFT.get() {
        Some(0) => {
            OFF.set(true);
            Some(false)
        }
        n => {
            LEFT.set(n.map(|n| n - 1));
            Some(true)
        }
    }
}

pub(crate) fn cut_after(n: Option<u32>) {
    LEFT.set(n);
    OFF.set(false);
    WRITES.set(0);
}

pub(crate) fn writes() -> u32 {
    WRITES.get()
}

const SIZE: usize = MEMORY_BYTES as usize;

#[derive(Clone)]
pub(crate) struct Mem {
    pub bytes: Vec<u8>,
    pub dead: bool,
    /// Reads work, writes don't.
    pub worn: bool,
    /// Sectors that no longer erase.
    pub stuck: Vec<u32>,
    /// Every erase and write there ever was, by sector.
    pub cycles: Vec<u32>,
    wear: crate::storage::wear::Wear,
    locked: bool,
}

impl Mem {
    pub fn new() -> Self {
        Mem {
            bytes: vec![0xFF; SIZE],
            dead: false,
            worn: false,
            stuck: Vec::new(),
            cycles: vec![0; SIZE / SECTOR],
            wear: crate::storage::wear::Wear::NEW,
            locked: false,
        }
    }
    fn fill(&mut self, seed: u32) {
        let mut x = seed | 1;
        for b in &mut self.bytes {
            x = x.wrapping_mul(0x0101_0101).wrapping_add(0x3039);
            *b = (x >> 24) as u8;
        }
    }
    fn holds(&self, what: &[u8]) -> bool {
        self.bytes.chunks(SECTOR).any(|s| &s[..what.len()] == what)
    }
}

impl MirrorChip for Mem {
    fn probe(&mut self) -> bool {
        !self.dead
    }
    fn read(&mut self, at: u32, buf: &mut [u8]) -> Result<(), StorageError> {
        if self.dead || OFF.get() {
            return Err(StorageError::ReadError);
        }
        buf.copy_from_slice(&self.bytes[at as usize..][..buf.len()]);
        Ok(())
    }
    fn write(&mut self, at: u32, data: &[u8]) -> Result<(), StorageError> {
        if self.dead || self.worn || self.locked {
            return Err(StorageError::WriteError);
        }
        let to = &mut self.bytes[at as usize..][..data.len()];
        assert!(to.iter().all(|&b| b == 0xFF), "written twice, {at:x}");
        let whole = op().ok_or(StorageError::WriteError)?;
        let n = if whole { data.len() } else { data.len() / 2 };
        to[..n].copy_from_slice(&data[..n]);
        self.wear.wrote(data.len().div_ceil(512) as u32);
        whole.then_some(()).ok_or(StorageError::WriteError)
    }
    fn erase_sector(&mut self, s: u32) -> Result<(), StorageError> {
        if self.dead || self.worn || self.locked {
            return Err(StorageError::EraseError);
        }
        // The firmware's own place.
        assert!(!(256..512).contains(&s));
        if self.stuck.contains(&s) {
            self.wear.note(s, Kind::EraseFailed);
            return Err(StorageError::EraseError);
        }
        let whole = op().ok_or(StorageError::EraseError)?;
        let n = if whole { SECTOR } else { SECTOR / 2 };
        self.wear.erased(s, 50_000);
        self.cycles[s as usize] += 1;
        self.bytes[s as usize * SECTOR..][..n].fill(0xFF);
        whole.then_some(()).ok_or(StorageError::EraseError)
    }
    fn protect(&mut self, on: bool) -> Result<(), StorageError> {
        self.locked = on;
        Ok(())
    }
    fn wear(&mut self, f: &mut dyn FnMut(&mut crate::storage::wear::Wear)) {
        f(&mut self.wear);
    }
}

/// The secure chip, as far as the medium needs it.
#[derive(Clone, Default)]
pub(crate) struct Chip52 {
    state: Option<State>,
    /// Gives no answer to this many questions.
    silent: u32,
    /// Does what it is told and loses the answer, this many times.
    mumbles: u32,
}

impl Witness for Chip52 {
    fn state(&mut self) -> Result<Option<State>, ChipError> {
        if OFF.get() || self.silent > 0 {
            self.silent = self.silent.saturating_sub(1);
            return Err(ChipError::Link);
        }
        Ok(self.state.clone())
    }
    fn commit(&mut self, next: &State) -> Result<(), ChipError> {
        if self.silent > 0 {
            self.silent -= 1;
            return Err(ChipError::Link);
        }
        let now = self.state.as_ref().map_or(0, |s| s.number);
        assert_eq!(next.number, now + 1);
        let whole = op().ok_or(ChipError::Link)?;
        if whole {
            self.state = Some(next.clone());
        }
        if self.mumbles > 0 {
            self.mumbles -= 1;
            return Err(ChipError::Link);
        }
        whole.then_some(()).ok_or(ChipError::Link)
    }
}

#[derive(Clone)]
pub(crate) struct Board {
    pub mem: [Mem; 3],
    pub chip: Chip52,
    pub locked: bool,
}

impl Board {
    pub fn new() -> Self {
        Board {
            mem: [Mem::new(), Mem::new(), Mem::new()],
            chip: Chip52::default(),
            locked: false,
        }
    }
    pub fn start(&mut self) -> Medium<'_> {
        for m in &mut self.mem {
            // It was in RAM.
            m.wear = crate::storage::wear::Wear::NEW;
        }
        let [f, a, b] = &mut self.mem;
        let key = |n| Zeroizing::new([n; 32]);
        Medium::open([f, a, b], &mut self.chip, key(7), key(9), self.locked)
    }
}

/// Sectors that the tests use: both ends, and each leaf.
const USED: [usize; 6] = [0, 1, 119, 120, 250, SECTORS - 1];

type Picture = Vec<Vec<u8>>;

fn picture(m: &mut Medium<'_>) -> Picture {
    USED.iter()
        .map(|&s| {
            let mut v = vec![0; SECTOR];
            m.read(s, 0, &mut v)
                .unwrap_or_else(|e| panic!("sector {s}: {e:?}"));
            v
        })
        .collect()
}

pub(crate) fn set(m: &mut Medium<'_>, s: usize, n: u8) -> Result<(), StorageError> {
    m.erase(s)?;
    m.program(s, 0, &[n; 100])?;
    m.commit()
}

/// Three states written.
pub(crate) fn lived() -> Board {
    let mut b = Board::new();
    let mut m = b.start();
    assert_eq!(m.standing(), Standing::Ready);
    for (i, s) in USED.into_iter().enumerate() {
        set(&mut m, s, i as u8 + 1).unwrap();
    }
    drop(m);
    b
}

#[test]
fn it_behaves_like_nor_flash_across_restarts() {
    let mut b = Board::new();
    let mut plain = vec![0xFFu8; SECTORS * SECTOR];
    let mut x = 77u32;
    let mut next = |n: usize| {
        x ^= x << 13;
        x ^= x >> 17;
        x ^= x << 5;
        x as usize % n
    };
    for _ in 0..12 {
        let mut m = b.start();
        assert_eq!(m.standing(), Standing::Ready);
        for _ in 0..60 {
            let s = USED[next(USED.len())];
            if next(8) == 0 {
                m.erase(s).unwrap();
                plain[s * SECTOR..][..SECTOR].fill(0xFF);
            } else {
                let n = 1 + next(300);
                let at = next(SECTOR - n);
                let data: Vec<u8> = (0..n).map(|_| next(256) as u8).collect();
                m.program(s, at, &data).unwrap();
                for (p, d) in plain[s * SECTOR + at..].iter_mut().zip(&data) {
                    *p &= d;
                }
            }
            if next(6) == 0 {
                m.commit().unwrap();
            }
        }
        m.commit().unwrap();
        for s in 0..SECTORS {
            let mut v = vec![0; SECTOR];
            m.read(s, 0, &mut v).unwrap();
            assert!(v == plain[s * SECTOR..][..SECTOR], "sector {s}");
        }
        assert!(m.health().whole() && m.health().repairs() == 0);
    }
}

/// With every set of memories that answer, the power goes at every write of
/// a change, and again at the start after it.  Then the old state is there
/// or the new one, the new one if it was confirmed.
#[test]
fn a_cut_at_every_write_leaves_the_old_or_the_new_state() {
    let (mut olds, mut news) = (0, 0);
    for dead in 0..7u8 {
        let mut b = lived();
        for c in 0..3 {
            b.mem[c].dead = dead & 1 << c != 0;
        }
        let old = picture(&mut b.start());
        let change = |m: &mut Medium<'_>| -> Result<(), StorageError> {
            // One that replaces, one that appends, one that deletes.
            m.erase(1)?;
            m.program(1, 0, &[0x77; 500])?;
            m.program(250, 2000, &[0x66; 32])?;
            m.erase(0)?;
            m.commit()
        };
        cut_after(None);
        let new = {
            let mut done = b.clone();
            let mut m = done.start();
            cut_after(None);
            change(&mut m).unwrap();
            picture(&mut m)
        };
        let writes = WRITES.get();
        assert!(writes > 8, "{writes}");
        for cut in 0..=writes {
            let mut b = b.clone();
            let mut m = b.start();
            cut_after(Some(cut));
            let done = change(&mut m).is_ok();
            drop(m);
            // Once more while it starts again.
            cut_after(Some(cut % 5));
            drop(b.start());
            cut_after(None);
            let mut m = b.start();
            let what = format!("dead {dead:b}, cut {cut}");
            assert_eq!(m.standing(), Standing::Ready, "{what}");
            let is = picture(&mut m);
            assert!(is == new || !done && is == old, "{what}");
            if is == new {
                news += 1;
            } else {
                olds += 1;
            }
            set(&mut m, 119, 0x55).unwrap();
            drop(m);
            let mut m = b.start();
            assert!(picture(&mut m)[2][..100] == [0x55; 100], "{what}");
            assert_eq!(m.health().unrepaired, 0);
        }
    }
    assert!(olds > 20 && news > 20, "{olds} {news}");
}

/// "Done" means that what was replaced is on no memory any more.
#[test]
fn a_deleted_sector_is_gone_everywhere() {
    let mut b = lived();
    assert!(b.mem.iter().all(|m| m.holds(&[1; 100])));
    let mut m = b.start();
    m.erase(USED[0]).unwrap();
    m.commit().unwrap();
    drop(m);
    assert!(b.mem.iter().all(|m| !m.holds(&[1; 100])));
}

/// What a cut between "it counts" and the erasing leaves is found later.
#[test]
fn the_check_erases_what_a_cut_left_behind() {
    let mut met = 0;
    for cut in 0..60 {
        let mut b = lived();
        let mut m = b.start();
        cut_after(Some(cut));
        let _ = m.erase(USED[0]);
        let _ = m.commit();
        drop(m);
        cut_after(None);
        let mut m = b.start();
        let gone = picture(&mut m)[0][0] == 0xFF;
        drop(m);
        if !gone {
            continue;
        }
        met += u32::from(b.mem.iter().any(|m| m.holds(&[1; 100])));
        b.start().check_all();
        assert!(b.mem.iter().all(|m| !m.holds(&[1; 100])), "cut {cut}");
    }
    assert!(met > 0);
}

#[test]
fn any_one_or_two_memories_may_die_and_new_ones_are_filled() {
    let mut b = lived();
    let want = picture(&mut b.start());
    for lost in 1..7u8 {
        for how in 0..3 {
            let mut b = b.clone();
            for c in (0..3).filter(|c| lost & 1 << c != 0) {
                match how {
                    0 => b.mem[c].dead = true,
                    1 => b.mem[c] = Mem::new(),
                    _ => b.mem[c].fill(c as u32 + 5),
                }
            }
            let mut m = b.start();
            assert_eq!(m.standing(), Standing::Ready);
            assert!(picture(&mut m) == want, "lost {lost:b}, {how}");
            let good = if how == 0 {
                3 - lost.count_ones() as usize
            } else {
                3
            };
            assert_eq!(m.good_copies(), good);
            assert_eq!(m.health().whole(), good == 3);
            set(&mut m, 0, 0x42).unwrap();
            drop(m);
            if how > 0 {
                // Each is whole by itself now.
                for c in 0..3 {
                    let mut alone = b.clone();
                    for o in (0..3).filter(|&o| o != c) {
                        alone.mem[o].dead = true;
                    }
                    let mut m = alone.start();
                    assert_eq!(picture(&mut m)[0][..100], [0x42; 100]);
                    assert!(picture(&mut m)[1..] == want[1..]);
                }
            }
        }
    }
}

/// Every place on two of the three is damaged, another two each time, root
/// pages and leaves too: the parts add up to the whole.
#[test]
fn parts_are_put_together_from_wherever_they_are() {
    let good = lived();
    let mut whole = good.clone();
    let want = picture(&mut whole.start());
    for keep in [[0, 1, 2], [1, 2, 0], [2, 0, 1], [2, 2, 1]] {
        let mut b = good.clone();
        let mut n = 0;
        for s in (0..SIZE / SECTOR).filter(|s| !(256..512).contains(s)) {
            // All three use the same places here.
            if b.mem[0].bytes[s * SECTOR..][..SECTOR] == [0xFF; SECTOR] {
                continue;
            }
            for c in (0..3).filter(|&c| c != keep[n % 3]) {
                b.mem[c].bytes[s * SECTOR + 77] ^= 4;
                b.mem[c].bytes[s * SECTOR + 1300] ^= 4;
                // Every root page in there.
                if s >= 512 && s < 544 {
                    for p in 0..16 {
                        b.mem[c].bytes[s * SECTOR + p * ROOT_LEN + 9] ^= 4;
                    }
                }
            }
            n += 1;
        }
        assert!(n >= 10);
        let mut m = b.start();
        assert_eq!(m.standing(), Standing::Ready);
        assert!(picture(&mut m) == want);
        assert!(m.health().whole() && m.health().repairs() > 0);
        drop(m);
        let mut m = b.start();
        assert_eq!(m.health().repairs(), 0, "repaired for good");
    }
}

/// A sector that is gone everywhere is an error there, and nowhere else.
#[test]
fn what_is_lost_everywhere_costs_only_itself() {
    let mut b = lived();
    for m in &mut b.mem {
        let at = m
            .bytes
            .chunks(SECTOR)
            .position(|s| s[..100] == [3; 100])
            .unwrap();
        m.bytes[at * SECTOR + 5] ^= 1;
    }
    let mut m = b.start();
    assert_eq!(m.standing(), Standing::Ready);
    assert_eq!(m.health().unrepaired, 1);
    let mut v = [0; 8];
    assert!(m.read(USED[2], 0, &mut v).is_err());
    assert!(m.program(USED[2], 200, &[0]).is_err());
    m.read(USED[3], 0, &mut v).unwrap();
    assert_eq!(v, [4; 8]);
    set(&mut m, USED[2], 0x31).unwrap();
    m.read(USED[2], 0, &mut v).unwrap();
    assert_eq!(v, [0x31; 8]);
}

#[test]
fn damage_met_while_running_is_read_around_and_repaired() {
    let mut b = lived();
    let want = picture(&mut b.start());
    for c in 0..2 {
        for s in 0..256 {
            b.mem[c].bytes[s * SECTOR + 9] ^= 0x10;
        }
    }
    // As if it had happened after the start.
    let clean = lived();
    let hurt = core::mem::replace(&mut b.mem, clean.mem.clone());
    b.chip = clean.chip.clone();
    let mut m = b.start();
    for c in 0..2 {
        for (s, h) in hurt[c].bytes.chunks(SECTOR).enumerate().take(256) {
            // SAFETY: a test; the same memory the medium holds.
            m.memory[c].erase_sector(s as u32).unwrap();
            if h.iter().any(|&b| b != 0xFF) {
                m.memory[c].write((s * SECTOR) as u32, h).unwrap();
            }
        }
    }
    m.cached = None;
    assert!(picture(&mut m) == want);
    assert!(m.repair_due() && !m.health().whole());
    m.repair();
    assert!(!m.repair_due() && m.health().whole());
    drop(m);
    assert_eq!(b.start().health().repairs(), 0);
}

#[test]
fn old_copies_are_refused_until_accepted() {
    let mut b = lived();
    let mut m = b.start();
    for n in 1..=5 {
        set(&mut m, 0, 0x80 + n).unwrap();
    }
    drop(m);
    let old = b.mem.clone();
    for (again, back) in [(1u32, 0x85), (3, 0x85)] {
        let mut m = b.start();
        for n in 0..again {
            set(&mut m, 0, 0xA0 + n as u8).unwrap();
        }
        drop(m);
        let mut b = b.clone();
        b.mem = old.clone();
        let mut m = b.start();
        let Standing::Behind(by) = m.standing() else {
            panic!("{:?}", m.standing())
        };
        assert!(by >= again);
        // It can be looked at and not changed.
        assert_eq!(picture(&mut m)[0][..100], [back; 100]);
        assert!(m.program(0, 300, &[0]).is_err() && m.erase(0).is_err());
        assert!(m.commit().is_err());
        drop(m);
        let mut m = b.start();
        m.accept().unwrap();
        set(&mut m, 1, 0x33).unwrap();
        assert!(m.accept().is_err());
        drop(m);
        let mut m = b.start();
        assert_eq!(m.standing(), Standing::Ready);
        assert_eq!(picture(&mut m)[0][..100], [back; 100]);
    }
}

/// One newer copy is enough, wherever it is, and it wins against two old
/// ones.
#[test]
fn a_memory_that_missed_changes_is_caught_up() {
    for newest in 0..3 {
        let mut b = lived();
        let old = b.mem.clone();
        for c in (0..3).filter(|&c| c != newest) {
            b.mem[c].dead = true;
        }
        let mut m = b.start();
        assert_eq!(m.good_copies(), 1);
        for n in 1..40 {
            set(&mut m, 0, n).unwrap();
        }
        let want = picture(&mut m);
        drop(m);
        for c in (0..3).filter(|&c| c != newest) {
            b.mem[c] = old[c].clone();
        }
        assert!(b.start().health().whole());
        for c in 0..3 {
            let mut alone = b.clone();
            for o in (0..3).filter(|&o| o != c) {
                alone.mem[o].dead = true;
            }
            assert!(picture(&mut alone.start()) == want);
        }
    }
}

/// Two histories from one state: same number, other content.
#[test]
fn a_fork_with_the_same_number_is_not_taken() {
    let b = lived();
    let (mut one, mut other) = (b.clone(), b.clone());
    set(&mut one.start(), 0, 0x11).unwrap();
    set(&mut other.start(), 0, 0x22).unwrap();
    let number = |b: &Board| b.chip.state.as_ref().unwrap().number;
    assert_eq!(number(&one), number(&other));
    one.mem = other.mem.clone();
    assert!(!matches!(one.start().standing(), Standing::Ready));
    // With one right copy left the forked ones are rewritten.
    let mut mixed = b.clone();
    set(&mut mixed.start(), 0, 0x11).unwrap();
    mixed.mem[0] = other.mem[0].clone();
    mixed.mem[1] = other.mem[1].clone();
    let mut m = mixed.start();
    assert_eq!(picture(&mut m)[0][..100], [0x11; 100]);
    drop(m);
    assert!(mixed.mem.iter().all(|m| !m.holds(&[0x22; 100])));
}

/// What was written and not vouched for is never taken, however often it is
/// put back.
#[test]
fn an_unfinished_change_is_dropped() {
    let mut b = lived();
    let want = picture(&mut b.start());
    let chip = b.chip.clone();
    set(&mut b.start(), 0, 0x99).unwrap();
    b.chip = chip;
    let mut m = b.start();
    // The old state was erased with the change: only an old copy is left.
    assert!(!matches!(m.standing(), Standing::Ready | Standing::Stuck));
    drop(m);
    let mut b = lived();
    let mut m = b.start();
    m.erase(0).unwrap();
    drop(m);
    m = b.start();
    assert!(picture(&mut m) == want);
}

#[test]
fn locked_backups_stay_as_they_are_and_catch_up_later() {
    let mut b = lived();
    b.locked = true;
    let before = b.mem.clone();
    let mut m = b.start();
    set(&mut m, 0, 0x61).unwrap();
    set(&mut m, 1, 0x62).unwrap();
    assert_eq!(m.health().chip_ok, [false; 2]);
    assert!(!m.health().main_lost);
    // New keys are still allowed: this is a switch, not a fault.
    assert_eq!(m.good_copies(), 3);
    let want = picture(&mut m);
    drop(m);
    assert!(b.mem[1].bytes == before[1].bytes && b.mem[2].bytes == before[2].bytes);
    // Restarting changes nothing about it.
    let mut m = b.start();
    assert!(picture(&mut m) == want);
    m.check_all();
    drop(m);
    assert!(b.mem[1].bytes == before[1].bytes && b.mem[2].bytes == before[2].bytes);
    // Unlocked while it runs.
    let mut u = b.clone();
    let mut m = u.start();
    m.lock_backups(false);
    assert!(m.health().whole());
    drop(m);
    u.locked = false;
    u.mem[0].dead = true;
    u.mem[1].dead = true;
    assert!(picture(&mut u.start()) == want);
    // Locked, and the flash dies: what the backups lack is missing.
    b.mem[0].dead = true;
    let mut m = b.start();
    assert_eq!(m.standing(), Standing::Behind(2));
    assert!(m.accept().is_err(), "nothing can be written");
    assert_eq!(m.standing(), Standing::Behind(2));
    m.lock_backups(false);
    m.accept().unwrap();
    assert_eq!(picture(&mut m)[0][..100], [1; 100]);
}

/// Locked and the flash broken: reading goes on, every change is refused,
/// and none of it is stuck.
#[test]
fn nothing_can_change_with_the_flash_gone_and_the_backups_locked() {
    let mut b = lived();
    b.locked = true;
    b.mem[0].dead = true;
    let want = picture(&mut lived().start());
    let mut m = b.start();
    assert_eq!(set(&mut m, 0, 5), Err(StorageError::EraseError));
    assert_eq!(m.program(0, 300, &[0]), Err(StorageError::WriteError));
    assert!(picture(&mut m) == want);
    m.lock_backups(false);
    set(&mut m, 0, 5).unwrap();
}

#[test]
fn a_memory_that_takes_no_writes_is_left_out() {
    for c in 0..3 {
        let mut b = lived();
        b.mem[c].worn = true;
        let mut m = b.start();
        set(&mut m, 0, 0x71).unwrap();
        set(&mut m, 1, 0x72).unwrap();
        assert_eq!(m.good_copies(), 2);
        m.check_all();
        assert_eq!(picture(&mut m)[0][..100], [0x71; 100]);
        drop(m);
        b.mem[c].worn = false;
        assert!(b.start().health().whole());
    }
}

#[test]
fn a_secure_chip_that_is_silent_for_a_moment_is_asked_again() {
    for (silent, mumbles) in [(1, 0), (2, 0), (0, 1), (0, 2)] {
        let mut b = lived();
        // SAFETY: a test; the medium only looks at it when it commits.
        let chip: *mut Chip52 = &mut b.chip;
        let mut m = b.start();
        unsafe { ((*chip).silent, (*chip).mumbles) = (silent, mumbles) };
        set(&mut m, 0, 0x51).unwrap();
        drop(m);
        assert_eq!(picture(&mut b.start())[0][..100], [0x51; 100]);
    }
    let mut b = lived();
    let want = picture(&mut b.start());
    let chip: *mut Chip52 = &mut b.chip;
    let mut m = b.start();
    // SAFETY: as above.
    unsafe { (*chip).silent = 1000 };
    assert!(set(&mut m, 0, 0x51).is_err());
    assert_eq!(m.standing(), Standing::Stuck);
    assert!(m.read(0, 0, &mut [0]).is_err(), "it may or may not count");
    drop(m);
    assert_eq!(b.start().standing(), Standing::NoWitness);
    b.chip.silent = 0;
    assert!(picture(&mut b.start()) == want);
}

#[test]
fn another_boxs_memories_or_chip_open_nothing() {
    let (mut a, b) = (lived(), lived());
    // A new secure chip: the old one's states are worth nothing.
    a.chip = Chip52::default();
    assert_eq!(a.start().standing(), Standing::Foreign);
    // Blank memories, and the chip knows a state.
    let mut a = lived();
    a.mem = Board::new().mem;
    assert_eq!(a.start().standing(), Standing::Empty);
    assert!(a.start().read(0, 0, &mut [0]).is_err());
    // Another main chip's memories.
    let mut a = lived();
    let [x, y, z] = &mut a.mem;
    let key = |n| Zeroizing::new([n; 32]);
    let m = Medium::open([x, y, z], &mut a.chip, key(8), key(9), false);
    assert_eq!(m.standing(), Standing::Empty);
    drop(m);
    // Garbage in new memories doesn't stop a new device.
    let mut n = Board::new();
    n.mem[1].fill(3);
    assert!(n.start().health().whole());
    let _ = b;
}

#[test]
fn a_reset_starts_empty_under_a_new_key_and_goes_on_counting() {
    let mut b = lived();
    let old = b.clone();
    let number = b.chip.state.as_ref().unwrap().number;
    let mut m = b.start();
    m.reset(Zeroizing::new([0xCC; 32])).unwrap();
    assert!(picture(&mut m).iter().flatten().all(|&b| b == 0xFF));
    set(&mut m, 0, 1).unwrap();
    m.check_all();
    drop(m);
    let s = b.chip.state.clone().unwrap();
    assert_eq!((s.number, *s.key), (number + 2, [0xCC; 32]));
    assert!(b.mem.iter().all(|m| !m.holds(&[2; 100])));
    b.mem = old.mem;
    assert!(matches!(b.start().standing(), Standing::Behind(_)));
}

/// After a wipe the secure chip keeps its number and has no key.
#[test]
fn a_wiped_box_starts_as_a_new_one() {
    for memories_too in [false, true] {
        let mut b = lived();
        let s = b.chip.state.as_mut().unwrap();
        let n = s.number;
        (s.root, s.key) = ([0; 32], Zeroizing::new([0; 32]));
        if memories_too {
            b.mem = Board::new().mem;
        }
        let mut m = b.start();
        assert_eq!(m.standing(), Standing::Ready);
        assert!(picture(&mut m).iter().flatten().all(|&b| b == 0xFF));
        drop(m);
        let s = b.chip.state.as_ref().unwrap();
        assert_eq!((s.number, *s.key), (n + 1, [9; 32]));
    }
}

/// Many more changes than there are places and root pages.
#[test]
fn it_goes_on_for_a_long_time() {
    let mut b = lived();
    for round in 0..4u32 {
        let mut m = b.start();
        for n in 0..400u32 {
            m.erase(USED[n as usize % 6]).unwrap();
            m.program(USED[n as usize % 6], 0, &(round * 1000 + n).to_le_bytes())
                .unwrap();
            m.commit().unwrap();
        }
        assert!(m.health().whole());
        let want = picture(&mut m);
        drop(m);
        assert!(picture(&mut b.start()) == want);
    }
}

/// The daily check finds what nobody reads, and a chip plugged back in.
#[test]
fn the_check_finds_damage_nobody_has_met() {
    let mut b = lived();
    let raw: *mut [Mem; 3] = &mut b.mem;
    let mut m = b.start();
    for c in 0..3 {
        // SAFETY: a test, between two uses.
        let mem = unsafe { &mut (*raw)[c] };
        let at = mem
            .bytes
            .chunks(SECTOR)
            .position(|s| s[..100] == [c as u8 + 1; 100])
            .unwrap();
        mem.bytes[at * SECTOR + 4095] ^= 0x80;
    }
    m.check_all();
    assert!(m.health().whole());
    assert_eq!(m.health().repairs(), 3);
    // SAFETY: as above.
    unsafe { (*raw)[2].dead = true };
    set(&mut m, 0, 0x5A).unwrap();
    assert_eq!(m.health().chip_ok, [true, false]);
    // SAFETY: as above.
    unsafe { (*raw)[2].dead = false };
    m.check_all();
    let h = m.health();
    assert_eq!((h.main_lost, h.chip_ok), (false, [true; 2]));
    assert!(h.chip_errors > 0, "remembered until the next start");
}
