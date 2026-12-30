//! Test wallets and transactions made with rust-bitcoin.
#![cfg(test)]

mod attacks;
mod device;
mod mutate;
mod vectors;

use bitcoin::{
    absolute,
    bip32::*,
    consensus::serialize,
    hashes::Hash,
    opcodes,
    psbt::Psbt,
    script,
    secp256k1::{All, Message, Secp256k1},
    sighash::{EcdsaSighashType, SighashCache},
    transaction, Amount, Network, OutPoint, PublicKey, ScriptBuf, Sequence, Transaction, TxIn,
    TxOut, Txid, Witness,
};
use pico2hsm_wallet as w;
use std::str::FromStr;

type Keys = Vec<(PublicKey, KeySource)>;

pub struct Wallet {
    pub secp: Secp256k1<All>,
    pub m: usize,
    pub masters: Vec<Xpriv>,
    pub prints: Vec<Fingerprint>,
    pub accounts: Vec<Xpub>,
}

pub fn account() -> DerivationPath {
    DerivationPath::from_str("m/48'/1'/0'/2'").unwrap()
}

/// The 78 bytes of a public key as the PC would send them.
pub fn cosigner(w: &Wallet, i: usize) -> w::Cosigner {
    w::Cosigner::from_xpub(
        w.prints[i].to_bytes(),
        &w.accounts[i].encode(),
    )
    .unwrap()
}

impl Wallet {
    pub fn new(m: usize, n: usize, seed: u8) -> Self {
        let secp = Secp256k1::new();
        let masters: Vec<_> = (0..n)
            .map(|i| Xpriv::new_master(Network::Regtest, &[seed + i as u8; 32]).unwrap())
            .collect();
        let accounts = masters
            .iter()
            .map(|x| Xpub::from_priv(&secp, &x.derive_priv(&secp, &account()).unwrap()))
            .collect();
        let prints = masters.iter().map(|x| x.fingerprint(&secp)).collect();
        Self {
            secp,
            m,
            masters,
            prints,
            accounts,
        }
    }
    pub fn policy(&self, own: usize) -> w::Policy {
        let all: Vec<_> = (0..self.masters.len()).map(|i| cosigner(self, i)).collect();
        w::Policy::new(w::Network::Regtest, self.m as u8, &all, &all[own]).unwrap()
    }
    pub fn at(&self, change: u32, index: u32) -> (ScriptBuf, Keys) {
        let step = [
            ChildNumber::Normal { index: change },
            ChildNumber::Normal { index },
        ];
        let keys: Keys = self
            .accounts
            .iter()
            .zip(&self.prints)
            .map(|(x, l)| {
                let k = x.derive_pub(&self.secp, &step).unwrap().public_key;
                (
                    PublicKey::new(k),
                    (*l, account().extend(step)),
                )
            })
            .collect();
        let mut sorted: Vec<_> = keys.iter().map(|k| k.0).collect();
        sorted.sort_by_key(|k| k.inner.serialize());
        let mut b = script::Builder::new().push_int(self.m as i64);
        for k in &sorted {
            b = b.push_key(k);
        }
        let s = b
            .push_int(sorted.len() as i64)
            .push_opcode(opcodes::all::OP_CHECKMULTISIG);
        (s.into_script(), keys)
    }
    /// An earlier transaction that pays the wallet's receiving address `i`.
    pub fn funding(&self, i: u32, sat: u64, witness: bool) -> Transaction {
        let pay = |s, a| TxOut {
            value: Amount::from_sat(a),
            script_pubkey: s,
        };
        let mut wit = Witness::new();
        if witness {
            wit.push([7u8; 72]);
            wit.push([]);
            wit.push(vec![8u8; 300]);
        }
        Transaction {
            version: transaction::Version::TWO,
            lock_time: absolute::LockTime::ZERO,
            input: vec![
                TxIn {
                    previous_output: OutPoint::new(Txid::hash(&i.to_le_bytes()), 3),
                    script_sig: ScriptBuf::from_bytes(vec![0x51; (i as usize * 90) % 600]),
                    sequence: Sequence::MAX,
                    witness: wit,
                };
                1 + i as usize % 3
            ],
            output: vec![
                pay(ScriptBuf::new(), 9),
                pay(self.at(0, i).0.to_p2wsh(), sat),
            ],
        }
    }
    /// Spend `inputs` coins of 100,000 sat: 60,000 out, the rest back.
    pub fn spend(&self, inputs: u32) -> Psbt {
        let prevs: Vec<_> = (0..inputs)
            .map(|i| self.funding(i, 100_000, i % 2 == 0))
            .collect();
        let (change, change_keys) = self.at(1, 5);
        let to = ScriptBuf::from_bytes([&[0u8, 32][..], &[0xAB; 32]].concat());
        let tx = Transaction {
            version: transaction::Version::TWO,
            lock_time: absolute::LockTime::from_consensus(840_000),
            input: prevs
                .iter()
                .map(|p| TxIn {
                    previous_output: OutPoint::new(p.compute_txid(), 1),
                    sequence: Sequence::ENABLE_RBF_NO_LOCKTIME,
                    ..Default::default()
                })
                .collect(),
            output: vec![
                TxOut {
                    value: Amount::from_sat(60_000),
                    script_pubkey: to,
                },
                TxOut {
                    value: Amount::from_sat(100_000 * u64::from(inputs) - 61_000),
                    script_pubkey: change.to_p2wsh(),
                },
            ],
        };
        let mut p = Psbt::from_unsigned_tx(tx).unwrap();
        let map = |k: Keys| k.into_iter().map(|(k, s)| (k.inner, s)).collect();
        for (i, prev) in prevs.into_iter().enumerate() {
            let (script, keys) = self.at(0, i as u32);
            p.inputs[i].witness_utxo = Some(prev.output[1].clone());
            p.inputs[i].non_witness_utxo = Some(prev);
            p.inputs[i].witness_script = Some(script);
            p.inputs[i].bip32_derivation = map(keys);
        }
        p.outputs[1].witness_script = Some(change);
        p.outputs[1].bip32_derivation = map(change_keys);
        p
    }
}

/// Read, check and approve: what the firmware will do.
pub fn check<'a>(raw: &'a [u8], policy: &'a w::Policy) -> Result<w::Checked<'a>, w::Error> {
    w::Review::open(raw, policy)?.finish()
}

#[test]
fn signed_transactions_pass_bitcoin_cores_script_checker() {
    for (m, n) in [(2, 2), (2, 3), (3, 3), (3, 5), (5, 5)] {
        let wal = Wallet::new(m, n, 1);
        for inputs in [1, 2, 7, 32] {
            let psbt = wal.spend(inputs);
            let raw = psbt.serialize();
            let mut signed = vec![Vec::<(PublicKey, Vec<u8>)>::new(); inputs as usize];
            for device in 0..m {
                let policy = wal.policy(device);
                let ok = check(&raw, &policy).unwrap();
                assert_eq!((ok.fee(), ok.leaving()), (1_000, 61_000));
                assert_eq!(ok.lock_time(), Some((840_000, false)));
                let kinds: Vec<_> = ok.outputs().map(|o| (o.destination, o.amount)).collect();
                assert_eq!(kinds[0], (w::Destination::Payment, 60_000));
                assert_eq!(kinds[1].0, w::Destination::Change);
                for i in 0..ok.inputs() {
                    let s = ok.sign_input(i).unwrap();
                    let path = account().extend([
                        ChildNumber::Normal {
                            index: s.change.into(),
                        },
                        ChildNumber::Normal { index: s.index },
                    ]);
                    let key = wal.masters[device].derive_priv(&wal.secp, &path).unwrap();
                    let public = PublicKey::new(key.private_key.public_key(&wal.secp));
                    assert_eq!(public.inner.serialize(), s.key);
                    let sig = wal
                        .secp
                        .sign_ecdsa(&Message::from_digest(s.hash), &key.private_key);
                    let mut der = sig.serialize_der().to_vec();
                    der.push(1);
                    signed[i].push((public, der));
                }
            }
            spend_is_valid(&psbt, signed);
        }
    }
}

/// Put the signatures in place and ask Bitcoin Core's script checker.
pub fn spend_is_valid(psbt: &Psbt, mut signed: Vec<Vec<(PublicKey, Vec<u8>)>>) {
    let mut tx = psbt.unsigned_tx.clone();
    for (i, sigs) in signed.iter_mut().enumerate() {
        sigs.sort_by_key(|s| s.0.inner.serialize());
        let mut wit = Witness::new();
        wit.push([]);
        sigs.iter().for_each(|s| wit.push(&s.1));
        wit.push(psbt.inputs[i].witness_script.as_ref().unwrap().as_bytes());
        tx.input[i].witness = wit;
    }
    for (i, input) in psbt.inputs.iter().enumerate() {
        let coin = input.witness_utxo.as_ref().unwrap();
        coin.script_pubkey
            .verify(i, coin.value, &serialize(&tx))
            .unwrap();
    }
}

#[test]
fn earlier_transactions_may_come_in_pieces() {
    let wal = Wallet::new(2, 3, 1);
    let mut psbt = wal.spend(6);
    let whole = psbt.serialize();
    let policy = wal.policy(1);
    let want = check(&whole, &policy).unwrap().sign_input(5).unwrap();
    let prevs: Vec<_> = psbt
        .inputs
        .iter_mut()
        .map(|i| serialize(&i.non_witness_utxo.take().unwrap()))
        .collect();
    let raw = psbt.serialize();
    for piece in [1, 2, 3, 7, 64, 100_000] {
        let mut r = w::Review::open(&raw, &policy).unwrap();
        for (i, p) in prevs.iter().enumerate() {
            assert_eq!(r.missing(), Some(i));
            let mut t = r.prev(i).unwrap();
            p.chunks(piece).for_each(|c| t.update(c).unwrap());
            r.add_prev(i, t).unwrap();
        }
        assert_eq!(r.missing(), None);
        assert_eq!(r.finish().unwrap().sign_input(5).unwrap(), want);
    }
    assert_eq!(check(&raw, &policy).err(), Some(w::Error::PrevTxMissing));
}

#[test]
fn a_session_gives_the_same_answers_and_keeps_the_order() {
    use w::Error::OutOfOrder;
    let wal = Wallet::new(2, 3, 1);
    let mut psbt = wal.spend(6);
    let policy = wal.policy(1);
    let whole = psbt.serialize();
    let want = check(&whole, &policy).unwrap().sign_input(5).unwrap();
    // Input 0 keeps its earlier transaction inside the PSBT.
    let prevs: Vec<_> = psbt.inputs[1..]
        .iter_mut()
        .map(|i| serialize(&i.non_witness_utxo.take().unwrap()))
        .collect();
    let raw = psbt.serialize();
    let tick = &|| ();
    let mut s = Box::new(w::Session::new());

    assert_eq!(s.begin(raw.len()), Err(OutOfOrder), "no wallet yet");
    s.set_wallet(policy.clone());
    assert_eq!(s.check(tick).err(), Some(OutOfOrder));
    assert_eq!(s.begin(0), Err(w::Error::Malformed));
    assert_eq!(s.begin(w::MAX_PSBT + 1), Err(w::Error::TooLarge));
    assert_eq!(s.push(&[1]), Err(OutOfOrder));

    s.begin(raw.len()).unwrap();
    s.push(&raw[..100]).unwrap();
    assert_eq!(s.missing(tick), Err(OutOfOrder), "half a PSBT");
    assert_eq!(s.prev_begin(1), Err(OutOfOrder));
    raw[100..].chunks(700).for_each(|c| s.push(c).unwrap());
    assert_eq!(s.prev_push(&[1]), Err(OutOfOrder));
    assert_eq!(s.prev_end(), Err(OutOfOrder));
    for (i, p) in prevs.iter().enumerate() {
        assert_eq!(s.missing(tick), Ok(Some(i + 1)));
        assert_eq!(s.check(tick).err(), Some(w::Error::PrevTxMissing));
        s.prev_begin(i + 1).unwrap();
        p.chunks(200).for_each(|c| s.prev_push(c).unwrap());
        s.prev_end().unwrap();
    }
    assert_eq!(s.missing(tick), Ok(None));
    assert_eq!(s.check(tick).unwrap().sign_input(5).unwrap(), want);

    // One more byte throws the PSBT and everything proven about it away.
    assert_eq!(s.push(&[0]), Err(OutOfOrder));
    assert_eq!(s.check(tick).err(), Some(OutOfOrder));
    s.begin(raw.len()).unwrap();
    raw.chunks(700).for_each(|c| s.push(c).unwrap());
    assert_eq!(s.check(tick).err(), Some(w::Error::PrevTxMissing));
    // The wrong earlier transaction proves nothing.
    s.prev_begin(1).unwrap();
    s.prev_push(&prevs[1]).unwrap();
    assert_eq!(s.prev_end(), Err(w::Error::PrevTxMismatch));
    assert_eq!(s.missing(tick), Ok(Some(1)));
    // Another wallet starts from nothing.
    s.set_wallet(policy);
    assert_eq!(s.check(tick).err(), Some(OutOfOrder));
}

#[test]
fn addresses_and_keys_match_rust_bitcoin() {
    let wal = Wallet::new(2, 3, 9);
    for i in [0, 1, 77, 0x7FFF_FFFF] {
        let want = bitcoin::Address::p2wsh(&wal.at(0, i).0, Network::Regtest).to_string();
        assert_eq!(wal.policy(0).receive_address(i).unwrap().as_str(), want);
    }
    let mut x = 1u8;
    for _ in 0..300 {
        x = x.wrapping_mul(73).wrapping_add(41);
        let h: Vec<u8> = (0..32)
            .map(|i| {
                if x % 5 == 0 && i < 4 {
                    0
                } else {
                    x ^ (i as u8).wrapping_mul(37)
                }
            })
            .collect();
        for s in [
            [&[0, 20][..], &h[..20]].concat(),
            [&[0, 32][..], &h].concat(),
            [&[0x51, 32][..], &h].concat(),
            [&[0x76, 0xA9, 20][..], &h[..20], &[0x88, 0xAC]].concat(),
            [&[0xA9, 20][..], &h[..20], &[0x87]].concat(),
        ] {
            for (ours, theirs) in [
                (w::Network::Test, Network::Testnet),
                (w::Network::Regtest, Network::Regtest),
            ] {
                let script = ScriptBuf::from_bytes(s.clone());
                let want = bitcoin::Address::from_script(&script, theirs)
                    .unwrap()
                    .to_string();
                assert_eq!(w::Address::from_script(&s, ours).unwrap().as_str(), want);
            }
        }
    }
    let mut text = [0; 112];
    let n = w::base58check(&wal.accounts[0].encode(), &mut text).unwrap();
    assert_eq!(
        std::str::from_utf8(&text[..n]).unwrap(),
        wal.accounts[0].to_string()
    );
    let master = Xpub::from_priv(&wal.secp, &wal.masters[0]);
    assert_eq!(
        w::fingerprint(&master.public_key.serialize()),
        master.fingerprint().to_bytes()
    );
}

#[test]
fn memory_use() {
    let review = size_of::<w::Review<'_>>();
    let checked = size_of::<w::Checked<'_>>();
    println!(
        "bytes: review {review}, checked {checked}, wallet {}",
        size_of::<w::Policy>()
    );
    assert!(checked < 12_000, "core 1 has a 96 KB stack");
}
