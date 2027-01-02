//! Host tests: ML-DSA-87 keys in the W72, APDU in, the W72's own C code at
//! the other end of the wires.

extern crate std;
use super::commands::chip_key::{MAX_CHIP_KEYS, SW_NO_CHIP};
use super::policy_tests::{run, BlobStore};
use super::*;
use crate::secure_chip::w72;
use crate::security::key_policy::SW_KEY_EXHAUSTED;
use crate::storage::KeyStore as _;
use pico2hsm_core::apdu::{
    SW_CONDITIONS_NOT_SATISFIED, SW_FILE_NOT_FOUND, SW_MEMORY_FAILURE, SW_SECURITY_STATUS,
};
use pico2hsm_pqc::mldsa::{verify, Message, Set};

const ANSWER: usize = pico2hsm_core::apdu::MAX_RESPONSE + 2;

/// With both PINs, as no session can be: the switch is for other tests
/// (`secure_chip::vault_tests`).
fn logged_in() -> ScHsm {
    let mut hsm = super::policy_tests::logged_in();
    hsm.state.w72.open_for_test();
    hsm
}

const PARTS: core::ops::RangeInclusive<u32> = 1..=4;

fn part(key: u8, n: u32) -> KeyId {
    KeyId(w72_pin::APPLET << 16 | n << 8 | u32::from(key))
}

fn send(
    hsm: &mut ScHsm,
    store: &mut BlobStore,
    head: [u8; 4],
    data: &[u8],
) -> (u16, Vec<u8, ANSWER>) {
    let mut v: Vec<u8, 4096> = Vec::new();
    v.extend_from_slice(&head).unwrap();
    if !data.is_empty() {
        let n = (data.len() as u16).to_be_bytes();
        v.extend_from_slice(&[0, n[0], n[1]]).unwrap();
        v.extend_from_slice(data).unwrap();
    }
    run(hsm, store, &v)
}

fn generate(
    hsm: &mut ScHsm,
    store: &mut BlobStore,
    key: u8,
    more: &[u8],
) -> (u16, Vec<u8, ANSWER>) {
    let mut d: Vec<u8, 32> = Vec::from_slice(&[0x5F, 0x29, 1, 0xDC]).unwrap();
    d.extend_from_slice(more).unwrap();
    send(hsm, store, [0, 0x46, key, 0], &d)
}

fn sign(hsm: &mut ScHsm, store: &mut BlobStore, key: u8, msg: &[u8]) -> (u16, Vec<u8, ANSWER>) {
    send(hsm, store, [0x80, 0x68, key, 0xD8], msg)
}

fn check(pk: &[u8], msg: &[u8], sig: &[u8]) -> bool {
    let m = Message::Pure { msg, ctx: &[] };
    verify(Set::MlDsa87, pk, m, sig)
}

#[test]
fn a_chip_key_signs_and_is_never_backed_up() {
    w72::sim(true);
    let (mut hsm, mut store) = (logged_in(), BlobStore::new());
    let (sw, r) = generate(&mut hsm, &mut store, 1, &[]);
    assert_eq!((sw, r.len()), (SW_OK, 20 + 2592));
    assert_eq!(&r[..3], &[0x7F, 0x49, 0x82]);
    let pk = &r[20..];
    assert!(PARTS.into_iter().all(|n| store.load(part(1, n)).is_some()));

    let msg = [0x42; 3000];
    let (sw, sig) = sign(&mut hsm, &mut store, 1, &msg);
    assert_eq!(sw, SW_OK);
    assert!(check(pk, &msg, &sig));
    let (sw, again) = send(&mut hsm, &mut store, [0x80, 0x54, 0x60, 1], &[]);
    assert_eq!((sw, &again[..]), (SW_OK, pk));
    // Tools ask which keys these are.
    let (sw, r) = send(&mut hsm, &mut store, [0x80, 0x54, 0x69, 2], &[]);
    assert_eq!((sw, &r[4..]), (SW_OK, &[1][..]));

    // Hash-only signing: the enclave has no such thing.
    let mu = send(&mut hsm, &mut store, [0x80, 0x68, 1, 0xD9], &[1; 64]).0;
    assert_eq!(mu, SW_CONDITIONS_NOT_SATISFIED);

    // WRAP KEY: refused, with a DKEK set too.
    hsm.state.dkek.set_dkek_direct(&[3; 32]);
    let (sw, blob) = send(&mut hsm, &mut store, [0x80, 0x72, 1, 0x92], &[]);
    assert_eq!((sw, blob.len()), (0x6A81, 0));

    hsm.state.w72.lock();
    assert_eq!(sign(&mut hsm, &mut store, 1, &msg).0, SW_SECURITY_STATUS);
    hsm.state.w72.open_for_test();

    // Deleting takes all five objects.
    let del = [0x00, 0xE4, 0x02, 0x00];
    assert_eq!(send(&mut hsm, &mut store, del, &[0xCC, 1]).0, SW_OK);
    assert!(store.load(KeyId::sc_hsm(0, 1)).is_none());
    assert!(PARTS.into_iter().all(|n| store.load(part(1, n)).is_none()));
    assert_eq!(sign(&mut hsm, &mut store, 1, &msg).0, SW_FILE_NOT_FOUND);
}

#[test]
fn without_its_chip_no_key_is_made_or_used() {
    let (mut hsm, mut store) = (logged_in(), BlobStore::new());
    // No chip fitted; one that does not answer; one nobody paired.
    assert_eq!(generate(&mut hsm, &mut store, 1, &[]).0, SW_NO_CHIP);
    w72::sim(true);
    w72::with(|c| c.unwrap().port.absent = true);
    assert_eq!(generate(&mut hsm, &mut store, 1, &[]).0, SW_NO_CHIP);
    w72::sim(false);
    let sw = generate(&mut hsm, &mut store, 1, &[]).0;
    assert_eq!(sw, SW_CONDITIONS_NOT_SATISFIED);
    assert!(store.blobs.is_empty() && hsm.state.key_index.is_empty());

    // Another W72 on the same board.
    w72::sim(true);
    assert_eq!(generate(&mut hsm, &mut store, 1, &[]).0, SW_OK);
    w72::sim(true);
    let sw = sign(&mut hsm, &mut store, 1, b"m").0;
    assert_eq!(sw, SW_CONDITIONS_NOT_SATISFIED);
}

#[test]
fn pairing_takes_the_so_pin_and_a_press() {
    w72::sim(false);
    w72::with(|c| c.unwrap().port.chip.enclave.lifecycle = 0x1F);
    let (mut hsm, mut store) = (logged_in(), BlobStore::new());
    let mut chip = |hsm: &mut ScHsm, p2| send(hsm, &mut store, [0x80, 0x54, 0x69, p2], &[]);
    let (sw, r) = chip(&mut hsm, 0);
    assert_eq!((sw, &r[..]), (SW_OK, &[0, 0x1F, 0, 2][..]));
    hsm.state.so_pin_verified = false;
    assert_eq!(chip(&mut hsm, 1).0, SW_SECURITY_STATUS);
    hsm.state.so_pin_verified = true;
    #[cfg(feature = "approve-button")]
    crate::presence::mock::unattended(|| assert_ne!(chip(&mut hsm, 1).0, SW_OK));
    let (sw, r) = chip(&mut hsm, 1);
    assert_eq!((sw, r[0]), (SW_OK, 1));
    assert_eq!(chip(&mut hsm, 1).0, SW_CONDITIONS_NOT_SATISFIED);
}

#[test]
fn half_written_and_mixed_records_are_refused() {
    w72::sim(true);
    let (mut hsm, mut store) = (logged_in(), BlobStore::new());
    assert_eq!(generate(&mut hsm, &mut store, 1, &[]).0, SW_OK);
    assert_eq!(generate(&mut hsm, &mut store, 2, &[]).0, SW_OK);
    // Part 2 of key 2 under key 1's ID, as an interrupted replacement has.
    let mut other = store.load(part(2, 2)).unwrap();
    other.key_id = part(1, 2).0;
    let was = store.load(part(1, 2)).unwrap();
    store.save_key(&other).unwrap();
    let sw = sign(&mut hsm, &mut store, 1, b"m").0;
    assert_eq!(sw, SW_CONDITIONS_NOT_SATISFIED);
    store.save_key(&was).unwrap();
    assert_eq!(sign(&mut hsm, &mut store, 1, b"m").0, SW_OK);

    // Writes that fail leave no new key.
    store.fail_saves = true;
    assert_eq!(generate(&mut hsm, &mut store, 3, &[]).0, SW_MEMORY_FAILURE);
    store.fail_saves = false;
    assert_eq!(sign(&mut hsm, &mut store, 3, b"m").0, SW_FILE_NOT_FOUND);

    // An ordinary key over a chip key: its parts go with the next chip key.
    let p384 = send(
        &mut hsm,
        &mut store,
        [0, 0x46, 1, 0],
        &[0x5F, 0x29, 1, 0x15],
    );
    assert_eq!(p384.0, SW_OK);
    assert!(store.load(part(1, 1)).is_some());
    assert_eq!(generate(&mut hsm, &mut store, 3, &[]).0, SW_OK);
    assert!(PARTS.into_iter().all(|n| store.load(part(1, n)).is_none()));
}

#[test]
fn use_counters_and_the_key_limit_hold() {
    w72::sim(true);
    let (mut hsm, mut store) = (logged_in(), BlobStore::new());
    let two_uses = [0x90, 4, 0, 0, 0, 2];
    assert_eq!(generate(&mut hsm, &mut store, 1, &two_uses).0, SW_OK);
    for sw in [SW_OK, SW_OK, SW_KEY_EXHAUSTED] {
        assert_eq!(sign(&mut hsm, &mut store, 1, b"m").0, sw);
    }
    for k in 2..=MAX_CHIP_KEYS as u8 {
        assert_eq!(generate(&mut hsm, &mut store, k, &[]).0, SW_OK);
    }
    let n = MAX_CHIP_KEYS as u8 + 1;
    assert_eq!(generate(&mut hsm, &mut store, n, &[]).0, SW_MEMORY_FAILURE);
    // Replacing one is not one more.
    assert_eq!(generate(&mut hsm, &mut store, 2, &[]).0, SW_OK);
}

#[test]
fn a_chip_key_is_found_again_after_a_restart() {
    w72::sim(true);
    let mut store = BlobStore::new();
    let (sw, r) = generate(&mut logged_in(), &mut store, 1, &[]);
    assert_eq!(sw, SW_OK);
    let mut d = std::boxed::Box::new(crate::apdu::dispatcher::Dispatcher::new());
    d.load_keys_from_store(&mut store);
    let index = &d.sc_hsm.state.key_index;
    // The key, and none of its parts.
    assert_eq!(index.iter().filter(|m| m.key_type != 16).count(), 1);
    let mut hsm = logged_in();
    hsm.state.key_index = index.clone();
    let (sw, sig) = sign(&mut hsm, &mut store, 1, b"m");
    assert_eq!(sw, SW_OK);
    assert!(check(&r[20..], b"m", &sig));
}
