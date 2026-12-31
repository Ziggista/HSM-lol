//! Host tests: ML-DSA and ML-KEM keys and the T-of-N DKEK split, APDU in, encrypted
//! object on "flash" out.

use super::policy_tests::{logged_in, run, BlobStore};
use super::*;
use crate::security::key_policy::SW_KEY_EXHAUSTED;
use crate::security::share_box::{self, RestoreKey, Version};
use pico2hsm_core::apdu::{
    SW_CONDITIONS_NOT_SATISFIED, SW_SECURITY_STATUS, SW_WRONG_DATA, SW_WRONG_LENGTH,
};
use pico2hsm_pqc::mldsa::{verify, Message, Set};
use pico2hsm_pqc::mlkem;

/// Short APDU, or extended when `data` needs it.
fn apdu(cla: u8, ins: u8, p1: u8, p2: u8, data: &[u8]) -> Vec<u8, 4096> {
    let mut v = Vec::new();
    v.extend_from_slice(&[cla, ins, p1, p2]).unwrap();
    if data.len() > 255 {
        let n = (data.len() as u16).to_be_bytes();
        v.extend_from_slice(&[0, n[0], n[1]]).unwrap();
    } else if !data.is_empty() {
        v.push(data.len() as u8).unwrap();
    }
    v.extend_from_slice(data).unwrap();
    v
}

type PublicKey = Vec<u8, 2592>;

/// Make a key of the kind `algo`, with the OID and the length to expect.
fn generate_kind(
    hsm: &mut ScHsm,
    store: &mut BlobStore,
    key_ref: u8,
    (algo, oid, len): (u8, &[u8], usize),
    attrs: &[u8],
) -> PublicKey {
    let mut data: Vec<u8, 64> = Vec::new();
    data.extend_from_slice(&[0x5F, 0x29, 0x01, algo]).unwrap();
    data.extend_from_slice(attrs).unwrap();
    let (sw, r) = run(hsm, store, &apdu(0x00, 0x46, key_ref, 0, &data));
    assert_eq!(sw, SW_OK);
    // 7F49 82 LLLL | 06 09 OID | 86 82 LLLL pk
    assert_eq!(&r[..3], &[0x7F, 0x49, 0x82]);
    assert_eq!(
        usize::from(u16::from_be_bytes([r[3], r[4]])),
        r.len() - 5,
        "outer length"
    );
    assert_eq!(&r[7..16], oid);
    assert_eq!(&r[16..20], &[0x86, 0x82, (len >> 8) as u8, len as u8]);
    assert_eq!(r.len(), 20 + len);
    Vec::from_slice(&r[20..]).unwrap()
}

/// An ML-DSA-65 key.
fn generate(hsm: &mut ScHsm, store: &mut BlobStore, key_ref: u8, attrs: &[u8]) -> PublicKey {
    let set = Set::MlDsa65;
    generate_kind(hsm, store, key_ref, (0xD5, set.oid(), set.pk_len()), attrs)
}

fn sign(
    hsm: &mut ScHsm,
    store: &mut BlobStore,
    key: u8,
    algo: u8,
    data: &[u8],
) -> (u16, pico2hsm_core::apdu::ResponseBytes) {
    run(hsm, store, &apdu(0x80, 0x68, key, algo, data))
}

/// An SC-HSM session with both PINs and no DKEK.
fn officer() -> ScHsm {
    let mut hsm = logged_in();
    hsm.state.so_pin_verified = true;
    hsm
}

fn extras(
    hsm: &mut ScHsm,
    store: &mut BlobStore,
    p1: u8,
    p2: u8,
    data: &[u8],
) -> (u16, pico2hsm_core::apdu::ResponseBytes) {
    run(hsm, store, &apdu(0x80, 0x54, p1, p2, data))
}

#[test]
fn only_the_seed_is_stored_and_signatures_verify() {
    for (set, algo) in [(Set::MlDsa65, 0xD5), (Set::MlDsa87, 0xD8)] {
        signatures_verify(set, algo);
    }
}

/// `algo` signs a message, `algo + 1` a hash.
fn signatures_verify(set: Set, algo: u8) {
    let (mut hsm, mut store) = (logged_in(), BlobStore::new());
    let kind = (algo, set.oid(), set.pk_len());
    let pk = generate_kind(&mut hsm, &mut store, 1, kind, &[]);
    let obj = store.load(KeyId::sc_hsm(0, 1)).unwrap();
    assert_eq!((obj.private_key.len(), obj.public_key.len()), (32, 0));

    // A message longer than a short APDU, as a certificate is.
    let msg = [0x42u8; 3000];
    let (sw, sig) = sign(&mut hsm, &mut store, 1, algo, &msg);
    assert_eq!((sw, sig.len()), (SW_OK, set.sig_len()));
    let pure = Message::Pure {
        msg: &msg,
        ctx: &[],
    };
    assert!(verify(set, &pk, pure, &sig));
    // Hedged: the next signature differs.
    assert_ne!(sign(&mut hsm, &mut store, 1, algo, &msg).1[..], sig[..]);

    // Hash-only signing: refused unless the key was made for it.
    let (hashed, mu) = (algo + 1, [0x17u8; 64]);
    assert_eq!(
        sign(&mut hsm, &mut store, 1, hashed, &mu).0,
        SW_CONDITIONS_NOT_SATISFIED
    );
    let pk_mu = generate_kind(&mut hsm, &mut store, 3, kind, &[0x91, 2, algo, hashed]);
    let (sw, sig) = sign(&mut hsm, &mut store, 3, hashed, &mu);
    assert_eq!(sw, SW_OK);
    assert!(verify(set, &pk_mu, Message::ExternalMu(&mu), &sig));
    assert_eq!(
        sign(&mut hsm, &mut store, 1, hashed, &mu[1..]).0,
        SW_WRONG_LENGTH
    );

    // The public key can be read again, with the PIN only.
    let (sw, again) = extras(&mut hsm, &mut store, 0x60, 1, &[]);
    assert_eq!((sw, &again[..]), (SW_OK, &pk[..]));
    hsm.state.pin_verified = false;
    assert_eq!(
        extras(&mut hsm, &mut store, 0x60, 1, &[]).0,
        SW_SECURITY_STATUS
    );
    assert_eq!(
        sign(&mut hsm, &mut store, 1, algo, &msg).0,
        SW_SECURITY_STATUS
    );
}

#[test]
fn an_ml_kem_key_opens_secrets_and_nothing_else() {
    for (set, algo) in [(mlkem::Set::MlKem768, 0xDA), (mlkem::Set::MlKem1024, 0xDB)] {
        let (mut hsm, mut store) = (officer(), BlobStore::new());
        hsm.state.dkek.set_dkek_direct(&[9; 32]);
        let kind = (algo, set.oid(), set.ek_len());
        let ek = generate_kind(&mut hsm, &mut store, 1, kind, &[]);
        let obj = store.load(KeyId::sc_hsm(0, 1)).unwrap();
        assert_eq!((obj.private_key.len(), obj.public_key.len()), (64, 0));
        assert_eq!(extras(&mut hsm, &mut store, 0x60, 1, &[]).1[..], ek[..]);

        let mut ct = [0u8; mlkem::MAX_CT_LEN];
        let ct = &mut ct[..set.ct_len()];
        let secret = mlkem::encapsulate(set, &ek, &[3; 32], ct).unwrap();
        let open = |hsm: &mut ScHsm, store: &mut BlobStore, key, algo, ct: &[u8]| {
            run(hsm, store, &apdu(0x80, 0x62, key, algo, ct))
        };
        let (sw, got) = open(&mut hsm, &mut store, 1, algo, ct);
        assert_eq!((sw, &got[..]), (SW_OK, &secret[..]));
        // A changed ciphertext gives another secret, not an error.
        ct[9] ^= 1;
        let (sw, got) = open(&mut hsm, &mut store, 1, algo, ct);
        assert_eq!((sw, got.len()), (SW_OK, 32));
        assert_ne!(got[..], secret[..]);
        ct[9] ^= 1;

        // Another set's code, a wrong length, or another operation.
        let other = if algo == 0xDA { 0xDB } else { 0xDA };
        assert_ne!(open(&mut hsm, &mut store, 1, other, ct).0, SW_OK);
        assert_eq!(
            open(&mut hsm, &mut store, 1, algo, &ct[1..]).0,
            SW_WRONG_LENGTH
        );
        for sign_algo in [0xD5, 0xD8, algo, 0x70] {
            assert_ne!(sign(&mut hsm, &mut store, 1, sign_algo, &[1; 32]).0, SW_OK);
        }
        // ECDH; BIP32, whose master keys have 64 bytes too.
        assert_ne!(open(&mut hsm, &mut store, 1, 0x80, &[4; 65]).0, SW_OK);
        let bip32 = apdu(0x80, 0x60, 1, 0, &[0x80, 0, 0, 0]);
        assert_ne!(run(&mut hsm, &mut store, &bip32).0, SW_OK);

        // Backed up and brought back in another place.
        let (sw, blob) = run(&mut hsm, &mut store, &apdu(0x80, 0x72, 1, 0x92, &[]));
        assert_eq!(sw, SW_OK);
        let import = apdu(0x80, 0x74, 7, 0x93, &blob);
        assert_eq!(run(&mut hsm, &mut store, &import).0, SW_OK);
        assert_eq!(open(&mut hsm, &mut store, 7, algo, ct).1[..], secret[..]);

        // One use only; and the PIN.
        generate_kind(&mut hsm, &mut store, 2, kind, &[0x90, 4, 0, 0, 0, 1]);
        assert_eq!(open(&mut hsm, &mut store, 2, algo, ct).0, SW_OK);
        assert_eq!(open(&mut hsm, &mut store, 2, algo, ct).0, SW_KEY_EXHAUSTED);
        hsm.state.pin_verified = false;
        assert_eq!(
            open(&mut hsm, &mut store, 1, algo, ct).0,
            SW_SECURITY_STATUS
        );
    }
}

#[test]
fn algorithms_and_keys_do_not_mix() {
    let (mut hsm, mut store) = (logged_in(), BlobStore::new());
    generate(&mut hsm, &mut store, 1, &[]);
    // ECDSA with the ML-DSA key.
    assert_eq!(
        sign(&mut hsm, &mut store, 1, 0x70, &[1; 32]).0,
        SW_CONDITIONS_NOT_SATISFIED
    );
    // ML-DSA-87 with an ML-DSA-65 key.
    assert_eq!(
        sign(&mut hsm, &mut store, 1, 0xD8, &[1; 32]).0,
        SW_CONDITIONS_NOT_SATISFIED
    );
    // ML-DSA with an EC key.
    let (sw, _) = run(
        &mut hsm,
        &mut store,
        &apdu(0x00, 0x46, 2, 0, &[0x5F, 0x29, 0x01, 0x15]),
    );
    assert_eq!(sw, SW_OK);
    assert_eq!(
        sign(&mut hsm, &mut store, 2, 0xD5, &[1; 32]).0,
        SW_CONDITIONS_NOT_SATISFIED
    );
}

#[test]
fn usage_policy_applies() {
    let (mut hsm, mut store) = (logged_in(), BlobStore::new());
    // One use, pure ML-DSA only.
    generate(
        &mut hsm,
        &mut store,
        1,
        &[0x90, 4, 0, 0, 0, 1, 0x91, 1, 0xD5],
    );
    assert_eq!(
        sign(&mut hsm, &mut store, 1, 0xD6, &[1; 64]).0,
        SW_CONDITIONS_NOT_SATISFIED
    );
    assert_eq!(sign(&mut hsm, &mut store, 1, 0xD5, b"one").0, SW_OK);
    assert_eq!(
        sign(&mut hsm, &mut store, 1, 0xD5, b"two").0,
        SW_KEY_EXHAUSTED
    );
}

/// The whole ceremony: split on device A, back up a key, restore device B
/// from two of three shares, import the key, sign with it.
#[test]
fn two_of_three_restores_an_mldsa_key_on_another_device() {
    // The holders' keys, and the kind that device B makes.
    for (holders, p2) in [
        ([Version::V2; 3], 2),
        ([Version::V1; 3], 0),
        ([Version::V1, Version::V1, Version::V2], 2),
    ] {
        if holders.iter().any(|v| !v.in_use()) {
            continue;
        }
        two_of_three(holders, p2);
    }
}

fn two_of_three(versions: [Version; 3], p2: u8) {
    let (mut a, mut flash_a) = (officer(), BlobStore::new());
    assert_eq!(extras(&mut a, &mut flash_a, 0x61, 0, &[2, 3]).0, SW_OK);
    let mut shares: Vec<pico2hsm_core::apdu::ResponseBytes, 3> = Vec::new();
    let holders = versions.map(|v| RestoreKey::new(v, &mut FwRng).unwrap());
    for x in 1..=3 {
        assert!(!a.state.dkek.is_ready(), "no DKEK before the last share");
        let to = holders[usize::from(x) - 1].public();
        let (sw, s) = extras(&mut a, &mut flash_a, 0x62, x, to);
        assert_eq!(sw, SW_OK);
        shares.push(s).unwrap();
    }
    assert!(a.state.dkek.is_ready());
    // The shares can't be read again, nor the DKEK replaced.
    assert_eq!(
        extras(&mut a, &mut flash_a, 0x62, 1, &[]).0,
        SW_CONDITIONS_NOT_SATISFIED
    );
    assert_eq!(
        extras(&mut a, &mut flash_a, 0x61, 0, &[2, 3]).0,
        SW_CONDITIONS_NOT_SATISFIED
    );

    let pk = generate(&mut a, &mut flash_a, 1, &[]);
    let (sw, blob) = run(&mut a, &mut flash_a, &apdu(0x80, 0x72, 1, 0x92, &[]));
    assert_eq!(sw, SW_OK);
    let seed = flash_a
        .load(KeyId::sc_hsm(0, 1))
        .unwrap()
        .private_key
        .clone();
    assert!(!blob.windows(32).any(|w| w == &seed[..]), "encrypted");

    // Each holder opens their own share and seals it for device B.
    let (mut b, mut flash_b) = (officer(), BlobStore::new());
    let (sw, to_b) = extras(&mut b, &mut flash_b, 0x68, p2, &[]);
    assert_eq!(sw, SW_OK);
    let resealed = |x: usize| {
        let share = holders[x].open(&shares[x]).unwrap();
        assert!(!shares[x].windows(32).any(|w| w == &share[12..44]));
        let to = share_box::recipient(&to_b).unwrap();
        let mut out = pico2hsm_core::apdu::ResponseBytes::new();
        out.resize(to.version().sealed_len(), 0).unwrap();
        share_box::seal(&to, &share, &mut FwRng, &mut out).unwrap();
        out
    };
    // A share still sealed for its holder is of no use to the device.
    assert_eq!(
        extras(&mut b, &mut flash_b, 0x63, 1, &shares[2]).0,
        SW_WRONG_DATA
    );
    assert_eq!(
        extras(&mut b, &mut flash_b, 0x63, 1, &resealed(2)).1[..],
        [1]
    );
    assert!(!b.state.dkek.is_ready());
    assert_eq!(
        extras(&mut b, &mut flash_b, 0x63, 1, &resealed(0)).1[..],
        [0]
    );
    assert!(b.state.restore_key.is_none());
    assert!(b.state.dkek.is_ready());
    assert_eq!(
        run(&mut b, &mut flash_b, &apdu(0x80, 0x74, 7, 0x93, &blob)).0,
        SW_OK
    );
    let (sw, sig) = sign(&mut b, &mut flash_b, 7, 0xD5, b"restored");
    assert_eq!(sw, SW_OK);
    let m = Message::Pure {
        msg: b"restored",
        ctx: &[],
    };
    assert!(verify(Set::MlDsa65, &pk, m, &sig));
}

#[test]
fn a_bad_or_repeated_holder_key_does_not_use_up_a_share() {
    let (mut hsm, mut store) = (officer(), BlobStore::new());
    assert_eq!(extras(&mut hsm, &mut store, 0x61, 0, &[2, 2]).0, SW_OK);
    let keys = [Version::V2; 2].map(|v| RestoreKey::new(v, &mut FwRng).unwrap());
    let keys = [keys[0].public(), keys[1].public()];
    let mut bad = [0u8; 1665];
    bad.copy_from_slice(keys[0]);
    bad[40] ^= 1;
    for wrong in [&bad[..], &keys[0][..1000]] {
        assert_eq!(
            extras(&mut hsm, &mut store, 0x62, 1, wrong).0,
            SW_WRONG_DATA
        );
    }
    assert_eq!(extras(&mut hsm, &mut store, 0x62, 1, keys[0]).0, SW_OK);
    // The same holder can't have both.
    assert_eq!(
        extras(&mut hsm, &mut store, 0x62, 2, keys[0]).0,
        SW_CONDITIONS_NOT_SATISFIED
    );
    assert!(!hsm.state.dkek.is_ready());
    assert_eq!(extras(&mut hsm, &mut store, 0x62, 2, keys[1]).0, SW_OK);
    assert!(hsm.state.dkek.is_ready());
    // Nothing to restore on a device that has a DKEK.
    assert_eq!(
        extras(&mut hsm, &mut store, 0x68, 2, &[]).0,
        SW_CONDITIONS_NOT_SATISFIED
    );
}

/// In clear, the shares of one split restore it; the approved build refuses
/// them both ways.
#[test]
fn shares_in_clear() {
    let (mut a, mut store) = (officer(), BlobStore::new());
    assert_eq!(extras(&mut a, &mut store, 0x61, 0, &[2, 2]).0, SW_OK);
    let one = extras(&mut a, &mut store, 0x62, 1, &[]);
    if cfg!(feature = "approved-mode") {
        assert_eq!(one.0, SW_CONDITIONS_NOT_SATISFIED);
        assert_eq!(
            extras(&mut a, &mut store, 0x63, 0, &[0; 56]).0,
            SW_CONDITIONS_NOT_SATISFIED
        );
        return;
    }
    let two = extras(&mut a, &mut store, 0x62, 2, &[]);
    let (mut b, mut store) = (officer(), BlobStore::new());
    assert_eq!(extras(&mut b, &mut store, 0x63, 0, &one.1).1[..], [1]);
    assert_eq!(extras(&mut b, &mut store, 0x63, 0, &two.1).1[..], [0]);
    assert!(b.state.dkek.is_ready());
}

#[test]
fn split_refusals() {
    let (mut hsm, mut store) = (officer(), BlobStore::new());
    for bad in [&[1u8, 3][..], &[4, 3], &[2, 9]] {
        assert_eq!(extras(&mut hsm, &mut store, 0x61, 0, bad).0, SW_WRONG_DATA);
    }
    assert_eq!(
        extras(&mut hsm, &mut store, 0x62, 1, &[]).0,
        SW_CONDITIONS_NOT_SATISFIED
    );
    assert_eq!(
        extras(&mut hsm, &mut store, 0x63, 1, &[0; 56]).0,
        SW_CONDITIONS_NOT_SATISFIED,
        "no key made for it"
    );
    // The P-256 kind of key.
    let v1 = extras(&mut hsm, &mut store, 0x68, 0, &[]).0 == SW_OK;
    assert_eq!(v1, crate::crypto::DEPRECATED);
    assert_eq!(extras(&mut hsm, &mut store, 0x68, 2, &[]).0, SW_OK);
    assert_eq!(
        extras(&mut hsm, &mut store, 0x63, 1, &[0; 56]).0,
        SW_WRONG_DATA
    );
    // The SO-PIN is needed, not the user PIN.
    hsm.state.so_pin_verified = false;
    for p1 in [0x61, 0x62, 0x63, 0x68] {
        assert_eq!(
            extras(&mut hsm, &mut store, p1, 1, &[2, 3]).0,
            SW_SECURITY_STATUS
        );
    }
}

#[test]
fn a_no_export_key_stays() {
    let (mut hsm, mut store) = (officer(), BlobStore::new());
    hsm.state.dkek.set_dkek_direct(&[9; 32]);
    generate(&mut hsm, &mut store, 1, &[0xD4, 1, 0x08]);
    let (sw, _) = run(&mut hsm, &mut store, &apdu(0x80, 0x72, 1, 0x92, &[]));
    assert_eq!(sw, SW_CONDITIONS_NOT_SATISFIED);
}

#[cfg(feature = "approve-button")]
#[test]
fn signing_and_export_wait_for_a_press() {
    use crate::presence::{
        mock::{presses, unattended},
        SW_NOT_APPROVED,
    };
    let (mut hsm, mut store) = (officer(), BlobStore::new());
    unattended(|| {
        assert_eq!(
            extras(&mut hsm, &mut store, 0x61, 0, &[2, 3]).0,
            SW_NOT_APPROVED
        );
    });
    hsm.state.dkek.set_dkek_direct(&[9; 32]);
    // A key with one use: a refusal must not spend it.
    generate(&mut hsm, &mut store, 1, &[0x90, 4, 0, 0, 0, 1]);
    generate(&mut hsm, &mut store, 2, &[]);
    let export = apdu(0x80, 0x72, 2, 0x92, &[]);
    unattended(|| {
        assert_eq!(sign(&mut hsm, &mut store, 1, 0xD5, b"x").0, SW_NOT_APPROVED);
        assert_eq!(run(&mut hsm, &mut store, &export).0, SW_NOT_APPROVED);
        // Nor can the need for a press be turned off without one.
        assert_eq!(
            extras(&mut hsm, &mut store, 0x65, 2, &[1]).0,
            SW_NOT_APPROVED
        );
        assert_eq!(
            extras(&mut hsm, &mut store, 0x66, 0, &[]).0,
            SW_NOT_APPROVED
        );
        assert!(!crate::update_mode::requested());
    });
    let n = presses(|| {
        assert_eq!(sign(&mut hsm, &mut store, 1, 0xD5, b"x").0, SW_OK);
        assert_eq!(run(&mut hsm, &mut store, &export).0, SW_OK);
    });
    assert_eq!(n, 2);

    // Off for key 2, by the security officer only; export still needs it.
    hsm.state.so_pin_verified = false;
    assert_eq!(
        extras(&mut hsm, &mut store, 0x65, 2, &[1]).0,
        SW_SECURITY_STATUS
    );
    hsm.state.so_pin_verified = true;
    assert_eq!(extras(&mut hsm, &mut store, 0x65, 2, &[1]).1[..], [1]);
    unattended(|| {
        assert_eq!(sign(&mut hsm, &mut store, 2, 0xD5, b"x").0, SW_OK);
        assert_eq!(run(&mut hsm, &mut store, &export).0, SW_NOT_APPROVED);
        assert_eq!(extras(&mut hsm, &mut store, 0x65, 2, &[]).1[..], [1]);
    });
    assert_eq!(extras(&mut hsm, &mut store, 0x65, 2, &[0]).1[..], [0]);
    unattended(|| {
        assert_eq!(sign(&mut hsm, &mut store, 2, 0xD5, b"x").0, SW_NOT_APPROVED);
    });
}

#[test]
fn repairs_need_a_login() {
    let (mut hsm, mut store) = (officer(), BlobStore::new());
    // This store has no copies: past the check it says so.
    assert_eq!(extras(&mut hsm, &mut store, 0x48, 1, &[]).0, 0x6D00);
    hsm.state.so_pin_verified = false;
    hsm.state.pin_verified = false;
    assert_eq!(
        extras(&mut hsm, &mut store, 0x48, 1, &[]).0,
        SW_SECURITY_STATUS
    );
    assert_eq!(extras(&mut hsm, &mut store, 0x48, 0, &[]).0, 0x6D00);
}
