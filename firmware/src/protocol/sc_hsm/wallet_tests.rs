//! Host tests: no command but WALLET gets anything out of a wallet key.
//! Signing with several devices is tested in `wallet/check`.

use super::policy_tests::{logged_in, run, BlobStore};
use super::*;
use crate::security::key_management::KeyType as KmType;
use crate::wallet::{keys::Account, screen::mock::user};
use pico2hsm_core::apdu::{SW_CONDITIONS_NOT_SATISFIED, SW_FILE_NOT_FOUND};

const KEY: u8 = 1;

fn apdu(ins: u8, p1: u8, p2: u8, data: &[u8]) -> Vec<u8, 300> {
    let mut v = Vec::new();
    v.extend_from_slice(&[0x80, ins, p1, p2]).unwrap();
    if !data.is_empty() {
        v.push(data.len() as u8).unwrap();
        v.extend_from_slice(data).unwrap();
    }
    v
}

/// A device with a wallet key, a DKEK and both PINs entered.
fn device() -> (ScHsm, BlobStore, [u8; 32]) {
    let (mut hsm, mut store) = (logged_in(), BlobStore::new());
    hsm.state.so_pin_verified = true;
    hsm.state.dkek_shares_required = 1;
    hsm.state.dkek.init_shares(1);
    hsm.state.dkek.import_share_raw(&[0xAA; 32]).unwrap();
    let new = apdu(wallet::INS_WALLET, wallet::P1_NEW_KEY, KEY, &[]);
    let ((sw, r), pages) = user(1, || run(&mut hsm, &mut store, &new));
    assert_eq!((sw, r.len(), pages.len()), (SW_OK, 82, 1));
    let obj = store.load(KeyId::sc_hsm(0, KEY)).unwrap();
    assert_eq!(obj.key_type, KmType::Wallet);
    (hsm, store, obj.private_key[..].try_into().unwrap())
}

/// Every instruction with every algorithm byte, on that key.
#[test]
fn every_other_command_refuses_a_wallet_key() {
    let (mut hsm, mut store, secret) = device();
    let id = KeyId::sc_hsm(0, KEY);
    let data: [&[u8]; 4] = [
        &[0x11; 32],
        &[0x80, 0, 0, 0],
        &[0x7C, 0x04, 0x81, 0x02, 0xAB, 0xCD],
        &[4; 65],
    ];
    let (sw, _) = run(&mut hsm, &mut store, &apdu(0x68, 2, 0x70, &[1; 32]));
    assert_eq!(sw, SW_FILE_NOT_FOUND);
    for ins in [
        sign::INS_SIGN,
        decrypt::INS_DECRYPT,
        cipher_sym::INS_CIPHER_SYM,
        general_auth::INS_GENERAL_AUTH,
        bip_slip::INS_BIP_SLIP,
        pso::INS_PSO,
    ] {
        for p2 in 0..=255 {
            // The key by its number, and through MSE SET.
            for p1 in [KEY, 2, 0x80, 0x86, 0x8E, 0x9E] {
                for d in data {
                    hsm.state.current_key_id = Some(KEY);
                    hsm.state.current_algo = Some(p2);
                    let (sw, r) = run(&mut hsm, &mut store, &apdu(ins, p1, p2, d));
                    assert_ne!(sw, SW_OK, "{ins:02x} {p1:02x} {p2:02x}");
                    assert!(r.is_empty());
                }
            }
        }
    }
    // Nothing that answers with data has the secret in it.
    for ins in [
        extras::INS_EXTRAS,
        list_keys::INS_LIST_KEYS,
        0xB0,
        0xB1,
        0xA4,
    ] {
        for p1 in 0..=255 {
            for p2 in [0, KEY, 0xC4] {
                let (_, r) = run(&mut hsm, &mut store, &apdu(ins, p1, p2, &[]));
                assert!(!r.windows(8).any(|w| secret.windows(8).any(|s| s == w)));
            }
        }
    }
    let after = store.load(id).unwrap();
    assert_eq!(after.private_key[..], secret);
    assert_eq!(after.policy, Default::default());
}

#[test]
fn a_wallet_key_is_not_replaced_and_its_pages_stay_on() {
    let (mut hsm, mut store, secret) = device();
    let new = |r| apdu(wallet::INS_WALLET, wallet::P1_NEW_KEY, r, &[]);
    for r in [0, KEY, 0xFC, 0xFF] {
        let ((sw, _), pages) = user(9, || run(&mut hsm, &mut store, &new(r)));
        assert_eq!((sw, pages.len()), (SW_CONDITIONS_NOT_SATISFIED, 0), "{r}");
    }
    let ((sw, _), _) = user(0, || run(&mut hsm, &mut store, &new(2)));
    assert_eq!(sw, crate::presence::SW_NOT_APPROVED);
    assert!(store.load(KeyId::sc_hsm(0, 2)).is_none());
    // "No press for this key" (EXTRAS 65).
    let (sw, _) = run(&mut hsm, &mut store, &apdu(0x54, 0x65, KEY, &[1]));
    assert_eq!(sw, SW_CONDITIONS_NOT_SATISFIED);
    let obj = store.load(KeyId::sc_hsm(0, KEY)).unwrap();
    assert_eq!(obj.private_key[..], secret);

    // OpenSC doesn't see it as an EC key, and a random ID was given to it.
    assert!(read_binary::in_pkcs15(CoreKeyType::EcPrivateK256 as u8));
    assert!(!read_binary::in_pkcs15(CoreKeyType::Bip32Wallet as u8));
}

#[test]
fn two_keys_differ_and_a_key_always_gives_the_same_account() {
    let (_, _, a) = device();
    let (_, _, b) = device();
    let account = |k| Account::new(k).unwrap().public();
    assert_ne!(a, b);
    assert_ne!(account(&a), account(&b));
    assert_eq!(account(&a), account(&a));
}
