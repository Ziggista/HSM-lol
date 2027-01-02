//! The device with a secure chip, APDUs in, as a user meets it.

extern crate std;

use super::*;
use crate::apdu::dispatcher::Dispatcher;
use crate::protocol::sc_hsm::policy_tests::BlobStore;
use crate::protocol::sc_hsm::ScHsm;
use crate::storage::KeyStore;
use pico2hsm_core::key::KeyId;
use std::boxed::Box;
use std::sync::{Arc, Mutex};
use std::vec::Vec;

const SO: &[u8] = b"57621880";
const USER: &[u8] = b"648219";
const NEW: &[u8] = b"135792";
const NEW_SO: &[u8] = b"11223344";

/// A chip the test keeps a hand on.  `.1`: calls it still answers.
#[derive(Clone, Default)]
pub(crate) struct Shared(Arc<Mutex<(mock::Mock, usize, u32, usize)>>);

impl Shared {
    fn ask<R>(
        &self,
        f: impl FnOnce(&mut mock::Mock) -> Result<R, ChipError>,
    ) -> Result<R, ChipError> {
        let c = &mut *self.0.lock().unwrap();
        c.1 = c.1.checked_sub(1).ok_or(ChipError::Link)?;
        f(&mut c.0)
    }
    pub(crate) fn silent(&self, yes: bool) {
        self.answers(if yes { 0 } else { usize::MAX });
    }
    fn answers(&self, calls: usize) {
        self.0.lock().unwrap().1 = calls;
    }
    /// How often it was asked for this board's link keys.
    fn taken_over(&self) -> u32 {
        self.0.lock().unwrap().2
    }
    /// PINs stored in it so far.
    pub(crate) fn seals(&self) -> usize {
        self.0.lock().unwrap().3
    }
    pub(crate) fn fitted() -> Self {
        let c = Self::default();
        c.silent(false);
        vault::install(Box::leak(Box::new(c.clone())), Zeroizing::new([3; 32]));
        c
    }
}

impl SecureChip for Shared {
    fn kind(&self) -> Kind {
        Kind::Mock
    }
    fn make_ours(&mut self) -> Result<(), ChipError> {
        self.0.lock().unwrap().2 += 1;
        Ok(())
    }
    fn random(&mut self, out: &mut [u8]) -> Result<(), ChipError> {
        self.ask(|c| c.random(out))
    }
    fn seal(
        &mut self,
        g: Gate,
        p: &[u8; PIN_KEY_LEN],
        n: u8,
        s: &[u8; 32],
    ) -> Result<(), ChipError> {
        self.0.lock().unwrap().3 += 1;
        self.ask(|c| c.seal(g, p, n, s))
    }
    fn open(&mut self, g: Gate, p: &[u8; PIN_KEY_LEN]) -> Result<Secret, ChipError> {
        self.ask(|c| c.open(g, p))
    }
    fn erase(&mut self, g: Gate) -> Result<(), ChipError> {
        self.ask(|c| c.erase(g))
    }
    fn counter(&mut self) -> Result<u32, ChipError> {
        self.ask(|c| c.counter())
    }
    fn raise_counter(&mut self, to: u32) -> Result<(), ChipError> {
        self.ask(|c| c.raise_counter(to))
    }
}

pub(crate) struct Device {
    d: Box<Dispatcher>,
    pub store: BlobStore,
}

impl Device {
    pub(crate) fn new() -> Self {
        let mut me = Device {
            d: Self::blank(),
            store: BlobStore::new(),
        };
        me.replug();
        me
    }
    pub(crate) fn blank() -> Box<Dispatcher> {
        let mut b = Box::new(core::mem::MaybeUninit::<Dispatcher>::uninit());
        Dispatcher::init_in_place(&mut b);
        // SAFETY: just initialised.
        unsafe { Box::from_raw(Box::into_raw(b).cast()) }
    }
    /// Power off and on.
    pub(crate) fn replug(&mut self) {
        self.d = Self::blank();
        self.d.load_keys_from_store(&mut self.store);
        self.select();
    }
    fn select(&mut self) {
        let aid = crate::protocol::sc_hsm::SC_HSM_AID;
        let mut a = std::vec![0, 0xA4, 4, 0, aid.len() as u8];
        a.extend_from_slice(aid);
        assert_eq!(self.raw(&a).0, 0x9000);
    }
    fn raw(&mut self, apdu: &[u8]) -> (u16, Vec<u8>) {
        let mut r = self.d.dispatch_with_store(apdu, &mut self.store).to_vec();
        let sw = r.split_off(r.len() - 2);
        (u16::from_be_bytes([sw[0], sw[1]]), r)
    }
    pub(crate) fn send(&mut self, ins: u8, p1: u8, p2: u8, data: &[u8]) -> (u16, Vec<u8>) {
        let mut a = std::vec![0, ins, p1, p2];
        if !data.is_empty() {
            a.push(data.len() as u8);
            a.extend_from_slice(data);
        }
        self.raw(&a)
    }
    fn init(&mut self, so: &[u8], user: &[u8]) -> u16 {
        let mut d = std::vec![0x82, so.len() as u8];
        d.extend_from_slice(so);
        d.extend_from_slice(&[0x81, user.len() as u8]);
        d.extend_from_slice(user);
        self.send(0x50, 0, 0, &d).0
    }
    fn user(&mut self, pin: &[u8]) -> u16 {
        self.send(0x20, 0, 0x81, pin).0
    }
    fn so(&mut self, pin: &[u8]) -> u16 {
        self.send(0x20, 0, 0x88, pin).0
    }
    fn change(&mut self, p2: u8, old: &[u8], new: &[u8]) -> u16 {
        self.send(0x24, 0, p2, &[old, new].concat()).0
    }
    /// ML-DSA key 1; its seed is the 32 bytes that must stay locked away.
    fn generate(&mut self) -> u16 {
        self.send(0x46, 1, 0, &[0x5F, 0x29, 1, 0xD5]).0
    }
    fn sign(&mut self) -> u16 {
        self.send(0x68, 1, 0xD5, b"abc").0
    }
    fn mode(&mut self) -> u8 {
        let (sw, r) = self.send(0x54, 0x6A, 0, &[]);
        assert_eq!((sw, r.len()), (0x9000, 9));
        r[0]
    }
    fn stored(&mut self, key_ref: u8) -> usize {
        let o = self.store.fetch_key(KeyId::sc_hsm(0, key_ref)).unwrap();
        o.unwrap().private_key.len()
    }
}

/// The whole life of a device, on any chip that is already installed.
pub(crate) fn life() {
    let mut d = Device::new();
    assert_eq!(d.mode(), Mode::Unused as u8);
    assert_eq!(d.init(SO, USER), 0x9000);
    assert_eq!(d.mode(), Mode::Protected as u8);

    // No key without a PIN; with one it is stored under the chip's secret.
    assert_eq!(d.generate(), 0x6982);
    assert_eq!(d.user(USER), 0x9000);
    assert_eq!((d.generate(), d.sign()), (0x9000, 0x9000));
    assert_eq!(d.stored(1), 32 + 29);
    if crate::crypto::DEPRECATED {
        assert_eq!(d.stored(0xFE), 32 + 29, "the device key");
    }
    d.replug();
    assert_eq!(d.sign(), 0x6982);
    assert_eq!(d.user(USER), 0x9000);
    assert_eq!(d.sign(), 0x9000);

    // A changed PIN holds, the old one doesn't, the key stays.
    assert_eq!(d.change(0x81, USER, NEW), 0x9000);
    assert_eq!(d.sign(), 0x6982);
    assert_eq!(d.user(USER), 0x63C2);
    d.replug();
    assert_eq!(d.user(NEW), 0x9000);
    assert_eq!(d.sign(), 0x9000);

    // Three wrong ones block it, for the right one too, for good.
    for sw in [0x63C2, 0x63C1, 0x6983, 0x6983] {
        assert_eq!(d.user(USER), sw);
    }
    d.replug();
    assert_eq!(d.user(NEW), 0x6983);

    // The SO-PIN sets a new one; it can't just reset the chip's count.
    assert_eq!(d.so(NEW), 0x63C4);
    assert_eq!(d.send(0x2C, 2, 0x81, USER).0, 0x6982);
    assert_eq!(d.so(SO), 0x9000);
    assert_eq!(d.send(0x2C, 0, 0x81, &[]).0, 0x6985);
    assert_eq!(d.send(0x2C, 2, 0x81, USER).0, 0x9000);
    d.replug();
    assert_eq!((d.user(USER), d.sign()), (0x9000, 0x9000));

    // The SO-PIN changes too.  INITIALIZE wants the current one and starts
    // over with new PINs and no keys.
    assert_eq!(d.change(0x88, SO, b"11223344"), 0x9000);
    assert_eq!(d.init(SO, NEW), 0x6982);
    assert_eq!(d.init(b"11223344", NEW), 0x9000);
    d.replug();
    assert_eq!(d.user(NEW), 0x9000);
    assert_ne!(d.sign(), 0x9000);
    assert_eq!((d.generate(), d.sign()), (0x9000, 0x9000));
}

#[test]
fn a_device_with_a_chip() {
    Shared::fitted();
    life();
}

/// SP 800-132: the salt is random, so two boxes with the same PINs give their
/// chips other keys; and it is the one on flash, so a cut can't lose it.
#[test]
fn each_box_salts_its_pins() {
    let salts = |d: &Device| {
        let s = &d.d.sc_hsm.state;
        (s.so_pin_salt, s.user_pin_salt)
    };
    Shared::fitted();
    let mut a = Device::new();
    assert_eq!(a.init(SO, USER), 0x9000);
    assert!(a.d.chip_bound());
    let (so, user) = salts(&a);
    assert!(so != user && so != [0; 16] && user != [0; 16]);
    // The chip takes a PIN first and flash follows: a new user PIN from the
    // officer has to work without what flash missed.
    let before = a.store.clone();
    assert_eq!(a.so(SO), 0x9000);
    assert_eq!(a.user(USER), 0x9000);
    assert_eq!(a.send(0x2C, 2, 0x81, NEW).0, 0x9000);
    a.store = before;
    a.replug();
    assert_eq!(a.user(NEW), 0x9000);
    // And so has the SO-PIN after an INITIALIZE that flash missed.
    let before = a.store.clone();
    assert_eq!(a.init(SO, USER), 0x9000);
    a.store = before;
    a.replug();
    assert_eq!(salts(&a).0, so);
    assert_eq!(a.init(SO, USER), 0x9000);
    a.replug();
    assert_eq!(a.user(USER), 0x9000);

    Shared::fitted();
    let mut b = Device::new();
    assert_eq!(b.init(SO, USER), 0x9000);
    assert!(salts(&b).0 != so && salts(&b).1 != user);
}

/// `require-secure-chip`: a board for somebody else is never set up without.
#[cfg(feature = "require-secure-chip")]
#[test]
fn a_board_that_needs_a_chip_refuses_to_go_without() {
    vault::remove();
    let mut d = Device::new();
    assert_eq!(d.init(SO, USER), vault::SW_CHIP);
    assert_eq!(d.mode(), Mode::Reduced as u8);
    Shared::fitted();
    d.replug();
    assert_eq!(d.init(SO, USER), 0x9000);
    assert_eq!(d.mode(), Mode::Protected as u8);
}

/// An INITIALIZE that is refused changes nothing, least of all the link keys.
#[test]
fn a_refused_initialize_leaves_the_chip_alone() {
    let chip = Shared::fitted();
    let mut d = Device::new();
    let init = |so: &[u8]| [&[0x82, 8], so, &[0x81, 6], USER, &[0x93, 8], &[0x31; 8]].concat();
    assert_eq!(d.send(0x50, 0, 0, &init(SO)).0, 0x6A80);
    assert_eq!(chip.taken_over(), 0);
    assert_eq!(d.mode(), Mode::Unused as u8);
    assert_eq!(d.init(SO, USER), 0x9000);
    assert_eq!(chip.taken_over(), 1);
    // On a board in use neither does it cost the officer an attempt.
    for _ in 0..8 {
        assert_eq!(d.send(0x50, 0, 0, &init(SO)).0, 0x6A80);
        assert_eq!(d.send(0x50, 0, 0, &init(NEW_SO)).0, 0x6A80);
    }
    assert_eq!(chip.taken_over(), 1);
    d.replug();
    assert_eq!((d.user(USER), d.so(SO)), (0x9000, 0x9000));
}

/// The limit INITIALIZE was given holds from then on, chip or no chip.
#[test]
fn a_pin_limit_holds() {
    for fitted in [true, false] {
        for limit in [1u8, 2, 3, 7, 15] {
            if fitted {
                Shared::fitted();
            } else if cfg!(feature = "require-secure-chip") {
                continue;
            } else {
                vault::remove();
            }
            let mut d = Device::new();
            let init = [&[0x82, 8], SO, &[0x81, 6], USER, &[0x91, 1, limit]].concat();
            assert_eq!(d.send(0x50, 0, 0, &init).0, 0x9000);
            let wrong = |d: &mut Device, pin: &[u8]| {
                for left in (1..limit).rev() {
                    assert_eq!(d.user(b"000000"), 0x63C0 | u16::from(left));
                }
                d.replug();
                assert_eq!(d.user(pin), 0x9000);
                assert_eq!(d.user(&[]), 0x63C0 | u16::from(limit));
            };
            wrong(&mut d, USER);
            wrong(&mut d, USER);
            assert_eq!(d.change(0x81, USER, NEW), 0x9000);
            wrong(&mut d, NEW);
            for _ in 0..limit {
                d.user(USER);
            }
            assert_eq!(d.user(NEW), 0x6983);
            assert_eq!(d.so(SO), 0x9000);
            assert_eq!(d.send(0x2C, 2, 0x81, USER).0, 0x9000);
            d.replug();
            wrong(&mut d, USER);
        }
    }
}

#[cfg(not(feature = "require-secure-chip"))]
#[test]
fn without_a_chip_it_works_and_says_so() {
    vault::remove();
    let mut d = Device::new();
    assert_eq!(d.mode(), Mode::Reduced as u8);
    assert_eq!(d.init(SO, USER), 0x9000);
    assert_eq!(
        (d.user(USER), d.generate(), d.sign()),
        (0x9000, 0x9000, 0x9000)
    );
    assert_eq!(d.stored(1), 32);
    d.replug();
    assert_eq!((d.user(USER), d.sign(), d.mode()), (0x9000, 0x9000, 0));
    // A chip that turns up later changes nothing before INITIALIZE.
    Shared::fitted();
    d.replug();
    assert_eq!((d.user(USER), d.sign()), (0x9000, 0x9000));
    assert_eq!(d.mode(), Mode::Unused as u8);
}

#[test]
fn a_chip_that_goes_silent_is_no_way_in_and_costs_no_attempt() {
    let chip = Shared::fitted();
    let mut d = Device::new();
    assert_eq!(d.init(SO, USER), 0x9000);
    assert_eq!((d.user(USER), d.generate()), (0x9000, 0x9000));
    d.replug();
    chip.silent(true);
    for _ in 0..8 {
        assert_eq!(d.user(USER), vault::SW_CHIP);
        assert_eq!(d.so(SO), vault::SW_CHIP);
        assert_eq!(d.init(SO, NEW), vault::SW_CHIP);
        assert_eq!(d.sign(), 0x6982);
    }
    assert_eq!(d.mode(), Mode::Missing as u8);
    chip.silent(false);
    assert_eq!((d.user(USER), d.sign()), (0x9000, 0x9000));
    // Within a session the chip isn't needed.
    chip.silent(true);
    assert_eq!(d.sign(), 0x9000);
    assert_eq!(d.change(0x81, USER, NEW), vault::SW_CHIP);
}

#[test]
fn another_chip_or_a_new_one_opens_nothing() {
    Shared::fitted();
    let mut d = Device::new();
    assert_eq!(d.init(SO, USER), 0x9000);
    // Same PINs and even the same link keys, but not the same salts.
    Shared::fitted();
    d.replug();
    assert_eq!(d.user(USER), vault::SW_CHIP);
    let mut other = Device::new();
    assert_eq!(other.init(SO, USER), 0x9000);
    assert_eq!(d.user(USER), 0x63C2);
    assert_eq!(d.so(SO), 0x63C4);
}

#[test]
fn an_initialize_that_is_cut_short_can_be_done_again() {
    let _chip = Shared::fitted();
    let mut d = Device::new();
    assert_eq!(d.init(SO, USER), 0x9000);
    // The chip has the new PINs, flash still says the old ones.
    let before = (d.store.blobs.clone(), d.store.counters.clone());
    assert_eq!(d.init(SO, NEW), 0x9000);
    (d.store.blobs, d.store.counters) = before;
    d.replug();
    assert_eq!(d.user(NEW), vault::SW_CHIP);
    assert_eq!(d.so(SO), vault::SW_CHIP);
    assert_eq!(d.init(SO, USER), 0x9000);
    d.replug();
    assert_eq!(
        (d.user(USER), d.generate(), d.sign()),
        (0x9000, 0x9000, 0x9000)
    );
}

#[test]
fn the_dkek_is_locked_away_with_the_session() {
    Shared::fitted();
    let mut d = Device::new();
    let mut i = std::vec![0x82, 8];
    i.extend_from_slice(SO);
    i.extend_from_slice(&[0x81, 6]);
    i.extend_from_slice(USER);
    i.extend_from_slice(&[0x92, 1, 1]);
    assert_eq!(d.send(0x50, 0, 0, &i).0, 0x9000);
    if cfg!(feature = "approved-mode") {
        assert_eq!(d.user(USER), 0x9000);
        assert_eq!(d.send(0x52, 0, 0, &[5; 32]).0, 0x6985, "in clear");
        return;
    }
    // A share needs a PIN here, or the DKEK could not be stored.
    assert_eq!(d.send(0x52, 0, 0, &[5; 32]).0, 0x6982);
    assert_eq!(d.user(USER), 0x9000);
    let (sw, open) = d.send(0x52, 0, 0, &[5; 32]);
    assert_eq!((sw, open.len()), (0x9000, 10));
    assert!(d.d.sc_hsm.state.dkek.is_ready());

    for replug in [false, true] {
        if replug {
            d.replug();
        } else {
            d.d.clear_session();
            d.select();
        }
        let s = &d.d.sc_hsm.state;
        assert!(!s.dkek.is_ready() && s.domain.is_none() && s.vault.secret.is_none());
        // Its check value stays readable, as sc-hsm-tool shows it.
        assert_eq!(d.send(0x52, 0, 0, &[]), (0x9000, open.clone()));
        assert_eq!(d.user(USER), 0x9000);
        assert_eq!(d.d.sc_hsm.state.dkek.get_dkek(), Some(&[5; 32]));
        assert_eq!(d.d.sc_hsm.state.domain.is_some(), crate::crypto::DEPRECATED);
        assert_eq!(d.send(0x52, 0, 0, &[]), (0x9000, open.clone()));
    }
    // A wrong PIN ends the session and what it had open.
    assert_eq!(d.user(NEW), 0x63C2);
    assert!(!d.d.sc_hsm.state.dkek.is_ready());
    assert_eq!(d.stored(0xFD), 33 + 29);
    let _ = ScHsm::sc_hsm_dkek_key_id();
}

#[test]
fn a_locked_key_is_tied_to_its_place_and_use() {
    let chip = Shared::fitted();
    let mut d = Device::new();
    assert_eq!(d.init(SO, USER), 0x9000);
    assert_eq!((d.user(USER), d.generate()), (0x9000, 0x9000));
    let secret = d.d.sc_hsm.state.vault.secret.clone();
    let id = KeyId::sc_hsm(0, 1);
    let good = d.store.fetch_key(id).unwrap().unwrap();
    let mut try_with = |change: &dyn Fn(&mut crate::security::key_management::KeyObject)| {
        let mut o = d.store.fetch_key(id).unwrap().unwrap();
        change(&mut o);
        d.store.save_key(&o).unwrap();
        let r = vault::Guarded::new(&mut d.store, secret.clone()).fetch_key(id);
        d.store.save_key(&good).unwrap();
        r.is_ok()
    };
    assert!(try_with(&|_| {}));
    assert!(!try_with(&|o| o.key_flags ^= 8));
    assert!(!try_with(&|o| o.private_key[3] ^= 1));
    assert!(!try_with(&|o| {
        // A key that was never under the secret doesn't pass for one.
        o.private_key.truncate(32);
    }));
    drop(chip);
}

#[test]
fn an_initialize_can_be_cut_anywhere() {
    for first in [true, false] {
        for calls in 0..=20 {
            let chip = Shared::fitted();
            let mut d = Device::new();
            if first {
                // The start-up asks the chip, so a silent one is a fault.
                assert_eq!(d.mode(), Mode::Unused as u8);
            } else {
                assert_eq!(d.init(SO, USER), 0x9000);
            }
            chip.answers(calls);
            let cut = d.init(SO, NEW) != 0x9000;
            // A W72's PIN is one more to erase.
            let needs = 3 + usize::from(!first) + Gate::ALL.len() - 2;
            assert_eq!(cut, (calls as usize) < needs);
            chip.silent(false);
            d.replug();
            if cut {
                assert_eq!(d.init(SO, NEW), 0x9000);
                d.replug();
            }
            assert_eq!(d.mode(), Mode::Protected as u8);
            assert_eq!((d.user(NEW), d.so(SO)), (0x9000, 0x9000));
            assert_eq!((d.generate(), d.sign()), (0x9000, 0x9000));
        }
    }
}

/// Zeroise: nothing is left behind either PIN, and it is never called done
/// without the chip's word for it.
#[test]
fn a_wipe_leaves_nothing_in_the_chip() {
    let c = Shared::fitted();
    assert!(!vault::answered());
    for &gate in Gate::ALL {
        let pin = USER;
        assert!(vault::seal(gate, pin, &[9; 16], 3, &Secret::new([5; 32])).is_ok());
    }
    assert!(vault::answered());
    // An erase and a look for each: the link fails at any of them.
    for calls in 0..2 * Gate::ALL.len() {
        c.answers(calls);
        assert_eq!(vault::wipe(), Err(ChipError::Link), "{calls}");
    }
    c.silent(false);
    assert_eq!(vault::wipe(), Ok(()));
    for &gate in Gate::ALL {
        let left = c.clone().open(gate, &[0; PIN_KEY_LEN]);
        assert_eq!(left.unwrap_err(), ChipError::Empty);
    }
    assert_eq!(vault::wipe(), Ok(()), "a blank chip is fine too");
}

/// DIP switch 7 points the user PIN at the W72: a PIN of its own, which
/// opens that chip's keys and no other.
#[cfg(feature = "w72")]
mod w72_pin {
    use super::*;
    use crate::protocol::sc_hsm::w72_pin::tests::SWITCH;
    const W72: &[u8] = b"975310";
    const MAIN_KEY: u8 = 0xD8;
    const W72_KEY: u8 = 0xDC;
    const LOCKED: u16 = 0x6982;

    fn switch(to_w72: bool) {
        SWITCH.with(|s| s.set(to_w72));
    }
    impl Device {
        fn make(&mut self, key: u8, algo: u8) -> u16 {
            self.send(0x46, key, 0, &[0x5F, 0x29, 1, algo]).0
        }
        fn use_key(&mut self, key: u8) -> u16 {
            match self.send(0x68, key, 0xD8, b"a message").0 {
                0x6100..=0x61FF => 0x9000, // and the rest of the signature
                sw => sw,
            }
        }
        fn delete(&mut self, key: u8) -> u16 {
            self.send(0xE4, 2, 0, &[0xCC, key]).0
        }
        /// The officer sets the PIN that the switch points at.
        fn set_pin(&mut self, pin: &[u8]) -> u16 {
            assert_eq!(self.send(0x20, 0, 0x88, SO).0, 0x9000);
            let sw = self.send(0x2C, 2, 0x81, pin).0;
            self.replug();
            sw
        }
    }
    fn board() -> (Shared, Device) {
        let c = Shared::fitted();
        w72::sim(true);
        switch(false);
        let mut d = Device::new();
        assert_eq!(d.init(SO, USER), 0x9000);
        (c, d)
    }

    #[test]
    fn each_pin_opens_its_own_chip() {
        let (_c, mut d) = board();
        assert_eq!((d.user(USER), d.make(1, MAIN_KEY)), (0x9000, 0x9000));
        assert_eq!(d.make(2, W72_KEY), LOCKED, "not with this PIN");

        switch(true);
        assert_eq!(d.use_key(1), LOCKED, "moving it ends the login");
        // Nobody has set a PIN; asking and trying cost nothing.
        for _ in 0..5 {
            assert_eq!(d.user(USER), LOCKED);
        }
        assert_eq!(d.send(0x2C, 2, 0x81, W72).0, LOCKED, "officers only");
        assert_eq!(d.set_pin(W72), 0x9000);
        assert_eq!(d.send(0x20, 0, 0x81, &[]).0, 0x63C3);
        assert_eq!(d.user(USER), 0x63C2, "the box's PIN is not it");
        assert_eq!(d.user(W72), 0x9000);
        assert_eq!((d.make(2, W72_KEY), d.use_key(2)), (0x9000, 0x9000));
        // The stored key is full to the last byte.
        let full = crate::security::key_management::MAX_OBJECT_DATA_SIZE;
        assert_eq!(d.stored(2), full);
        // No hold on the main chip's keys.
        for r in [
            d.use_key(1),
            d.make(3, MAIN_KEY),
            d.make(1, W72_KEY),
            d.delete(1),
        ] {
            assert_eq!(r, LOCKED);
        }
        // Certificates can be stored.
        assert_eq!(
            d.send(0xD7, 0xCE, 2, &[0x54, 2, 0, 0, 0x53, 1, 9]).0,
            0x9000
        );

        switch(false);
        assert_eq!((d.use_key(2), d.user(W72)), (LOCKED, 0x63C2));
        assert_eq!((d.user(USER), d.use_key(1)), (0x9000, 0x9000));
        for r in [d.use_key(2), d.make(2, MAIN_KEY), d.delete(2)] {
            assert_eq!(r, LOCKED);
        }
        switch(true);
        d.replug();
        assert_eq!((d.use_key(2), d.user(W72)), (LOCKED, 0x9000));
        assert_eq!((d.use_key(2), d.delete(2)), (0x9000, 0x9000));
        switch(false);
    }

    #[test]
    fn wrong_pins_block_it_and_the_officer_sets_a_new_one() {
        let (c, mut d) = board();
        switch(true);
        assert_eq!(d.set_pin(W72), 0x9000);
        assert_eq!((d.user(W72), d.make(1, W72_KEY)), (0x9000, 0x9000));
        // A chip that says nothing costs no try, and opens nothing.
        c.silent(true);
        assert_eq!((d.user(W72), d.use_key(1)), (vault::SW_CHIP, LOCKED));
        c.silent(false);

        assert_eq!(d.change(0x81, USER, NEW), 0x63C2);
        assert_eq!(d.change(0x81, W72, NEW), 0x9000);
        // Across power cuts, and not by clearing the count on flash alone.
        for sw in [0x63C2, 0x63C1, 0x6983, 0x6983] {
            d.replug();
            assert_eq!(d.user(W72), sw);
        }
        assert_eq!(d.user(NEW), 0x6983);
        // The box's own PIN is another matter.
        switch(false);
        assert_eq!(d.user(USER), 0x9000);
        switch(true);
        // Forgotten or blocked: the keys are still there.
        assert_eq!(d.set_pin(USER), 0x9000, "the same as the box's will do");
        assert_eq!((d.user(USER), d.use_key(1)), (0x9000, 0x9000));
        switch(false);
    }

    #[test]
    fn a_new_start_takes_the_pin_and_its_keys() {
        let (c, mut d) = board();
        switch(true);
        assert_eq!(d.set_pin(W72), 0x9000);
        assert_eq!((d.user(W72), d.make(1, W72_KEY)), (0x9000, 0x9000));
        assert_eq!(d.init(SO, USER), 0x9000);
        assert_eq!((d.user(W72), d.use_key(1)), (LOCKED, LOCKED));
        let mut chip = c.clone();
        let left = chip.open(Gate::W72, &[0; PIN_KEY_LEN]).unwrap_err();
        assert_eq!(left, ChipError::Empty);
        assert_eq!(d.set_pin(W72), 0x9000);
        assert_eq!((d.user(W72), d.use_key(1)), (0x9000, LOCKED));
        assert_eq!(d.make(1, W72_KEY), 0x9000, "the number is free again");
        switch(false);
    }

    /// Cut the secure chip off after every number of calls: afterwards the
    /// PIN is the old one, or the officer can set it again.
    #[test]
    fn setting_it_can_be_cut_short() {
        let (c, mut d) = board();
        switch(true);
        for calls in 0..3 {
            assert_eq!(d.send(0x20, 0, 0x88, SO).0, 0x9000);
            c.answers(calls);
            let sw = d.send(0x2C, 2, 0x81, W72).0;
            c.silent(false);
            d.replug();
            assert_eq!(d.user(W72) == 0x9000, sw == 0x9000, "{calls}");
            assert_eq!(d.set_pin(W72), 0x9000);
            assert_eq!(d.user(W72), 0x9000);
        }
        switch(false);
    }
}
