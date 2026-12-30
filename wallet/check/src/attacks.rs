//! What a hostile PC could send.  Each case must be refused or shown.

use crate::*;
use pico2hsm_wallet::{Destination, Error, Policy};

fn refused(p: &Psbt, policy: &Policy) -> Error {
    check(&p.serialize(), policy).err().expect("accepted")
}

fn setup() -> (Wallet, Psbt, Policy) {
    let wal = Wallet::new(2, 3, 1);
    let (psbt, policy) = (wal.spend(3), wal.policy(0));
    assert!(check(&psbt.serialize(), &policy).is_ok());
    (wal, psbt, policy)
}

#[test]
fn a_swapped_key_changes_the_code_and_a_missing_own_key_is_refused() {
    let wal = Wallet::new(2, 3, 1);
    let evil = Wallet::new(2, 3, 100);
    let us = [cosigner(&wal, 0), cosigner(&wal, 1), cosigner(&wal, 2)];
    let new = |s: &[w::Cosigner], own| Policy::new(w::Network::Regtest, 2, s, own);
    let good = new(&us, &us[0]).unwrap();
    // The same wallet in another order, seen by another device.
    assert_eq!(
        good.code(),
        new(&[us[2], us[0], us[1]], &us[1]).unwrap().code()
    );
    let swapped = new(&[us[0], us[1], cosigner(&evil, 2)], &us[0]).unwrap();
    assert_ne!(good.code(), swapped.code());
    assert_ne!(good.code(), wal_with_m(&us, 3).code());
    assert_eq!(new(&us[1..], &us[0]).err(), Some(Error::NotOurWallet));
    // Our fingerprint on somebody else's key.
    let own = wal.masters[0].fingerprint(&wal.secp).to_bytes();
    let fake = w::Cosigner::from_xpub(own, &evil.accounts[0].encode()).unwrap();
    assert_eq!(
        new(&[fake, us[1], us[2]], &us[0]).err(),
        Some(Error::NotOurWallet)
    );
    assert_eq!(
        new(&[us[0], fake, us[2]], &us[0]).err(),
        Some(Error::BadCosigner)
    );
    assert_eq!(
        new(&[us[0], us[1], us[1]], &us[0]).err(),
        Some(Error::BadCosigner)
    );
}

fn wal_with_m(us: &[w::Cosigner], m: u8) -> Policy {
    Policy::new(w::Network::Regtest, m, us, &us[0]).unwrap()
}

#[test]
fn thresholds_and_networks() {
    let wal = Wallet::new(2, 3, 1);
    let us: Vec<_> = (0..3).map(|i| cosigner(&wal, i)).collect();
    for (m, n) in [(1, 3), (0, 3), (4, 3), (2, 1)] {
        let e = Policy::new(w::Network::Regtest, m, &us[..n], &us[0]).err();
        assert_eq!(e, Some(Error::Threshold));
    }
    let good = wal.accounts[0].encode();
    // Main net, wrong depth, wrong last step, not a point on the curve.
    for (at, v) in [(3, 0x1E), (4, 3), (12, 1), (45, 5)] {
        let mut x = good;
        x[at] = v;
        assert_eq!(
            w::Cosigner::from_xpub([0; 4], &x).err(),
            Some(Error::BadCosigner)
        );
    }
}

#[test]
fn a_swapped_payment_address_is_shown() {
    let (_, mut p, policy) = setup();
    p.unsigned_tx.output[0].script_pubkey =
        ScriptBuf::from_bytes([&[0u8, 32][..], &[0xEE; 32]].concat());
    let raw = p.serialize();
    let ok = check(&raw, &policy).unwrap();
    let want =
        bitcoin::Address::from_script(&p.unsigned_tx.output[0].script_pubkey, Network::Regtest);
    assert_eq!(
        ok.outputs().next().unwrap().address.as_str(),
        want.unwrap().to_string()
    );
}

#[test]
fn false_change_is_shown_as_a_payment() {
    let (wal, p, policy) = setup();
    let evil = Wallet::new(2, 3, 100);
    let shown = |p: &Psbt| {
        let raw = p.serialize();
        let ok = check(&raw, &policy).unwrap();
        let d = ok.outputs().nth(1).unwrap().destination;
        (d, ok.leaving())
    };
    // The attacker's script under our derivation records.
    let mut a = p.clone();
    a.unsigned_tx.output[1].script_pubkey = evil.at(1, 5).0.to_p2wsh();
    assert_eq!(shown(&a), (Destination::Payment, 300_000));
    // The same keys with only one signature needed.
    let mut b = p.clone();
    b.unsigned_tx.output[1].script_pubkey = Wallet {
        m: 1,
        ..Wallet::new(1, 3, 1)
    }
    .at(1, 5)
    .0
    .to_p2wsh();
    assert_eq!(shown(&b), (Destination::Payment, 300_000));
    // The wrong index in the record.
    let mut c = p.clone();
    c.outputs[1].bip32_derivation = p.inputs[0].bip32_derivation.clone();
    assert_eq!(shown(&c).0, Destination::Payment);
    // Our own address, but too far on to be found again, or on the
    // receiving side.
    for (change, index, want) in [
        (1, 2 + w::MAX_CHANGE_GAP, Destination::Change),
        (1, 3 + w::MAX_CHANGE_GAP, Destination::OwnWallet),
        (0, 9, Destination::OwnWallet),
    ] {
        let (script, keys) = wal.at(change, index);
        let mut d = p.clone();
        d.unsigned_tx.output[1].script_pubkey = script.to_p2wsh();
        d.outputs[1].witness_script = Some(script);
        d.outputs[1].bip32_derivation = keys.into_iter().map(|(k, s)| (k.inner, s)).collect();
        assert_eq!(shown(&d), (want, 61_000));
    }
}

#[test]
fn false_amounts_are_refused() {
    let (_, p, policy) = setup();
    // Only the short record lies.
    let mut a = p.clone();
    a.inputs[0].witness_utxo.as_mut().unwrap().value = Amount::from_sat(90_000);
    assert_eq!(refused(&a, &policy), Error::PrevTxMismatch);
    // Both lie: the hash no longer fits.
    a.inputs[0].non_witness_utxo.as_mut().unwrap().output[1].value = Amount::from_sat(90_000);
    assert_eq!(refused(&a, &policy), Error::PrevTxMismatch);
    // The earlier transaction left out.
    let mut b = p.clone();
    b.inputs[1].non_witness_utxo = None;
    assert_eq!(refused(&b, &policy), Error::PrevTxMissing);
    // More out than in.
    let mut c = p.clone();
    c.unsigned_tx.output[0].value = Amount::from_sat(400_000);
    assert_eq!(refused(&c, &policy), Error::Amount);
    c.unsigned_tx.output[0].value = Amount::from_sat(u64::MAX);
    assert_eq!(refused(&c, &policy), Error::Amount);
}

#[test]
fn inputs_that_are_not_ours_are_refused() {
    let (_, p, policy) = setup();
    let evil = Wallet::new(2, 3, 100);
    let mut a = p.clone();
    let prev = evil.funding(1, 100_000, true);
    a.unsigned_tx.input[1].previous_output.txid = prev.compute_txid();
    a.inputs[1].witness_utxo = Some(prev.output[1].clone());
    a.inputs[1].non_witness_utxo = Some(prev);
    assert_eq!(refused(&a, &policy), Error::ForeignInput);
    let mut b = p.clone();
    b.inputs[1].bip32_derivation.clear();
    assert_eq!(refused(&b, &policy), Error::ForeignInput);
    let mut c = p.clone();
    c.inputs[1].witness_script = Some(evil.at(0, 1).0);
    assert_eq!(refused(&c, &policy), Error::ForeignInput);
    let mut d = p.clone();
    d.inputs[1].redeem_script = Some(p.inputs[1].witness_script.clone().unwrap().to_p2wsh());
    assert_eq!(refused(&d, &policy), Error::ForeignInput);
}

#[test]
fn unusual_requests_are_refused() {
    let (wal, p, policy) = setup();
    for t in [0u32, 2, 3, 0x81, 0x83] {
        let mut a = p.clone();
        a.inputs[2].sighash_type = Some(bitcoin::psbt::PsbtSighashType::from_u32(t));
        assert_eq!(refused(&a, &policy), Error::SighashType);
    }
    let mut ok = p.clone();
    ok.inputs[2].sighash_type = Some(EcdsaSighashType::All.into());
    assert!(check(&ok.serialize(), &policy).is_ok());

    let mut b = p.clone();
    b.unsigned_tx.input[2] = b.unsigned_tx.input[0].clone();
    b.inputs[2] = b.inputs[0].clone();
    assert_eq!(refused(&b, &policy), Error::DuplicateInput);

    let mut c = p.clone();
    c.unsigned_tx.input[0].sequence = Sequence::from_height(100);
    assert_eq!(refused(&c, &policy), Error::RelativeLock);

    let mut d = p.clone();
    d.unsigned_tx.version = transaction::Version(4);
    assert_eq!(refused(&d, &policy), Error::TxVersion);

    let mut e = p.clone();
    e.inputs[0].final_script_witness = Some(Witness::from_slice(&[[1u8]]));
    assert_eq!(refused(&e, &policy), Error::AlreadyFinal);

    // OP_RETURN, a future SegWit version, nothing at all.
    for s in [
        vec![0x6A, 1, 7],
        [&[0x52, 32][..], &[1; 32]].concat(),
        vec![],
        vec![0x51, 2, 0x4E, 0x73],
    ] {
        let mut f = p.clone();
        f.unsigned_tx.output[0].script_pubkey = ScriptBuf::from_bytes(s);
        assert_eq!(refused(&f, &policy), Error::UnknownOutput);
    }
    assert_eq!(refused(&wal.spend(33), &policy), Error::TooLarge);
    let mut g = p.clone();
    while g.unsigned_tx.output.len() < 17 {
        g.unsigned_tx.output.push(p.unsigned_tx.output[0].clone());
        g.outputs.push(Default::default());
    }
    assert_eq!(refused(&g, &policy), Error::TooLarge);
}
