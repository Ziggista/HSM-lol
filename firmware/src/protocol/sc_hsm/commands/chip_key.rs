//! ML-DSA-87 keys that live in the board's W72 (feature `w72`).
//!
//! GENERATE KEY PAIR with 5F29 = `DC` makes one; signing uses P2 = `D8`,
//! like any ML-DSA-87 key.  `D9` (a bare hash) is refused: the enclave
//! signs whole messages only.
//!
//! Making and using them takes the W72's own PIN ([`w72_pin`]), and its
//! secret encrypts what is stored of a key.
//!
//! **Such a key has no backup.**  What is stored here is a blob that only
//! that one W72 opens, so WRAP refuses it, and a dead W72 takes the key
//! with it.  A key is never made elsewhere instead when the chip does not
//! answer.
//!
//! The record (blob and public key, 10,104 bytes) is longer than an object,
//! so it takes five: the key's own, `SHA-256(record) | first part`, and
//! parts 1 to 4 under IDs of their own.  The key's own is written last.

use pico2hsm_core::apdu::{
    ApduResponse, SW_CONDITIONS_NOT_SATISFIED, SW_INCORRECT_P1P2, SW_MEMORY_FAILURE,
    SW_SECURITY_STATUS,
};
use pico2hsm_core::error::HsmError;
use pico2hsm_core::key::{AppletId, KeyId, KeyType as CoreKeyType};
use pico2hsm_pqc::mldsa;
use sha2::{Digest, Sha256};

use crate::protocol::sc_hsm::{w72_pin, KeyMeta, ScHsmState};
use crate::secure_chip::{
    vault::{self, OVERHEAD},
    w72::{self, blob_len},
    ChipError, MlDsaSigner, ParameterSet, Secret,
};
use crate::security::key_management::{
    AlgorithmId, KeyObject, KeyType as KmType, MAX_OBJECT_DATA_SIZE,
};
use crate::security::key_policy::{authorize_use, KeyPolicy};
use crate::security::pq::Kind;
use crate::storage::KeyStore;

/// The chip does not answer, or is not the one this device knows.
pub const SW_NO_CHIP: u16 = 0x6F10;

/// Each takes four objects more than the store's key cap counts on.
pub const MAX_CHIP_KEYS: usize = 4;

/// "Make it in the W72", and how such a key is marked in the store.
pub const ALGO: u8 = AlgorithmId::MlDsa87Chip as u8;
/// What signing with it is called.
const SIGN: u8 = AlgorithmId::MlDsa87 as u8;
const CHECK: mldsa::Set = mldsa::Set::MlDsa87;
const PK_LEN: usize = CHECK.pk_len();
const SIG_LEN: usize = CHECK.sig_len();
const SET: ParameterSet = ParameterSet::MlDsa87;
const BLOB: usize = blob_len(SET);
const RECORD: usize = BLOB + PK_LEN;
const HASH: usize = 32;
/// Leaves room for the W72 PIN's encryption, which covers this object but
/// not the parts: without it they are pieces of a blob that no W72 opens.
const FIRST: usize = MAX_OBJECT_DATA_SIZE - HASH - OVERHEAD;
const PARTS: usize = (RECORD - FIRST).div_ceil(MAX_OBJECT_DATA_SIZE);

type Record = [u8; RECORD];

fn part_id(key_ref: u8, part: usize) -> KeyId {
    KeyId(w72_pin::APPLET << 16 | (part as u32) << 8 | u32::from(key_ref))
}

/// Whether `key_ref` is a key of the W72.
pub(crate) fn is_chip_key(state: &ScHsmState, key_ref: u8) -> bool {
    let id = KeyId::sc_hsm(0, key_ref).0;
    state
        .key_index
        .iter()
        .any(|m| m.key_id == id && m.algo == ALGO)
}

fn object(kind: KmType, id: KeyId, data: &[&[u8]]) -> KeyObject {
    let mut obj = KeyObject::new(kind, id.0, AppletId::ScHsm, AlgorithmId::MlDsa87Chip);
    for d in data {
        // Never longer than the object: see FIRST and PARTS.
        let _ = obj.private_key.extend_from_slice(d);
    }
    obj
}

#[inline(never)]
fn save(
    store: &mut dyn KeyStore,
    key_ref: u8,
    key_flags: u8,
    policy: KeyPolicy,
    record: &Record,
    secret: &Secret,
) -> Result<(), HsmError> {
    let (first, rest) = record.split_at(FIRST);
    for (i, part) in rest.chunks(MAX_OBJECT_DATA_SIZE).enumerate() {
        store.save_key(&object(KmType::Generic, part_id(key_ref, i + 1), &[part]))?;
    }
    let hash = Sha256::digest(record);
    let id = KeyId::sc_hsm(0, key_ref);
    let mut obj = object(KmType::MlDsaChip, id, &[&hash, first]);
    obj.key_flags = key_flags;
    obj.key_domain = policy.domain.unwrap_or(0);
    obj.policy = policy;
    vault::lock(secret, &mut obj).map_err(HsmError::Crypto)?;
    store.save_key(&obj)
}

/// The record of a chip key; `authorize` spends a use for it.
#[inline(never)]
fn load(
    store: &mut dyn KeyStore,
    key_ref: u8,
    secret: &Secret,
    authorize: bool,
    record: &mut Record,
) -> Result<(), u16> {
    let bad = SW_CONDITIONS_NOT_SATISFIED;
    let mut hash = [0u8; HASH];
    {
        let Ok(Some(mut obj)) = store.fetch_key(KeyId::sc_hsm(0, key_ref)) else {
            return Err(bad);
        };
        if obj.key_type != KmType::MlDsaChip {
            return Err(bad);
        }
        if authorize {
            // It saves the key with its new count, so before it is opened.
            authorize_use(store, &mut obj, Some(SIGN))?;
        }
        if vault::unlock(secret, &mut obj).is_err() || obj.private_key.len() != HASH + FIRST {
            return Err(bad);
        }
        hash.copy_from_slice(&obj.private_key[..HASH]);
        record[..FIRST].copy_from_slice(&obj.private_key[HASH..]);
    }
    for (i, part) in record[FIRST..].chunks_mut(MAX_OBJECT_DATA_SIZE).enumerate() {
        match store.fetch_key(part_id(key_ref, i + 1)) {
            Ok(Some(obj)) if obj.private_key.len() == part.len() => {
                part.copy_from_slice(&obj.private_key);
            }
            _ => return Err(bad),
        }
    }
    // Parts of two different keys, after a replacement that was cut short.
    if Sha256::digest(&record[..])[..] != hash {
        return Err(bad);
    }
    Ok(())
}

/// Erase the parts of `key_ref` (its own object is gone, or never came).
/// The first part goes last, as [`sweep`] looks for that one.
pub(crate) fn erase_parts(store: &mut dyn KeyStore, key_ref: u8) -> Result<(), HsmError> {
    (1..=PARTS)
        .rev()
        .try_for_each(|i| store.erase_key(part_id(key_ref, i)))
}

/// Erase parts left by keys that were overwritten or cut short.  The store
/// can't list its keys while a command runs, so it is asked for each.
#[inline(never)]
fn sweep(state: &ScHsmState, store: &mut dyn KeyStore) -> Result<(), HsmError> {
    (0..crate::protocol::sc_hsm::RESERVED_KEY_REF_MIN)
        .filter(|&r| !is_chip_key(state, r))
        .try_for_each(|r| match store.fetch_key(part_id(r, 1))? {
            Some(_) => erase_parts(store, r),
            None => Ok(()),
        })
}

fn sw(e: ChipError) -> u16 {
    match e {
        ChipError::Refused => SW_CONDITIONS_NOT_SATISFIED,
        _ => SW_NO_CHIP,
    }
}

/// Sign in the chip, and let nothing out that does not verify.
#[inline(never)]
fn sign_checked(
    chip: &mut dyn MlDsaSigner,
    record: &Record,
    msg: &[u8],
    sig: &mut [u8; SIG_LEN],
) -> Result<(), u16> {
    let (blob, pk) = record.split_at(BLOB);
    chip.sign(SET, blob, msg, &[], sig).map_err(sw)?;
    if mldsa::verify(CHECK, pk, mldsa::Message::Pure { msg, ctx: &[] }, sig) {
        Ok(())
    } else {
        sig.fill(0);
        Err(SW_NO_CHIP)
    }
}

/// Make a key and see it sign.
#[inline(never)]
fn new_key(record: &mut Record) -> Result<(), u16> {
    w72::with(|chip| {
        let chip = chip.ok_or(SW_NO_CHIP)?;
        let (blob, pk) = record.split_at_mut(BLOB);
        chip.generate(SET, blob, pk).map_err(sw)?;
        let mut sig = [0u8; SIG_LEN];
        sign_checked(
            chip,
            record,
            b"pico2hsm pair-wise consistency test",
            &mut sig,
        )
    })
}

/// GENERATE KEY PAIR with algorithm `DC`, after its checks.  The answer is
/// that of any ML-DSA-87 key.  The person is told that there will be no
/// backup, and has to press for it.
#[inline(never)]
pub(crate) fn generate(
    state: &mut ScHsmState,
    store: &mut dyn KeyStore,
    key_ref: u8,
    key_flags: u8,
    policy: KeyPolicy,
) -> ApduResponse {
    let Some(secret) = state.w72.secret().cloned() else {
        return ApduResponse::err(SW_SECURITY_STATUS);
    };
    let id = KeyId::sc_hsm(0, key_ref).0;
    let others = state
        .key_index
        .iter()
        .filter(|m| m.algo == ALGO && m.key_id != id && m.key_id >> 8 == 0);
    if others.count() >= MAX_CHIP_KEYS {
        return ApduResponse::err(SW_MEMORY_FAILURE);
    }
    if let Err(sw) = warn() {
        return ApduResponse::err(sw);
    }
    let mut record = [0u8; RECORD];
    if let Err(sw) = new_key(&mut record) {
        return ApduResponse::err(sw);
    }
    if sweep(state, store).is_err()
        || save(store, key_ref, key_flags, policy, &record, &secret).is_err()
    {
        if !is_chip_key(state, key_ref) {
            let _ = erase_parts(store, key_ref);
        }
        return ApduResponse::err(SW_MEMORY_FAILURE);
    }
    state.key_index.retain(|m| m.key_id != id);
    let meta = KeyMeta {
        key_id: id,
        key_type: CoreKeyType::MlDsa87 as u8,
        algo: ALGO,
        key_flags,
    };
    if state.key_index.push(meta).is_err() {
        return ApduResponse::err(SW_CONDITIONS_NOT_SATISFIED);
    }
    let mut resp = super::pqc::public_key_header(Kind::Sign(CHECK));
    let _ = resp.data.extend_from_slice(&record[BLOB..]);
    resp
}

/// COMPUTE DIGITAL SIGNATURE with a chip key.
#[inline(never)]
pub(crate) fn sign(
    state: &ScHsmState,
    store: &mut dyn KeyStore,
    key_ref: u8,
    algo: u8,
    message: &[u8],
) -> ApduResponse {
    let Some(secret) = state.w72.secret() else {
        return ApduResponse::err(SW_SECURITY_STATUS);
    };
    if algo != SIGN {
        return ApduResponse::err(SW_CONDITIONS_NOT_SATISFIED);
    }
    let mut record = [0u8; RECORD];
    if let Err(sw) = load(store, key_ref, secret, true, &mut record) {
        return ApduResponse::err(sw);
    }
    let mut resp = ApduResponse::ok(&[]);
    if resp.data.resize(SIG_LEN, 0).is_err() {
        return ApduResponse::err(SW_CONDITIONS_NOT_SATISFIED);
    }
    let done = match <&mut [u8; SIG_LEN]>::try_from(&mut resp.data[..]) {
        Ok(sig) => w72::with(|chip| sign_checked(chip.ok_or(SW_NO_CHIP)?, &record, message, sig)),
        Err(_) => Err(SW_CONDITIONS_NOT_SATISFIED),
    };
    match done {
        Ok(()) => resp,
        Err(sw) => ApduResponse::err(sw),
    }
}

/// EXTRAS 60 for a chip key.  What is stored of it is checked as a whole, so
/// this takes the W72's PIN too.
#[inline(never)]
pub(crate) fn public_key(
    state: &ScHsmState,
    store: &mut dyn KeyStore,
    key_ref: u8,
) -> ApduResponse {
    let Some(secret) = state.w72.secret() else {
        return ApduResponse::err(SW_SECURITY_STATUS);
    };
    let mut record = [0u8; RECORD];
    match load(store, key_ref, secret, false, &mut record) {
        Ok(()) => ApduResponse::ok(&record[BLOB..]),
        Err(sw) => ApduResponse::err(sw),
    }
}

/// "There is no backup of it": in words, and a press.
fn warn() -> Result<(), u16> {
    #[cfg(any(port, test))]
    return crate::presence::require_saying(&crate::port::screen::lines([
        "NEW KEY IN W72",
        "It can NOT be",
        "backed up.",
        "APPROVE: make it",
    ]));
    #[cfg(not(any(port, test)))]
    crate::presence::require()
}

/// EXTRAS 69: P2 = 00 says what the chip reports, `pairing | life cycle |
/// firmware (2)`; P2 = 01 pairs a new chip (SO-PIN, and a press); P2 = 02
/// says how its PIN stands, `switch 7 points at it | a PIN is set | tries
/// left | verified`, and then the number of each key that is in the chip,
/// without asking it.
pub(crate) fn handle_extras(state: &ScHsmState, p2: u8) -> ApduResponse {
    if p2 == 2 {
        let p = &state.w72;
        let mut r = ApduResponse::ok(&[p.chosen() as u8, p.set as u8, p.tries, p.is_open() as u8]);
        // At most MAX_CHIP_KEYS of them.
        (0..=u8::MAX)
            .filter(|&k| is_chip_key(state, k))
            .for_each(|k| {
                let _ = r.data.push(k);
            });
        return r;
    }
    if p2 == 1 {
        if !state.so_pin_verified {
            return ApduResponse::err(SW_SECURITY_STATUS);
        }
        if let Err(sw) = crate::presence::require() {
            return ApduResponse::err(sw);
        }
    } else if p2 != 0 {
        return ApduResponse::err(SW_INCORRECT_P1P2);
    }
    let done = w72::with(|chip| {
        let chip = chip.ok_or(ChipError::Link)?;
        if p2 == 1 {
            chip.pair()?;
        }
        chip.status()
    });
    match done {
        Ok(s) => {
            let [a, b] = s.firmware.to_be_bytes();
            ApduResponse::ok(&[s.pairing as u8, s.lifecycle, a, b])
        }
        Err(e) => ApduResponse::err(sw(e)),
    }
}
