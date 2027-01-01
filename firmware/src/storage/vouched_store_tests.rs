//! The whole device on three made-up memories and the model of the SE052F:
//! commands in, answers out, and what somebody with the box in hand can do.

extern crate std;
use super::super::vouched::tests::{cut_after, op, writes, Mem};
use super::super::vouched::{Vault, MEMORY_BYTES};
use super::*;
use crate::apdu::dispatcher::Dispatcher;
use crate::secure_chip::se05x::{board_secrets, model, Se05x};
use crate::secure_chip::{vault, vault_tests, ChipError, Gate, Kind, SecureChip, State};
use crate::storage::keystore_v2::tests::key;
use crate::storage::mirror::MirrorChip;
use std::boxed::Box;
use std::sync::{Arc, Mutex};
use std::vec::Vec;

const SO: &[u8] = b"57621880";
const USER: &[u8] = b"648219";
const OTHER: &[u8] = b"135792";
const CHIP_KEY: [u8; 32] = [0x5C; 32];

type Mems = [Mem; 3];
type Shared<T> = Arc<Mutex<T>>;

struct MemOf(Shared<Mems>, usize);

impl MirrorChip for MemOf {
    fn probe(&mut self) -> bool {
        self.0.lock().unwrap()[self.1].probe()
    }
    fn read(&mut self, at: u32, buf: &mut [u8]) -> Result<(), StorageError> {
        self.0.lock().unwrap()[self.1].read(at, buf)
    }
    fn write(&mut self, at: u32, data: &[u8]) -> Result<(), StorageError> {
        self.0.lock().unwrap()[self.1].write(at, data)
    }
    fn erase_sector(&mut self, s: u32) -> Result<(), StorageError> {
        self.0.lock().unwrap()[self.1].erase_sector(s)
    }
    fn protect(&mut self, on: bool) -> Result<(), StorageError> {
        self.0.lock().unwrap()[self.1].protect(on)
    }
}

/// The driver on the model, held by the test and by the device.
struct Held {
    chip: Se05x<model::Model>,
    /// Where within a commit the power goes, if it goes there.
    at: u32,
}

#[derive(Clone)]
struct Chip(Shared<Held>);

impl Chip {
    fn new() -> Self {
        let (keys, _) = board_secrets(&CHIP_KEY);
        Chip(Arc::new(Mutex::new(Held {
            chip: Se05x::new(model::Model::new(), keys, true),
            at: 0,
        })))
    }
    fn with<R>(&self, f: impl FnOnce(&mut Se05x<model::Model>) -> R) -> R {
        f(&mut self.0.lock().unwrap().chip)
    }
    fn power_cycle(&self) {
        let (keys, _) = board_secrets(&CHIP_KEY);
        let mut h = self.0.lock().unwrap();
        let mut m = core::mem::replace(h.chip.bus_mut(), model::Model::new());
        m.fault = None;
        m.power_cycle();
        h.chip = Se05x::new(m, keys, true);
    }
    fn number(&self) -> u32 {
        self.with(|c| c.state().unwrap().number)
    }
}

impl SecureChip for Chip {
    fn kind(&self) -> Kind {
        self.with(|c| c.kind())
    }
    fn make_ours(&mut self) -> Result<(), ChipError> {
        self.with(|c| c.make_ours())
    }
    fn random(&mut self, out: &mut [u8]) -> Result<(), ChipError> {
        self.with(|c| c.random(out))
    }
    fn seal(&mut self, g: Gate, p: &[u8; 16], n: u8, s: &[u8; 32]) -> Result<(), ChipError> {
        self.with(|c| c.seal(g, p, n, s))
    }
    fn open(&mut self, g: Gate, p: &[u8; 16]) -> Result<Secret, ChipError> {
        self.with(|c| c.open(g, p))
    }
    fn erase(&mut self, g: Gate) -> Result<(), ChipError> {
        self.with(|c| c.erase(g))
    }
    fn counter(&mut self) -> Result<u32, ChipError> {
        self.with(|c| c.counter())
    }
    fn raise_counter(&mut self, to: u32) -> Result<(), ChipError> {
        self.with(|c| c.raise_counter(to))
    }
    fn state(&mut self) -> Result<State, ChipError> {
        self.with(|c| c.state())
    }
    fn commit_state(&mut self, next: &State) -> Result<(), ChipError> {
        let whole = op().ok_or(ChipError::Link)?;
        let mut h = self.0.lock().unwrap();
        if !whole {
            let at = h.at / 2;
            h.chip.bus_mut().fault = Some(if h.at % 2 == 0 {
                model::Fault::CutBefore(at)
            } else {
                model::Fault::CutAfter(at)
            });
        }
        h.chip.commit_state(next)
    }
    fn forget_old_key(&mut self) -> Result<(), ChipError> {
        self.with(|c| c.forget_old_key())
    }
    fn forget_store_keys(&mut self) -> Result<(), ChipError> {
        self.with(|c| c.forget_store_keys())
    }
    fn check_version(&mut self, mine: u32) -> Result<(), ChipError> {
        self.with(|c| c.check_version(mine))
    }
}

struct Device {
    mem: Shared<Mems>,
    chip: Chip,
    locked: bool,
    d: Box<Dispatcher>,
    store: VouchedStore,
}

impl Device {
    fn with(mem: Mems, chip: Chip) -> Self {
        let mem = Arc::new(Mutex::new(mem));
        let store = Self::power_up(&mem, &chip, false);
        let mut d = Device {
            mem,
            chip,
            locked: false,
            d: vault_tests::Device::blank(),
            store,
        };
        d.load();
        d
    }
    fn new() -> Self {
        Self::with([Mem::new(), Mem::new(), Mem::new()], Chip::new())
    }
    fn power_up(mem: &Shared<Mems>, chip: &Chip, locked: bool) -> VouchedStore {
        chip.power_cycle();
        let (_, pin_secret) = board_secrets(&CHIP_KEY);
        vault::install(Box::leak(Box::new(chip.clone())), pin_secret);
        let [a, b, c] = [0, 1, 2].map(|i| Box::leak(Box::new(MemOf(mem.clone(), i))));
        let new_key = Zeroizing::new(super::super::keystore_v2::random().unwrap());
        let medium = Medium::open(
            [a, b, c],
            Box::leak(Box::new(Vault)),
            root_key(&CHIP_KEY),
            new_key,
            locked,
        );
        VouchedStore::open(
            Box::leak(Box::new(RefCell::new(medium))),
            Some(Zeroizing::new(CHIP_KEY)),
        )
    }
    /// What `run::boot` and a reload do.
    fn load(&mut self) {
        self.d = vault_tests::Device::blank();
        let _ = Dispatcher::migrate_retry_counters(&mut self.store);
        self.d.load_keys_from_store(&mut self.store);
        self.d.note_store(self.store.store_report());
        self.select(crate::protocol::sc_hsm::SC_HSM_AID);
    }
    fn replug(&mut self) {
        self.store = Self::power_up(&self.mem, &self.chip, self.locked);
        self.load();
    }
    fn select(&mut self, aid: &[u8]) {
        let mut a = std::vec![0, 0xA4, 4, 0, aid.len() as u8];
        a.extend_from_slice(aid);
        assert_eq!(self.raw(&a).0, 0x9000);
    }
    fn raw(&mut self, apdu: &[u8]) -> (u16, Vec<u8>) {
        let mut r = self.d.dispatch_with_store(apdu, &mut self.store).to_vec();
        let sw = r.split_off(r.len() - 2);
        (u16::from_be_bytes([sw[0], sw[1]]), r)
    }
    fn send(&mut self, ins: u8, p1: u8, p2: u8, data: &[u8]) -> (u16, Vec<u8>) {
        let mut a = std::vec![0, ins, p1, p2];
        if !data.is_empty() {
            a.push(data.len() as u8);
            a.extend_from_slice(data);
        }
        self.raw(&a)
    }
    fn init(&mut self) -> u16 {
        let d = [&[0x82, 8], SO, &[0x81, 6], USER].concat();
        self.send(0x50, 0, 0, &d).0
    }
    fn user(&mut self, pin: &[u8]) -> u16 {
        self.send(0x20, 0, 0x81, pin).0
    }
    fn so(&mut self, pin: &[u8]) -> u16 {
        self.send(0x20, 0, 0x88, pin).0
    }
    fn change(&mut self, old: &[u8], new: &[u8]) -> u16 {
        self.send(0x24, 0, 0x81, &[old, new].concat()).0
    }
    fn generate(&mut self, key: u8) -> u16 {
        self.send(0x46, key, 0, &[0x5F, 0x29, 1, 0xD5]).0
    }
    fn sign(&mut self, key: u8) -> u16 {
        self.send(0x68, key, 0xD5, b"abc").0
    }
    /// (state, reason, lost)
    fn status(&mut self) -> (u8, u8, u64) {
        let (sw, r) = self.send(0x54, 0x52, 0, &[]);
        assert_eq!(sw, 0x9000);
        (r[0], r[1], u64::from_be_bytes(r[2..10].try_into().unwrap()))
    }
    fn put(&mut self, id: u32, tag: u8) -> Result<(), HsmError> {
        self.store.save_key(&key(id, tag))
    }
    fn tag(&mut self, id: u32) -> Option<u8> {
        let k = self.store.fetch_key(KeyId(id)).unwrap();
        k.map(|k| k.private_key[0])
    }
    fn mems(&self) -> Mems {
        self.mem.lock().unwrap().clone()
    }
    fn set_mems(&self, m: Mems) {
        *self.mem.lock().unwrap() = m;
    }
}

fn used() -> Device {
    let mut d = Device::new();
    assert_eq!(d.store.status(), StoreStatus::Up);
    assert_eq!((d.init(), d.user(USER)), (0x9000, 0x9000));
    assert_eq!((d.generate(1), d.sign(1)), (0x9000, 0x9000));
    d
}

const _: () = assert!(MEMORY_BYTES == 4 << 20);

#[test]
fn a_life_on_three_memories() {
    let mut d = used();
    d.replug();
    assert_eq!(d.sign(1), 0x6982);
    assert_eq!((d.user(USER), d.sign(1)), (0x9000, 0x9000));
    assert_eq!(d.change(USER, OTHER), 0x9000);
    for (pin, sw) in [(USER, 0x63C2), (USER, 0x63C1), (OTHER, 0x9000)] {
        d.replug();
        assert_eq!(d.user(pin), sw);
    }
    // Any one memory is enough to go on with.
    for c in 0..3 {
        let mut m = d.mems();
        for (i, m) in m.iter_mut().enumerate() {
            m.dead = i != c;
        }
        d.set_mems(m);
        d.replug();
        assert_eq!((d.user(OTHER), d.sign(1)), (0x9000, 0x9000), "memory {c}");
        // Not for a new key, though.
        assert_ne!(d.generate(2), 0x9000);
        assert_ne!(d.sign(2), 0x9000);
        // The others come back, and take what they missed.
        let mut m = d.mems();
        for m in &mut m {
            m.dead = false;
        }
        d.set_mems(m);
        d.replug();
        assert!(d.store.health().unwrap().whole());
    }
    assert_eq!((d.user(OTHER), d.generate(2)), (0x9000, 0x9000));
    assert_eq!(d.sign(2), 0x9000);
}

/// What the secure chip doesn't count itself: PIV's PIN.  An old copy of
/// all three memories brings no attempt back.
#[cfg(feature = "applet-piv")]
#[test]
fn old_copies_bring_no_piv_attempts_back() {
    const PIV: &[u8] = &[0xA0, 0, 0, 3, 8, 0, 0, 0x10, 0, 1, 0];
    let mut d = used();
    let wrong = b"111111\xFF\xFF";
    d.replug();
    let before = d.mems();
    d.select(PIV);
    let (first, _) = d.send(0x20, 0, 0x80, wrong);
    assert_eq!(first & 0xFFF0, 0x63C0);
    d.set_mems(before);
    d.replug();
    assert!(matches!(d.status(), (2, 4, 1..)));
    let mut a = std::vec![0, 0xA4, 4, 0, PIV.len() as u8];
    a.extend_from_slice(PIV);
    d.raw(&a);
    let (sw, _) = d.send(0x20, 0, 0x80, wrong);
    assert_ne!(sw & 0xFFF0, 0x63C0, "nothing was compared: {sw:04x}");
}

/// Pulling the plug the moment a wrong PIN is refused, or before, never
/// gives more tries.
#[test]
fn a_pin_attempt_is_spent_before_it_is_compared() {
    let d = used();
    let (mems, mut total) = (d.mems(), 0);
    for cut in 0..40 {
        d.set_mems(mems.clone());
        let mut d = Device::with(d.mems(), d.chip.clone());
        if matches!(d.status(), (2, ..)) {
            // The attempt counted although the memories went back.
            total += 1;
            break;
        }
        cut_after(Some(cut));
        let sw = d.user(OTHER);
        cut_after(None);
        // An answer about the PIN only after the record of it.
        if sw & 0xFFF0 == 0x63C0 {
            total += 1;
            break;
        }
    }
    assert_eq!(total, 1);
}

#[test]
fn a_cut_anywhere_in_any_command_keeps_the_device_going() {
    let d = used();
    // The chip's model can't be copied: each round goes on from the last.
    let (mems, chip) = (d.mems(), d.chip.clone());
    let mut d = Device::with(mems, chip);
    let mut n = 1u8;
    for round in 0..6 {
        let mut cut = 0;
        loop {
            d.chip.0.lock().unwrap().at = (cut + round) % 8;
            let id = 0x0001_0040;
            let old = d.tag(id);
            n = n.wrapping_add(1).max(1);
            cut_after(Some(cut));
            let r = if round % 2 == 0 {
                d.put(id, n)
            } else {
                d.store.erase_key(KeyId(id))
            };
            let over = writes() <= cut;
            cut_after(None);
            d.replug();
            assert_eq!(d.store.status(), StoreStatus::Up, "round {round}, {cut}");
            let new = (round % 2 == 0).then_some(n);
            let is = d.tag(id);
            assert!(is == new || r.is_err() && is == old, "{round} {cut}");
            if round % 2 == 1 {
                d.put(id, n).unwrap();
            }
            if over {
                assert!(r.is_ok());
                break;
            }
            cut += 1;
        }
        assert!(cut > 8, "{cut}");
    }
    assert_eq!((d.user(USER), d.sign(1)), (0x9000, 0x9000));
}

#[test]
fn a_first_start_cut_short_is_done_again() {
    for at in [0, 5] {
        let mut cut = 0;
        loop {
            let chip = Chip::new();
            chip.0.lock().unwrap().at = at;
            let mems = [Mem::new(), Mem::new(), Mem::new()];
            cut_after(Some(cut));
            let d = Device::with(mems, chip.clone());
            let over = writes() <= cut;
            cut_after(None);
            let mut d = Device::with(d.mems(), chip);
            assert_eq!(d.store.status(), StoreStatus::Up, "cut {cut}");
            if over {
                break;
            }
            // Setting it up takes seconds of ML-DSA: not every time.
            if cut % 16 == 0 {
                assert_eq!((d.init(), d.user(USER)), (0x9000, 0x9000));
            }
            cut += 1;
        }
        assert!(cut > 20);
    }
}

#[test]
fn old_copies_take_the_so_pin_to_go_on_with() {
    let mut d = used();
    let old = d.mems();
    assert_eq!(d.change(USER, OTHER), 0x9000);
    assert_eq!((d.user(OTHER), d.generate(2)), (0x9000, 0x9000));
    d.set_mems(old.clone());
    d.replug();
    let (state, reason, lost) = d.status();
    assert_eq!((state, reason), (2, 4));
    assert!(lost > 2);
    assert!(d.store.format_store(false).is_err(), "it has an SO-PIN");
    // Nothing works but the SO-PIN, and its attempts count in the chip.
    assert_ne!(d.user(USER), 0x9000);
    assert_ne!(d.sign(1), 0x9000);
    let open = |d: &mut Device| d.send(0x54, 0x4F, 0, b"OPEN-DEGRADED").0;
    let accept = |d: &mut Device, n: u64| {
        let data = [&b"ACCEPT-STORE-V2"[..], &n.to_be_bytes()].concat();
        d.send(0x54, 0x53, 0, &data).0
    };
    assert_eq!(open(&mut d), 0x6982);
    assert_eq!(d.so(OTHER), 0x63C4);
    d.replug();
    assert_eq!(d.so(OTHER), 0x63C3);
    assert_eq!((d.so(SO), accept(&mut d, lost)), (0x9000, 0x6985));
    assert_eq!(open(&mut d), 0x9000);
    assert_eq!(d.status(), (1, 4, lost));
    assert_eq!(accept(&mut d, lost + 1), 0x6A80);
    // Somebody has to be at the device.
    crate::presence::mock::unattended(|| assert_ne!(accept(&mut d, lost), 0x9000));
    assert_eq!(accept(&mut d, lost), 0x9000);
    d.load();
    assert_eq!(d.status().0, 0);
    assert_eq!(d.sign(2), 0x6982);
    // The PIN changed in the secure chip, which took no step back.
    d.replug();
    assert_eq!(d.status().0, 0);
    assert_ne!(d.user(USER), 0x9000);
    assert_eq!(d.so(SO), 0x9000);
    assert_eq!(d.send(0x2C, 2, 0x81, USER).0, 0x9000);
    assert_eq!((d.user(USER), d.sign(1)), (0x9000, 0x9000));
    assert!(d.store.health().unwrap().whole());
}

/// Swapped memories: only FORMAT STORE is left, and the old content never
/// opens again, not even when it comes back.
#[test]
fn blank_memories_take_a_format() {
    let mut d = used();
    let old = d.mems();
    d.set_mems([Mem::new(), Mem::new(), Mem::new()]);
    d.replug();
    assert_eq!(d.status().0, 3);
    assert_ne!(d.init(), 0x9000);
    crate::presence::mock::unattended(|| assert!(d.store.format_store(false).is_err()));
    d.store.format_store(false).unwrap();
    d.load();
    assert_eq!(d.status().0, 0);
    assert_eq!((d.init(), d.user(USER)), (0x9000, 0x9000));
    assert_ne!(d.sign(1), 0x9000);
    assert_eq!(d.generate(1), 0x9000);
    d.set_mems(old);
    d.replug();
    // Its key is gone from the secure chip: no SO-PIN could be checked.
    assert!(matches!(d.store.standing(), Standing::Behind(_)));
    assert_eq!(d.status().0, 3);
    assert_ne!(d.so(SO), 0x9000);
}

#[test]
fn a_silent_secure_chip_opens_nothing_and_changes_nothing() {
    let mut d = used();
    d.replug();
    let before = d.chip.number();
    d.chip.with(|c| c.bus_mut().absent = true);
    d.replug();
    assert_eq!(d.status().0, 4);
    assert_ne!(d.user(USER), 0x9000);
    assert!(d.put(0x0001_0040, 1).is_err());
    assert!(d.store.format_store(true).is_err());
    d.chip.with(|c| c.bus_mut().absent = false);
    d.replug();
    // Storage V2 writes one journal record per start.
    assert_eq!(d.chip.number(), before + 1);
    assert_eq!((d.user(USER), d.sign(1)), (0x9000, 0x9000));
}

#[test]
fn the_lock_switch_holds_changes_back_and_lets_them_through_later() {
    let mut d = used();
    d.locked = true;
    d.replug();
    let before = d.mems();
    assert_eq!((d.user(USER), d.generate(2)), (0x9000, 0x9000));
    let after = d.mems();
    assert!(after[1].bytes == before[1].bytes && after[2].bytes == before[2].bytes);
    d.locked = false;
    d.store.lock_copies(false);
    let mut m = d.mems();
    m[0].dead = true;
    m[1].dead = true;
    d.set_mems(m);
    d.replug();
    assert_eq!((d.user(USER), d.sign(2)), (0x9000, 0x9000));
}

#[test]
fn after_a_wipe_the_copies_open_nothing() {
    let mut d = used();
    let copies = d.mems();
    vault::wipe().unwrap();
    d.replug();
    assert_eq!(d.store.status(), StoreStatus::Up);
    assert_ne!(d.user(USER), 0x9000);
    d.set_mems(copies);
    d.replug();
    assert!(matches!(
        d.store.standing(),
        Standing::Behind(_) | Standing::Foreign
    ));
    assert_eq!((d.so(SO), d.sign(1)), (d.so(SO), d.sign(1)));
    assert_ne!(d.so(SO), 0x9000);
    d.store.format_store(false).unwrap();
    d.load();
    assert_eq!((d.init(), d.user(USER)), (0x9000, 0x9000));
}

/// How many writes the secure chip takes for everyday things.
#[test]
fn what_a_login_and_a_signature_cost() {
    let mut d = used();
    let at = d.chip.number();
    assert_eq!(d.user(USER), 0x9000);
    let login = d.chip.number() - at;
    assert_eq!(d.sign(1), 0x9000);
    let signature = d.chip.number() - at - login;
    assert!(login <= 3 && signature == 0, "{login} {signature}");
}

/// A wipe with the backup lock on leaves both backup chips as they were.
/// Nothing that is left opens them: not this board, and not somebody who
/// knows the main chip's key, has both chips, and can make the secure chip
/// vouch for them again.
#[test]
fn what_a_locked_wipe_leaves_opens_for_nobody() {
    assert!(!vault::store_key_gone(), "there is no chip");
    let mut d = used();
    assert!(!vault::store_key_gone());
    d.put(0x00_0010, 0xA7).unwrap();
    let before = d.chip.with(|c| c.state().unwrap());
    let (root, number) = (before.root, before.number);
    let old = d.mems();
    for m in &old {
        for secret in [&before.key[..], &CHIP_KEY, &[0xA7; 16]] {
            assert!(!m.bytes.windows(secret.len()).any(|w| w == secret));
        }
    }

    // The wipe: the secure chip, then the flash; A and B are locked.
    vault::wipe().unwrap();
    assert!(vault::store_key_gone());
    let left = || [Mem::new(), old[1].clone(), old[2].clone()];
    d.set_mems(left());
    d.locked = true;
    d.replug();
    assert_ne!((d.user(USER), d.so(SO)), (0x9000, 0x9000));
    assert_ne!(d.sign(1), 0x9000);
    assert_eq!(d.tag(0x00_0010), None);

    // Somebody puts the old state's number and root back, with a store key
    // of their own.  With the right one it opens, so the test can tell.
    for (key, opens) in [
        (before.key.clone(), true),
        (Zeroizing::new([0; 32]), false),
        (Zeroizing::new([0x11; 32]), false),
    ] {
        let mut chip = Chip::new();
        chip.make_ours().unwrap();
        chip.with(|c| c.commit_state(&State { number, root, key }))
            .unwrap();
        let mut d = Device::with(left(), chip);
        assert_eq!(d.store.standing(), Standing::Ready);
        assert_eq!(d.store.status() == StoreStatus::Up, opens);
        let found = d.store.fetch_key(KeyId(0x00_0010));
        assert_eq!(found.is_ok_and(|k| k.is_some()), opens);
    }

    // Another chip, which never had a store key, proves nothing.
    let other = Device::new();
    other.chip.with(|c| c.forget_store_keys()).unwrap();
    vault::install(Box::leak(Box::new(Chip::new())), Zeroizing::new([1; 32]));
    assert!(vault::wipe().is_ok() && !vault::store_key_gone());
}
