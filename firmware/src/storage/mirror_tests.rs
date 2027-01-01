//! The three-copy store under the real key store: damage, swapped chips and
//! power cuts.
extern crate std;
use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::vec;
use std::vec::Vec;

use pico2hsm_core::error::StorageError;
use pico2hsm_core::key::KeyId;
use zeroize::Zeroizing;

use super::keystore_v2::tests::key;
use super::keystore_v2::{FlashKeyStoreV2, StoreStatus};
use super::mirror::{Health, M95p32, MirrorChip, Mirrored, SpiPort, CHIP_BYTES};
use super::retry_counter::RetryCounterBackend;
use super::retry_counter::{CounterFlash, CounterLog, CounterState, Credential};
use super::store_v2::{Media, StoreFlash};
use super::twin_log::TwinLog;
use super::KeyStore;

const SS: usize = 4096;
const SMK: [u8; 32] = [9; 32];
const SECTORS: usize = 64;
const LOG: u32 = 8;

std::thread_local! {
    /// Writes left before a power cut (`usize::MAX`: no cut).
    static BUDGET: Cell<usize> = const { Cell::new(usize::MAX) };
    static DEAD: Cell<bool> = const { Cell::new(false) };
}
fn cut_after(n: usize) {
    BUDGET.set(n);
    DEAD.set(false);
}
/// What becomes of a write: all of it, the one the cut interrupts, nothing.
enum Op {
    Full,
    Torn,
    Dead,
}
fn op() -> Op {
    match BUDGET.get() {
        usize::MAX => Op::Full,
        0 if DEAD.replace(true) => Op::Dead,
        0 => Op::Torn,
        n => {
            BUDGET.set(n - 1);
            Op::Full
        }
    }
}

#[derive(Clone, Copy, PartialEq)]
enum Kind {
    Nor,
    /// A page EEPROM; `false`: it does not answer.
    Chip(bool),
}

/// A memory that outlives the boot.
#[derive(Clone)]
struct Mem(Rc<RefCell<Vec<u8>>>, Kind, Rc<Cell<bool>>);

impl Mem {
    fn new(sectors: usize, kind: Kind) -> Self {
        Mem(
            Rc::new(RefCell::new(vec![0xFF; sectors * SS])),
            kind,
            Rc::default(),
        )
    }
    fn copy(&self) -> Self {
        Mem(
            Rc::new(RefCell::new(self.0.borrow().clone())),
            self.1,
            Rc::default(),
        )
    }
    fn get(&self, offset: u32, buf: &mut [u8]) {
        buf.copy_from_slice(&self.0.borrow()[offset as usize..][..buf.len()]);
    }
    fn and(&self, offset: u32, data: &[u8]) -> Result<(), StorageError> {
        let (n, r) = match op() {
            Op::Full => (data.len(), Ok(())),
            Op::Torn => (data.len() / 2, Err(StorageError::WriteError)),
            Op::Dead => (0, Err(StorageError::WriteError)),
        };
        for (i, d) in data[..n].iter().enumerate() {
            self.0.borrow_mut()[offset as usize + i] &= d;
        }
        r
    }
    fn erase(&self, sector: u32) -> Result<(), StorageError> {
        let (n, r) = match op() {
            Op::Full => (SS, Ok(())),
            Op::Torn => (SS / 2, Err(StorageError::EraseError)),
            Op::Dead => (0, Err(StorageError::EraseError)),
        };
        self.0.borrow_mut()[sector as usize * SS..][..n].fill(0xFF);
        r
    }
    fn wreck(&self, sector: usize) {
        for (i, b) in self.0.borrow_mut()[sector * SS..][..SS]
            .iter_mut()
            .enumerate()
        {
            *b = (i * 37 + 11) as u8;
        }
    }
    fn flip(&self, at: usize, mask: u8) {
        self.0.borrow_mut()[at] ^= mask;
    }
    /// Sectors that hold anything.
    fn used(&self) -> Vec<usize> {
        let m = self.0.borrow();
        (0..m.len() / SS)
            .filter(|s| m[s * SS..][..SS].iter().any(|&b| b != 0xFF))
            .collect()
    }
}

impl StoreFlash for Mem {
    fn media(&self) -> Media {
        Media::Nor
    }
    fn sectors(&self) -> u32 {
        (self.0.borrow().len() / SS) as u32
    }
    fn read(&mut self, offset: u32, buf: &mut [u8]) -> Result<(), StorageError> {
        self.get(offset, buf);
        Ok(())
    }
    fn program(&mut self, offset: u32, data: &[u8]) -> Result<(), StorageError> {
        self.and(offset, data)
    }
    fn erase_sector(&mut self, sector: u32) -> Result<(), StorageError> {
        self.erase(sector)
    }
}

/// Part of a memory (each copy of the counter log).
#[derive(Clone)]
struct Part(Mem, u32);
impl CounterFlash for Part {
    fn read(&mut self, offset: u32, buf: &mut [u8]) -> Result<(), StorageError> {
        self.0.get(self.1 * SS as u32 + offset, buf);
        Ok(())
    }
    fn program(&mut self, offset: u32, data: &[u8]) -> Result<(), StorageError> {
        self.0.and(self.1 * SS as u32 + offset, data)
    }
    fn erase_sector(&mut self, sector: u32) -> Result<(), StorageError> {
        self.0.erase(self.1 + sector)
    }
}

impl MirrorChip for Mem {
    fn probe(&mut self) -> bool {
        self.1 == Kind::Chip(true)
    }
    fn read(&mut self, offset: u32, buf: &mut [u8]) -> Result<(), StorageError> {
        self.get(offset, buf);
        Ok(())
    }
    fn write(&mut self, offset: u32, data: &[u8]) -> Result<(), StorageError> {
        if self.2.get() {
            return Err(StorageError::WriteError);
        }
        for (i, p) in data.chunks(512).enumerate() {
            let at = offset as usize + i * 512;
            assert_eq!(at / 512, (at + p.len() - 1) / 512, "crosses a page");
            match op() {
                Op::Full => {}
                Op::Torn => {
                    // A cut page write can lose the whole page.
                    self.0.borrow_mut()[at / 512 * 512..][..512].fill(0xFF);
                    return Err(StorageError::WriteError);
                }
                Op::Dead => return Err(StorageError::WriteError),
            }
            self.0.borrow_mut()[at..at + p.len()].copy_from_slice(p);
        }
        Ok(())
    }
    fn erase_sector(&mut self, sector: u32) -> Result<(), StorageError> {
        self.erase(sector)
    }
}

type Ks = FlashKeyStoreV2<Mirrored<Mem, Part, Mem, Mem>, Part, CounterLog<TwinLog<Part, Part>>>;

struct Dev {
    store: Mem,
    tags: Mem,
    bind: Mem,
    log: Mem,
    a: Mem,
    b: Mem,
}

impl Dev {
    fn new() -> Self {
        let chip = || Mem::new(CHIP_BYTES as usize / SS, Kind::Chip(true));
        Dev {
            store: Mem::new(SECTORS, Kind::Nor),
            tags: Mem::new(4, Kind::Nor),
            bind: Mem::new(8, Kind::Nor),
            log: Mem::new(2 * LOG as usize, Kind::Nor),
            a: chip(),
            b: chip(),
        }
    }
    fn copy(&self) -> Self {
        Dev {
            store: self.store.copy(),
            tags: self.tags.copy(),
            bind: self.bind.copy(),
            log: self.log.copy(),
            a: self.a.copy(),
            b: self.b.copy(),
        }
    }
    /// Boot in the firmware's order.
    fn boot(&self) -> (Ks, Result<(), StorageError>) {
        let mut m = Mirrored::open(
            self.store.clone(),
            Part(self.tags.clone(), 0),
            4,
            self.a.clone(),
            self.b.clone(),
        )
        .unwrap();
        let _ = m.scrub();
        let mut ks = Ks::new(m, Some(Zeroizing::new(SMK)));
        let twin = TwinLog::open(Part(self.log.clone(), 0), Part(self.log.clone(), LOG), LOG);
        ks.note_log_repairs(twin.repaired());
        ks.attach_retry_counters(CounterLog::open(twin, LOG));
        let _ = ks.attach_binding(Part(self.bind.clone(), 0), 8);
        let r = ks.init();
        (ks, r)
    }
    fn up(&self) -> Ks {
        let (ks, r) = self.boot();
        assert_eq!((r, ks.status()), (Ok(()), StoreStatus::Up));
        ks
    }
    fn internal(&self) -> [&Mem; 4] {
        [&self.store, &self.tags, &self.bind, &self.log]
    }
    /// The three copies are the same.
    fn assert_mirrored(&self) {
        let s = self.store.0.borrow();
        assert!(self.a.0.borrow()[..s.len()] == s[..], "chip A differs");
        assert!(self.b.0.borrow()[..s.len()] == s[..], "chip B differs");
        for h in 0..LOG as usize * SS {
            let l = self.log.0.borrow();
            assert_eq!(l[h], l[h + LOG as usize * SS]);
        }
    }
}

/// The object and snapshot sectors are the same (every boot adds a record to
/// the journal in sectors 0..16).
fn assert_same(x: &Mem, y: &Mem) {
    let (x, y) = (x.0.borrow(), y.0.borrow());
    let diff: Vec<_> = (16 * SS..x.len()).filter(|&i| x[i] != y[i]).collect();
    assert!(diff.is_empty(), "{} bytes from {}", diff.len(), diff[0]);
}

const PIN: Credential = Credential::ScHsmUserPin;
fn pin_state() -> CounterState {
    CounterState {
        failures_total: 7,
        failures_at_reset: 5,
        allowance: 3,
    }
}

fn tag(ks: &mut Ks, id: u32) -> Option<u8> {
    ks.fetch_key(KeyId(id)).unwrap().map(|k| k.private_key[0])
}
fn assert_keys(ks: &mut Ks) {
    for id in 1..=6u32 {
        assert_eq!(tag(ks, id), Some(id as u8), "key {id}");
    }
    let log = ks.retry_counters().unwrap();
    assert_eq!(log.get(PIN), Ok(Some(pin_state())));
}
fn health(ks: &Ks) -> Health {
    ks.storage_health().unwrap()
}

/// Six keys, one spent PIN try.
fn used_device() -> Dev {
    cut_after(usize::MAX);
    let d = Dev::new();
    let mut ks = d.up();
    assert_eq!(health(&ks).repairs(), 0);
    for id in 1..=6u32 {
        ks.save_key(&key(id, id as u8)).unwrap();
    }
    ks.retry_counters().unwrap().put(PIN, pin_state()).unwrap();
    d.assert_mirrored();
    let mut ks = d.up();
    assert_keys(&mut ks);
    assert_eq!(health(&ks).repairs(), 0);
    d
}

#[test]
fn any_one_ruined_sector_in_any_memory_is_repaired() {
    let good = used_device();
    let mut n = 0;
    for m in 0..6 {
        let pick = |d: &Dev| match m {
            4 => d.a.clone(),
            5 => d.b.clone(),
            i => d.internal()[i].clone(),
        };
        for s in pick(&good).used() {
            let d = good.copy();
            pick(&d).wreck(s);
            let mut ks = d.up();
            assert_keys(&mut ks);
            d.assert_mirrored();
            let h = health(&ks);
            assert_eq!(h.unrepaired, 0);
            // Every case is seen, but a lost tag bank (3 copies agree).
            assert!(m == 1 || h.repairs() > 0, "memory {m} sector {s}: {h:?}");
            // Settled: the next boot finds nothing.
            let mut ks = d.up();
            assert_keys(&mut ks);
            assert_eq!(health(&ks).repairs(), 0, "memory {m} sector {s}");
            n += 1;
        }
    }
    assert!(n > 20, "{n}");
}

#[test]
fn single_bit_flips_in_the_store_are_repaired_in_place() {
    let good = used_device();
    for s in good.store.used() {
        for at in [0, 31, 700, 4095] {
            let d = good.copy();
            d.store.flip(s * SS + at, 0x10);
            let mut ks = d.up();
            assert_keys(&mut ks);
            assert_eq!(health(&ks).internal_repaired, 1);
            assert_same(&d.store, &good.store);
        }
    }
}

#[test]
fn damage_while_running_is_repaired_on_request() {
    let d = used_device();
    let mut ks = d.up();
    for s in d.store.used() {
        d.store.wreck(s);
    }
    assert!((1..=6).any(|id| ks.fetch_key(KeyId(id)).is_err()));
    ks.scrub().unwrap();
    assert_keys(&mut ks);
    assert!(health(&ks).internal_repaired > 6);
}

#[test]
fn two_ruined_copies_of_everything_are_repaired_from_the_third() {
    let good = used_device();
    for m in 0..3 {
        let d = good.copy();
        for s in 0..SECTORS {
            for (i, c) in [&d.store, &d.a, &d.b].iter().enumerate() {
                if i != m {
                    c.wreck(s);
                }
            }
        }
        let mut ks = d.up();
        assert_keys(&mut ks);
        d.assert_mirrored();
    }
}

#[test]
fn three_damaged_copies_are_repaired_by_majority() {
    let good = used_device();
    let d = good.copy();
    for s in d.store.used() {
        d.store.flip(s * SS + 5, 0xFF);
        d.a.flip(s * SS + 99, 0x03);
        d.b.flip(s * SS + 2000, 0x81);
    }
    let mut ks = d.up();
    assert_keys(&mut ks);
    assert_same(&d.store, &good.store);
    d.assert_mirrored();
}

#[test]
fn damage_beyond_repair_is_reported_and_stays_local() {
    let d = used_device();
    // Objects lie past the journal ring; find key 3's sector by its loss.
    let mut lost = 0;
    for s in d.store.used().into_iter().filter(|&s| s >= 16) {
        let d = d.copy();
        for c in [&d.store, &d.a, &d.b] {
            for i in 0..64 {
                c.flip(s * SS + 80 + i, 0xFF);
            }
        }
        let (mut ks, _) = d.boot();
        assert_eq!(health(&ks).unrepaired, 1);
        if ks.status() != StoreStatus::Up {
            continue; // a snapshot sector: refused, not guessed at
        }
        let bad = (1..=6u32)
            .filter(|&id| !matches!(ks.fetch_key(KeyId(id)), Ok(Some(k)) if k.private_key[0] == id as u8))
            .count();
        assert!(bad <= 1);
        lost += bad;
    }
    assert_eq!(lost, 6);
}

#[test]
fn a_missing_a_new_and_a_foreign_chip() {
    let good = used_device();
    let other = used_device();
    {
        let mut ks = other.up();
        for id in 1..=9u32 {
            for _ in 0..3 {
                ks.save_key(&key(id, 0xEE)).unwrap(); // newer generations
            }
        }
    }
    // Both missing: works from internal flash, and says so.
    let mut d = good.copy();
    d.a.1 = Kind::Chip(false);
    d.b.1 = Kind::Chip(false);
    let mut ks = d.up();
    assert_keys(&mut ks);
    assert_eq!(health(&ks).chip_ok, [false, false]);
    ks.save_key(&key(7, 7)).unwrap();
    // They come back, behind: brought up to date, not believed.
    d.a.1 = Kind::Chip(true);
    d.b.1 = Kind::Chip(true);
    let mut ks = d.up();
    assert_keys(&mut ks);
    assert_eq!(tag(&mut ks, 7), Some(7));
    assert_eq!((health(&ks).chip_ok, health(&ks).repairs()), ([true; 2], 0));
    d.assert_mirrored();
    // A new blank chip and one from another device (newer generations).
    let mut d = good.copy();
    d.a = Mem::new(CHIP_BYTES as usize / SS, Kind::Chip(true));
    d.b = other.b.copy();
    let mut ks = d.up();
    assert_keys(&mut ks);
    assert_eq!(health(&ks).internal_repaired, 0);
    d.assert_mirrored();
    // A new board with two used chips formats itself.
    let mut d = Dev::new();
    d.a = other.a.copy();
    d.b = other.b.copy();
    let mut ks = d.up();
    assert_eq!(tag(&mut ks, 1), None);
    d.assert_mirrored();
}

#[test]
fn old_chips_do_not_bring_back_a_deleted_key() {
    let good = used_device();
    let mut d = good.copy();
    d.up().erase_key(KeyId(3)).unwrap();
    d.a = good.a.copy();
    d.b = good.b.copy();
    let mut ks = d.up();
    assert_eq!(tag(&mut ks, 3), None);
    assert_eq!(tag(&mut ks, 4), Some(4));
    // Not even when the internal copy is ruined as well: the anchor and the
    // journal do not match the old copy, so the store is refused.
    let mut d = good.copy();
    d.up().erase_key(KeyId(3)).unwrap();
    d.a = good.a.copy();
    d.b = good.b.copy();
    for s in 0..SECTORS {
        d.store.wreck(s);
    }
    let (ks, r) = d.boot();
    assert!(r.is_err(), "{:?}", ks.status());
}

#[test]
fn a_formatted_devices_old_binding_does_not_come_back() {
    let good = used_device();
    let mut d = good.copy();
    d.up().format_store(true).unwrap();
    d.a = good.a.copy();
    d.b = good.b.copy();
    for s in 0..8 {
        d.bind.wreck(s);
    }
    let (ks, r) = d.boot();
    assert!(r.is_err(), "{:?}", ks.status());
}

/// Whatever last changed the binding, the chips hold that version.
#[test]
fn the_binding_survives_after_every_kind_of_change() {
    use super::keystore_v2::tests::so;
    use pico2hsm_core::key::AppletId;
    for change in 0..4 {
        let d = used_device();
        let mut ks = d.up();
        match change {
            0 => ks.reset_sc_hsm(&so(3)).unwrap(),
            1 => ks.wipe_by_owner(AppletId::ScHsm).unwrap(),
            2 => ks.set_binding_so_pin(Some(&so(4))).unwrap(),
            _ => ks.format_store(true).unwrap(),
        }
        ks.save_key(&key(9, 9)).unwrap();
        drop(ks);
        for s in 0..8 {
            d.bind.wreck(s);
        }
        let mut ks = d.up();
        assert_eq!(tag(&mut ks, 9), Some(9), "change {change}");
        assert_eq!(
            tag(&mut ks, 1),
            (change == 2).then_some(1),
            "change {change}"
        );
        assert_eq!(health(&ks).binding_repaired, 1);
    }
}

#[test]
fn the_lifetime_count_adds_up() {
    use super::retry_counter::ValueId;
    let d = used_device();
    for n in 1..=5u64 {
        d.store.flip(17 * SS + 3, 1);
        let mut ks = d.up();
        assert_eq!(
            ks.retry_counters().unwrap().value(ValueId::StoreRepairs),
            Ok(Some(n))
        );
    }
}

#[test]
fn a_power_cut_anywhere_leaves_the_old_or_the_new_state() {
    let good = used_device();
    // Fill the tag log to just before a compaction, so the sweep crosses it.
    {
        let mut ks = good.up();
        for n in 0..40 {
            ks.save_key(&key(20, n)).unwrap();
        }
    }
    for change in 0..3 {
        let mut n = 0;
        loop {
            let d = good.copy();
            let mut ks = d.up();
            cut_after(n);
            let r = match change {
                0 => ks.save_key(&key(2, 0xAA)),
                1 => ks.erase_key(KeyId(2)),
                _ => ks.save_key(&key(30, 0xAA)),
            };
            cut_after(usize::MAX);
            drop(ks);
            let mut ks = d.up();
            let (id, old, new) = match change {
                0 => (2, Some(2), Some(0xAA)),
                1 => (2, Some(2), None),
                _ => (30, None, Some(0xAA)),
            };
            let got = tag(&mut ks, id);
            assert!(got == old || got == new, "change {change} cut {n}: {got:?}");
            if n > 400 {
                assert!(r.is_ok());
            }
            for id in [1u32, 3, 4, 5, 6] {
                assert_eq!(tag(&mut ks, id), Some(id as u8), "change {change} cut {n}");
            }
            assert_eq!(health(&ks).unrepaired, 0, "change {change} cut {n}");
            d.assert_mirrored();
            drop(ks);
            // And the copies are whole again: lose the internal one.
            for s in 0..SECTORS {
                d.store.wreck(s);
            }
            assert_eq!(tag(&mut d.up(), id), got);
            // Done once the change completes with budget to spare.
            if r.is_ok() && n > 60 {
                break;
            }
            n += 1;
        }
        assert!(n > 15);
    }
}

#[test]
fn a_cut_during_a_repair_is_repaired_again() {
    let good = used_device();
    let bad = good.copy();
    for s in bad.store.used() {
        bad.store.wreck(s);
    }
    bad.log.wreck(0);
    bad.bind.wreck(bad.bind.used()[0]);
    for n in (0..400).step_by(3) {
        let d = bad.copy();
        cut_after(n);
        let _ = d.boot();
        cut_after(usize::MAX);
        let mut ks = d.up();
        assert_keys(&mut ks);
        d.assert_mirrored();
    }
}

#[test]
fn a_chip_that_wears_out_is_dropped_and_the_store_goes_on() {
    let d = used_device();
    let mut ks = d.up();
    // Chip A's cells stop taking writes.
    d.a.2.set(true);
    ks.save_key(&key(8, 8)).unwrap();
    assert_eq!(tag(&mut ks, 8), Some(8));
    assert_eq!(health(&ks).chip_ok, [false, true]);
}

/// Years of use with one random fault between power-ups.
#[test]
fn random_damage_between_boots_never_loses_a_key() {
    let d = used_device();
    let mut x = 0x9E37_79B9_7F4A_7C15u64;
    let mut rnd = |n: usize| {
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        (x >> 11) as usize % n
    };
    let mut want = [None::<u8>; 12];
    for i in 1..=6 {
        want[i] = Some(i as u8);
    }
    for round in 0..1500 {
        let mut ks = d.up();
        for (id, w) in want.iter().enumerate().skip(1) {
            assert_eq!(tag(&mut ks, id as u32), *w, "round {round} key {id}");
        }
        assert_eq!(health(&ks).unrepaired, 0, "round {round}");
        for _ in 0..rnd(4) {
            let id = 1 + rnd(11);
            if rnd(4) == 0 {
                if want[id].take().is_some() {
                    ks.erase_key(KeyId(id as u32)).unwrap();
                }
            } else {
                let v = rnd(256) as u8;
                ks.save_key(&key(id as u32, v)).unwrap();
                want[id] = Some(v);
            }
        }
        drop(ks);
        let mems = [&d.store, &d.tags, &d.bind, &d.log, &d.a, &d.b];
        let m = mems[rnd(6)];
        let used = m.used();
        let s = used[rnd(used.len())];
        match rnd(3) {
            0 => m.wreck(s),
            1 => m.erase(s as u32).unwrap(),
            _ => m.flip(s * SS + rnd(SS), 1 << rnd(8)),
        }
    }
}

/// A replaced or deleted key is gone from all three copies once the change
/// has taken effect, also when the power was cut before the erase.
#[test]
fn old_ciphertext_does_not_outlive_its_key() {
    let good = used_device();
    let found = |m: &Mem, what: &[u8]| m.0.borrow().windows(what.len()).any(|w| w == what);
    for delete in [false, true] {
        let change = |ks: &mut Ks| match delete {
            true => ks.erase_key(KeyId(2)),
            false => ks.save_key(&key(2, 0xAA)),
        };
        // Which sector held the old key: the one a complete change empties.
        let d = good.copy();
        change(&mut d.up()).unwrap();
        let after = d.store.used();
        let gone: Vec<_> = good
            .store
            .used()
            .into_iter()
            .filter(|s| *s >= 16 && !after.contains(s))
            .collect();
        assert_eq!(gone.len(), 1);
        let sector = good.store.0.borrow()[gone[0] * SS..][..SS].to_vec();
        let len = sector.iter().rposition(|&b| b != 0xFF).unwrap() + 1;
        let old: Vec<_> = sector[..len].chunks_exact(16).collect();
        assert!(old.len() > 4);
        let mut seen_new = 0;
        for n in 0..60 {
            let d = good.copy();
            let mut ks = d.up();
            cut_after(n);
            let _ = change(&mut ks);
            cut_after(usize::MAX);
            drop(ks);
            if tag(&mut d.up(), 2) == Some(2) {
                continue; // the change did not happen
            }
            seen_new += 1;
            for m in [&d.store, &d.a, &d.b] {
                // The record's end: ciphertext and tag.
                for piece in &old[old.len() - 3..] {
                    assert!(!found(m, piece), "delete {delete} cut {n}");
                }
            }
        }
        assert!(seen_new > 5);
    }
}

/// An M95P32 of one sector, whose own error correction has something to say.
#[derive(Default)]
struct Ailing {
    frame: Vec<u8>,
    enabled: bool,
    safety: u8,
    /// The status register's protection bits.
    held: u8,
    bytes: Vec<u8>,
    stuck: bool,
}

impl SpiPort for Ailing {
    fn select(&mut self, on: bool) {
        if !on && !self.frame.is_empty() {
            let (op, n) = (self.frame[0], self.frame.len());
            let armed = self.enabled && self.held == 0 && !self.stuck;
            match op {
                0x06 => self.enabled = true,
                0x20 if armed => self.bytes.fill(0xFF),
                0x02 if armed => {
                    let at = usize::from(self.frame[2]) << 8 | usize::from(self.frame[3]);
                    self.bytes[at..at + n - 4].copy_from_slice(&self.frame[4..]);
                }
                _ => {}
            }
            self.enabled &= op == 0x06;
        }
        self.frame.clear();
    }
    fn transfer(&mut self, buf: &mut [u8]) -> Result<(), StorageError> {
        for b in buf {
            self.frame.push(*b);
            let n = self.frame.len() - 1;
            *b = match (self.frame[0], n) {
                (0x05, 1..) => self.held,
                (0x9F, 1..=3) => [0x20, 0, 0x16][n - 1],
                (0x15, 1) => 0x20,
                (0x15, 2) => self.safety,
                (0x03, 4..) => {
                    let at = usize::from(self.frame[2]) << 8 | usize::from(self.frame[3]);
                    self.bytes[at + n - 4]
                }
                _ => 0,
            };
        }
        Ok(())
    }
    fn delay_us(&mut self, _: u32) {}
}

#[test]
fn a_backup_chip_counts_its_cycles_and_corrected_bits() {
    let mut c = M95p32::new(Ailing {
        bytes: std::vec![0; 4096],
        ..Default::default()
    });
    let sums = |c: &mut M95p32<Ailing>| {
        let mut s = Default::default();
        c.wear(&mut |w| s = w.take_sums(|_| {}));
        s
    };
    assert!(c.probe());
    c.erase_sector(0).unwrap();
    c.write(0, &[7; 4096]).unwrap();
    // A page that isn't the sector's first stands for no cycle of its own.
    c.write(512, &[7; 256]).unwrap();
    let mut b = [0; 16];
    for flags in [0x08, 0x04, 0x02 | 0x01, 0x80, 0] {
        c.0 .0.safety = flags;
        c.read(40, &mut b).unwrap();
    }
    let s = sums(&mut c);
    assert_eq!((s.erases, s.pages, s.events), (1, 9, [0, 0, 0, 1, 1, 1]));
    let mut cycles = (0, 0, false);
    c.wear(&mut |w| cycles = w.take(0));
    assert_eq!(cycles, (2, 0, false));
    // Write-protected: no fault of the sector's.
    c.0 .0.held = 0x9C;
    assert!(c.erase_sector(0).is_err());
    assert_eq!(sums(&mut c).events, [0; 6]);
    c.0 .0.held = 0;
    c.0 .0.stuck = true;
    assert!(c.erase_sector(0).is_err() && c.write(0, &[1; 4]).is_err());
    assert_eq!(sums(&mut c).events, [1, 1, 0, 0, 0, 0]);
    c.wear(&mut |w| cycles = w.take(0));
    assert!(cycles.2);
}
