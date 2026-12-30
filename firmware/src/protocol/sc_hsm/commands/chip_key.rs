//! ML-DSA-65 keys that live in the board's W72 (feature `w72`).
//!
//! GENERATE KEY PAIR with 5F29 = `D7` makes one; signing uses P2 = `D5`,
//! like any ML-DSA-65 key.  `D6` (a bare hash) is refused: the enclave
//! signs whole messages only.
//!
//! **Such a key has no backup.**  What is stored here is a blob that only
//! that one W72 opens, so WRAP refuses it, and a dead W72 takes the key
//! with it.  A key is never made elsewhere instead when the chip does not
//! answer.
//!
//! The record (blob and public key, 7,960 bytes) is longer than an object,
//! so it takes four: the key's own, `SHA-256(record) | first part`, and
//! parts 1 to 3 under IDs of their own.  The key's own is written last.

use pico2hsm_core::apdu::{
    ApduResponse, SW_CONDITIONS_NOT_SATISFIED, SW_INCORRECT_P1P2, SW_MEMORY_FAILURE,
};
use pico2hsm_core::error::HsmError;
use pico2hsm_core::key::{AppletId, KeyId, KeyType as CoreKeyType};
use pico2hsm_pqc::mldsa::{self, PK_LEN, SIG_LEN};
use sha2::{Digest, Sha256};

use crate::protocol::sc_hsm::{KeyMeta, ScHsmState};
use crate::secure_chip::{
    vault::OVERHEAD,
    w72::{self, blob_len},
    ChipError, MlDsaSigner, ParameterSet,
};
use crate::security::key_management::{
    AlgorithmId, KeyObject, KeyType as KmType, MAX_OBJECT_DATA_SIZE,
};
use crate::security::key_policy::{authorize_use, KeyPolicy, ALGO_MLDSA65};
use crate::storage::KeyStore;

/// The chip does not answer, or is not the one this device knows.
pub const SW_NO_CHIP: u16 = 0x6F10;

/// Each takes three objects more than the store's key cap counts on.
pub const MAX_CHIP_KEYS: usize = 4;

const SET: ParameterSet = ParameterSet::MlDsa65;
const BLOB: usize = blob_len(SET);
const RECORD: usize = BLOB + PK_LEN;
const HASH: usize = 32;
/// Leaves room for the vault, which encrypts this object but not the parts:
/// without it they are pieces of a blob that no W72 opens.
const FIRST: usize = MAX_OBJECT_DATA_SIZE - HASH - OVERHEAD;
const PARTS: usize = (RECORD - FIRST).div_ceil(MAX_OBJECT_DATA_SIZE);
/// Applet byte of the parts: SC-HSM's store group, but no key or file.
const APPLET_PART: u32 = 0x11;

type Record = [u8; RECORD];

fn part_id(key_ref: u8, part: usize) -> KeyId {
    KeyId(APPLET_PART << 16 | (part as u32) << 8 | u32::from(key_ref))
}

fn algo() -> u8 {
    AlgorithmId::MlDsa65Chip as u8
}

/// Whether `key_ref` is a key of the W72.
pub(crate) fn is_chip_key(state: &ScHsmState, key_ref: u8) -> bool {
    let id = KeyId::sc_hsm(0, key_ref).0;
    state
        .key_index
        .iter()
        .any(|m| m.key_id == id && m.algo == algo())
}

fn object(kind: KmType, id: KeyId, data: &[&[u8]]) -> KeyObject {
    let mut obj = KeyObject::new(kind, id.0, AppletId::ScHsm, AlgorithmId::MlDsa65Chip);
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
    store.save_key(&obj)
}

/// The record of a chip key; `authorize` spends a use.
#[inline(never)]
fn load(
    store: &mut dyn KeyStore,
    key_ref: u8,
    authorize: bool,
    record: &mut Record,
) -> Result<(), u16> {
    let bad = SW_CONDITIONS_NOT_SATISFIED;
    let mut hash = [0u8; HASH];
    {
        let Ok(Some(mut obj)) = store.fetch_key(KeyId::sc_hsm(0, key_ref)) else {
            return Err(bad);
        };
        if obj.key_type != KmType::MlDsaChip || obj.private_key.len() != HASH + FIRST {
            return Err(bad);
        }
        hash.copy_from_slice(&obj.private_key[..HASH]);
        record[..FIRST].copy_from_slice(&obj.private_key[HASH..]);
        if authorize {
            authorize_use(store, &mut obj, Some(ALGO_MLDSA65))?;
        }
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
pub(crate) fn erase_parts(store: &mut dyn KeyStore, key_ref: u8) -> Result<(), HsmError> {
    (1..=PARTS).try_for_each(|i| store.erase_key(part_id(key_ref, i)))
}

/// Erase parts left by keys that were overwritten or cut short.
#[inline(never)]
fn sweep(state: &ScHsmState, store: &mut dyn KeyStore) -> Result<(), HsmError> {
    let mut stale: heapless::Vec<u8, 16> = heapless::Vec::new();
    store.for_each_key(&mut |k| {
        let r = k.proto_ref();
        if k.0 >> 16 == APPLET_PART && !is_chip_key(state, r) && !stale.contains(&r) {
            // Whatever does not fit is found next time.
            let _ = stale.push(r);
        }
    });
    stale.iter().try_for_each(|r| erase_parts(store, *r))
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
    let good = <&[u8; PK_LEN]>::try_from(pk)
        .is_ok_and(|pk| mldsa::verify(pk, mldsa::Message::Pure { msg, ctx: &[] }, sig));
    if good {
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

/// GENERATE KEY PAIR with algorithm `D7`, after its checks.  The answer is
/// that of any ML-DSA-65 key.
#[inline(never)]
pub(crate) fn generate(
    state: &mut ScHsmState,
    store: &mut dyn KeyStore,
    key_ref: u8,
    key_flags: u8,
    policy: KeyPolicy,
) -> ApduResponse {
    let id = KeyId::sc_hsm(0, key_ref).0;
    let others = state
        .key_index
        .iter()
        .filter(|m| m.algo == algo() && m.key_id != id && m.key_id >> 8 == 0);
    if others.count() >= MAX_CHIP_KEYS {
        return ApduResponse::err(SW_MEMORY_FAILURE);
    }
    let mut record = [0u8; RECORD];
    if let Err(sw) = new_key(&mut record) {
        return ApduResponse::err(sw);
    }
    if sweep(state, store).is_err() || save(store, key_ref, key_flags, policy, &record).is_err() {
        if !is_chip_key(state, key_ref) {
            let _ = erase_parts(store, key_ref);
        }
        return ApduResponse::err(SW_MEMORY_FAILURE);
    }
    state.key_index.retain(|m| m.key_id != id);
    let meta = KeyMeta {
        key_id: id,
        key_type: CoreKeyType::MlDsa65 as u8,
        algo: algo(),
        key_flags,
    };
    if state.key_index.push(meta).is_err() {
        return ApduResponse::err(SW_CONDITIONS_NOT_SATISFIED);
    }
    let mut resp = super::pqc::public_key_header();
    let _ = resp.data.extend_from_slice(&record[BLOB..]);
    resp
}

/// COMPUTE DIGITAL SIGNATURE with a chip key.
#[inline(never)]
pub(crate) fn sign(
    store: &mut dyn KeyStore,
    key_ref: u8,
    algo: u8,
    message: &[u8],
) -> ApduResponse {
    if algo != ALGO_MLDSA65 {
        return ApduResponse::err(SW_CONDITIONS_NOT_SATISFIED);
    }
    let mut record = [0u8; RECORD];
    if let Err(sw) = load(store, key_ref, true, &mut record) {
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

/// EXTRAS 60 for a chip key.
#[inline(never)]
pub(crate) fn public_key(store: &mut dyn KeyStore, key_ref: u8) -> ApduResponse {
    let mut record = [0u8; RECORD];
    match load(store, key_ref, false, &mut record) {
        Ok(()) => ApduResponse::ok(&record[BLOB..]),
        Err(sw) => ApduResponse::err(sw),
    }
}

/// EXTRAS 69: P2 = 00 says what the chip reports, `pairing | life cycle |
/// firmware (2)`; P2 = 01 pairs a new chip (SO-PIN, and a press).
pub(crate) fn handle_extras(state: &ScHsmState, p2: u8) -> ApduResponse {
    if p2 == 1 {
        if !state.so_pin_verified {
            return ApduResponse::err(pico2hsm_core::apdu::SW_SECURITY_STATUS);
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
