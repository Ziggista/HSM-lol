//! ML-DSA-65 keys and the threshold split of the DKEK (feature `mldsa`).
//!
//! An ML-DSA key is stored as its 32-byte seed only; the public key and
//! the expanded private key are computed when needed.  GENERATE KEY PAIR
//! (5F29 = `D5`), COMPUTE DIGITAL SIGNATURE (P2 = `D5` / `D6`), WRAP,
//! UNWRAP and DELETE work on these keys; this module adds the EXTRAS
//! (INS 54) sub-commands
//!
//! | P1 | P2 | Data | Auth | |
//! |----|----|------|------|-|
//! | `60` | key ref | - | user PIN | public key (1952 bytes) |
//! | `61` | `00` | T, N | SO-PIN | start a new T-of-N DKEK |
//! | `62` | share 1..=N | holder's key | SO-PIN | the share, once, sealed for that key |
//! | `62` | share 1..=N | - | SO-PIN | the share in clear (56 bytes), once |
//! | `68` | `00` | - | SO-PIN | restore: a new key for shares sent to this device |
//! | `63` | `01` | sealed share | SO-PIN | restore: `[shares still missing]` |
//! | `63` | `00` | share in clear | SO-PIN | the same |
//!
//! Keys and sealed shares are described in `security/share_box.rs`.  With
//! `approved-mode` a share never leaves or enters in clear.
//!
//! `61` makes a random DKEK that takes effect only when the last share has
//! been issued, so a ceremony that is cut short leaves no DKEK that nobody
//! can restore.  Neither `61` nor `63` ever replaces a DKEK.

use pico2hsm_core::apdu::{
    ApduCommand, ApduResponse, SW_CONDITIONS_NOT_SATISFIED, SW_FILE_NOT_FOUND, SW_INCORRECT_P1P2,
    SW_MEMORY_FAILURE, SW_SECURITY_STATUS, SW_WRONG_DATA, SW_WRONG_LENGTH,
};
use pico2hsm_core::key::{AppletId, KeyId, KeyType as CoreKeyType};
use pico2hsm_pqc::{mldsa, shamir};
use rand_core::RngCore;
use sha2::{Digest, Sha256};
use zeroize::Zeroizing;

use crate::protocol::sc_hsm::{FwRng, KeyMeta, ScHsmState};
use crate::security::key_management::{AlgorithmId, KeyObject, KeyType as KmType};
use crate::security::key_policy::{authorize_use, KeyPolicy, ALGO_MLDSA65, ALGO_MLDSA65_EXTMU};
use crate::security::share_box::{self, RestoreKey};
use crate::storage::KeyStore;

/// EXTRAS P1 values handled here.
pub const P1_PUBLIC_KEY: u8 = 0x60;
pub const P1_SPLIT_START: u8 = 0x61;
pub const P1_SPLIT_ISSUE: u8 = 0x62;
pub const P1_SPLIT_RESTORE: u8 = 0x63;
pub const P1_RESTORE_KEY: u8 = 0x68;

const PLAIN_SHARES: bool = !cfg!(feature = "approved-mode");

/// A T-of-N DKEK whose shares are being issued.
pub struct Ceremony {
    dealer: shamir::Dealer,
    dkek: Zeroizing<[u8; 32]>,
    /// SHA-256 of the holders' keys used so far.
    holders: heapless::Vec<[u8; 32], { shamir::MAX_SHARES as usize }>,
}

/// Generate an ML-DSA-65 key in `key_ref` (GENERATE KEY PAIR, after its
/// checks) and answer `7F49 { 06 OID, 86 public key }`.
#[inline(never)]
pub(crate) fn generate(
    state: &mut ScHsmState,
    store: &mut dyn KeyStore,
    key_ref: u8,
    key_flags: u8,
    policy: KeyPolicy,
) -> ApduResponse {
    let mut seed = Zeroizing::new([0u8; mldsa::SEED_LEN]);
    FwRng.fill_bytes(&mut seed[..]);

    let mut resp = public_key_header();
    let pk_at = resp.data.len();
    if !append_public_key(&seed, &mut resp) {
        return ApduResponse::err(SW_CONDITIONS_NOT_SATISFIED);
    }
    if !pair_works(&seed, &resp.data[pk_at..]) {
        crate::crypto::selftest::fail(crate::crypto::selftest::Test::KeyPair);
        return ApduResponse::err(crate::crypto::selftest::SW_ERROR_STATE);
    }

    let id = KeyId::sc_hsm(0, key_ref).0;
    {
        let mut obj = KeyObject::new(KmType::MlDsa, id, AppletId::ScHsm, AlgorithmId::MlDsa65);
        obj.key_flags = key_flags;
        obj.key_domain = policy.domain.unwrap_or(0);
        obj.policy = policy;
        let _ = obj.private_key.extend_from_slice(&seed[..]);
        if store.save_key(&obj).is_err() {
            return ApduResponse::err(SW_MEMORY_FAILURE);
        }
    }
    state.key_index.retain(|m| m.key_id != id);
    let meta = KeyMeta {
        key_id: id,
        key_type: CoreKeyType::MlDsa65 as u8,
        algo: ALGO_MLDSA65,
        key_flags,
    };
    if state.key_index.push(meta).is_err() {
        return ApduResponse::err(SW_CONDITIONS_NOT_SATISFIED);
    }
    resp
}

/// `7F49 82 LLLL | 06 09 OID | 86 82 07A0`; the public key goes behind it.
pub(super) fn public_key_header() -> ApduResponse {
    let inner = 2 + mldsa::OID.len() + 4 + mldsa::PK_LEN;
    let mut resp = ApduResponse::ok(&[0x7F, 0x49, 0x82, (inner >> 8) as u8, inner as u8]);
    let _ = resp.data.extend_from_slice(&[0x06, mldsa::OID.len() as u8]);
    let _ = resp.data.extend_from_slice(mldsa::OID);
    let _ =
        resp.data
            .extend_from_slice(&[0x86, 0x82, (mldsa::PK_LEN >> 8) as u8, mldsa::PK_LEN as u8]);
    resp
}

/// Pair-wise consistency test of a new key: sign, then verify.
#[inline(never)]
fn pair_works(seed: &[u8; mldsa::SEED_LEN], pk: &[u8]) -> bool {
    let message = mldsa::Message::Pure {
        msg: b"pico2hsm pair-wise consistency test",
        ctx: &[],
    };
    let mut rnd = Zeroizing::new([0u8; mldsa::RND_LEN]);
    FwRng.fill_bytes(&mut rnd[..]);
    let mut sig = [0u8; mldsa::SIG_LEN];
    crate::WATCHDOG_HEARTBEAT.fetch_add(1, core::sync::atomic::Ordering::Relaxed);
    let Ok(pk) = pk.try_into() else {
        return false;
    };
    mldsa::sign(seed, message, &rnd, &mut sig).is_ok() && mldsa::verify(pk, message, &sig)
}

/// Append the public key of `seed`, computed in place.
#[inline(never)]
fn append_public_key(seed: &[u8; mldsa::SEED_LEN], resp: &mut ApduResponse) -> bool {
    let at = resp.data.len();
    if resp.data.resize(at + mldsa::PK_LEN, 0).is_err() {
        return false;
    }
    let Ok(pk) = <&mut [u8; mldsa::PK_LEN]>::try_from(&mut resp.data[at..]) else {
        return false;
    };
    mldsa::public_key(seed, pk).is_ok()
}

/// The seed of ML-DSA key `key_ref`; `authorize` spends a use for that
/// algorithm.
#[inline(never)]
fn load_seed(
    state: &ScHsmState,
    store: &mut dyn KeyStore,
    key_ref: u8,
    authorize: Option<u8>,
) -> Result<Zeroizing<[u8; mldsa::SEED_LEN]>, u16> {
    let id = KeyId::sc_hsm(0, key_ref);
    if !state.key_index.iter().any(|m| m.key_id == id.0) {
        return Err(SW_FILE_NOT_FOUND);
    }
    let Ok(Some(mut obj)) = store.fetch_key(id) else {
        return Err(SW_CONDITIONS_NOT_SATISFIED);
    };
    if obj.key_type != KmType::MlDsa || obj.private_key.len() != mldsa::SEED_LEN {
        return Err(SW_CONDITIONS_NOT_SATISFIED);
    }
    let mut seed = Zeroizing::new([0u8; mldsa::SEED_LEN]);
    seed.copy_from_slice(&obj.private_key);
    if let Some(algo) = authorize {
        // With only a hash the device can't tell what it signs, so the key
        // must have been made for it: D6 in its algorithm list (tag 91).
        if algo == ALGO_MLDSA65_EXTMU && !obj.policy.algorithms.contains(&algo) {
            return Err(SW_CONDITIONS_NOT_SATISFIED);
        }
        authorize_use(store, &mut obj, Some(algo))?;
    }
    Ok(seed)
}

/// COMPUTE DIGITAL SIGNATURE with P2 = `D5` (the data is the message,
/// empty context) or `D6` (the data is µ, 64 bytes).  Hedged: fresh random
/// input for every signature.  The caller checked the PIN.
#[inline(never)]
pub(crate) fn sign(
    state: &ScHsmState,
    store: &mut dyn KeyStore,
    key_ref: u8,
    algo: u8,
    data: &[u8],
) -> ApduResponse {
    #[cfg(feature = "w72")]
    if super::chip_key::is_chip_key(state, key_ref) {
        return super::chip_key::sign(store, key_ref, algo, data);
    }
    let message = if algo == ALGO_MLDSA65_EXTMU {
        match data.try_into() {
            Ok(mu) => mldsa::Message::ExternalMu(mu),
            Err(_) => return ApduResponse::err(SW_WRONG_LENGTH),
        }
    } else {
        mldsa::Message::Pure {
            msg: data,
            ctx: &[],
        }
    };
    let seed = match load_seed(state, store, key_ref, Some(algo)) {
        Ok(s) => s,
        Err(sw) => return ApduResponse::err(sw),
    };
    let mut rnd = Zeroizing::new([0u8; mldsa::RND_LEN]);
    FwRng.fill_bytes(&mut rnd[..]);

    let mut resp = ApduResponse::ok(&[]);
    if resp.data.resize(mldsa::SIG_LEN, 0).is_err() {
        return ApduResponse::err(SW_CONDITIONS_NOT_SATISFIED);
    }
    let signed = match <&mut [u8; mldsa::SIG_LEN]>::try_from(&mut resp.data[..]) {
        Ok(sig) => mldsa::sign(&seed, message, &rnd, sig).is_ok(),
        Err(_) => false,
    };
    if signed {
        resp
    } else {
        ApduResponse::err(SW_CONDITIONS_NOT_SATISFIED)
    }
}

/// The EXTRAS sub-commands `60`–`63` and `68`.
pub(crate) fn handle_extras(
    state: &mut ScHsmState,
    store: &mut dyn KeyStore,
    cmd: &ApduCommand<'_>,
) -> ApduResponse {
    let allowed = if cmd.p1 == P1_PUBLIC_KEY {
        state.pin_verified
    } else {
        state.so_pin_verified
    };
    if !allowed {
        return ApduResponse::err(SW_SECURITY_STATUS);
    }
    match cmd.p1 {
        #[cfg(feature = "w72")]
        P1_PUBLIC_KEY if super::chip_key::is_chip_key(state, cmd.p2) => {
            super::chip_key::public_key(store, cmd.p2)
        }
        P1_PUBLIC_KEY => match load_seed(state, store, cmd.p2, None) {
            Ok(seed) => {
                let mut resp = ApduResponse::ok(&[]);
                if append_public_key(&seed, &mut resp) {
                    resp
                } else {
                    ApduResponse::err(SW_CONDITIONS_NOT_SATISFIED)
                }
            }
            Err(sw) => ApduResponse::err(sw),
        },
        P1_SPLIT_START => split_start(state, cmd),
        P1_SPLIT_ISSUE => split_issue(state, cmd),
        P1_SPLIT_RESTORE => split_restore(state, cmd),
        P1_RESTORE_KEY if cmd.p2 == 0 => restore_key(state),
        _ => ApduResponse::err(SW_INCORRECT_P1P2),
    }
}

/// Whether the device may take on a DKEK by split: none is set, and no
/// XOR shares (KEY DOMAIN) have been imported towards one.
fn may_set_dkek(state: &ScHsmState) -> bool {
    !state.dkek.is_ready() && state.dkek.shares_received() == 0
}

fn split_start(state: &mut ScHsmState, cmd: &ApduCommand<'_>) -> ApduResponse {
    state.dkek_ceremony = None;
    state.dkek_collector.reset();
    if !may_set_dkek(state) {
        return ApduResponse::err(SW_CONDITIONS_NOT_SATISFIED);
    }
    let &[threshold, shares] = cmd.data else {
        return ApduResponse::err(SW_WRONG_LENGTH);
    };
    if let Err(sw) = crate::presence::require() {
        return ApduResponse::err(sw);
    }
    let mut dkek = Zeroizing::new([0u8; 32]);
    FwRng.fill_bytes(&mut dkek[..]);
    match shamir::Dealer::new(&dkek, threshold, shares, &mut |b| FwRng.fill_bytes(b)) {
        Ok(dealer) => {
            state.dkek_ceremony = Some(Ceremony {
                dealer,
                dkek,
                holders: heapless::Vec::new(),
            });
            ApduResponse::ok(&[])
        }
        Err(_) => ApduResponse::err(SW_WRONG_DATA),
    }
}

fn split_issue(state: &mut ScHsmState, cmd: &ApduCommand<'_>) -> ApduResponse {
    if !may_set_dkek(state) {
        state.dkek_ceremony = None;
        return ApduResponse::err(SW_CONDITIONS_NOT_SATISFIED);
    }
    let Some(c) = state.dkek_ceremony.as_mut() else {
        return ApduResponse::err(SW_CONDITIONS_NOT_SATISFIED);
    };
    // Everything that can be wrong with the holder's key is found before the
    // share is used up.
    let holder = if cmd.data.is_empty() {
        if !PLAIN_SHARES {
            return ApduResponse::err(SW_CONDITIONS_NOT_SATISFIED);
        }
        None
    } else {
        let Ok(to) = share_box::recipient(cmd.data) else {
            return ApduResponse::err(SW_WRONG_DATA);
        };
        // One holder with two shares would need one person fewer.
        let print: [u8; 32] = Sha256::digest(cmd.data).into();
        if c.holders.contains(&print) {
            return ApduResponse::err(SW_CONDITIONS_NOT_SATISFIED);
        }
        Some((to, print))
    };
    let share = match c.dealer.issue(cmd.p2) {
        Ok(s) => s,
        Err(shamir::Error::AlreadyIssued) => return ApduResponse::err(SW_CONDITIONS_NOT_SATISFIED),
        Err(_) => return ApduResponse::err(SW_INCORRECT_P1P2),
    };
    let mut resp = ApduResponse::ok(&[]);
    let written = match holder {
        None => resp.data.extend_from_slice(&share[..]).is_ok(),
        Some((to, print)) => {
            c.holders.push(print).is_ok()
                && resp.data.resize(share_box::SEALED_LEN, 0).is_ok()
                && <&mut [u8; share_box::SEALED_LEN]>::try_from(&mut resp.data[..])
                    .is_ok_and(|out| share_box::seal(&to, &share, &mut FwRng, out).is_ok())
        }
    };
    if !written {
        // This share is lost, so the split can't be completed.
        state.dkek_ceremony = None;
        return ApduResponse::err(SW_CONDITIONS_NOT_SATISFIED);
    }
    if c.dealer.finished() {
        // The caller (`persist_dkek_change`) stores the DKEK, and answers
        // 6581 instead of this share if it can't.
        state.dkek.set_dkek_direct(&c.dkek);
        state.dkek_ceremony = None;
    }
    resp
}

/// Make the key that shares are sealed for on their way to this device.  A
/// new one replaces the last, and forgets the shares given so far.
fn restore_key(state: &mut ScHsmState) -> ApduResponse {
    state.clear_dkek_split();
    if !may_set_dkek(state) {
        return ApduResponse::err(SW_CONDITIONS_NOT_SATISFIED);
    }
    match RestoreKey::new(&mut FwRng) {
        Ok(key) => {
            let resp = ApduResponse::ok(key.public());
            state.restore_key = Some(key);
            resp
        }
        Err(_) => ApduResponse::err(SW_CONDITIONS_NOT_SATISFIED),
    }
}

fn split_restore(state: &mut ScHsmState, cmd: &ApduCommand<'_>) -> ApduResponse {
    state.dkek_ceremony = None;
    if !may_set_dkek(state) {
        state.clear_dkek_split();
        return ApduResponse::err(SW_CONDITIONS_NOT_SATISFIED);
    }
    let opened;
    let share = match (cmd.p2, &state.restore_key) {
        (0, _) if PLAIN_SHARES => cmd.data,
        (0, _) | (1, None) => return ApduResponse::err(SW_CONDITIONS_NOT_SATISFIED),
        (1, Some(key)) => match key.open(cmd.data) {
            Ok(s) => {
                opened = s;
                &opened[..]
            }
            Err(_) => return ApduResponse::err(SW_WRONG_DATA),
        },
        _ => return ApduResponse::err(SW_INCORRECT_P1P2),
    };
    match state.dkek_collector.add(share) {
        Ok(shamir::Progress::Missing(n)) => ApduResponse::ok(&[n]),
        Ok(shamir::Progress::Done(dkek)) => {
            state.dkek.set_dkek_direct(&dkek);
            state.restore_key = None;
            ApduResponse::ok(&[0])
        }
        Err(shamir::Error::WrongSet | shamir::Error::Duplicate) => {
            ApduResponse::err(SW_CONDITIONS_NOT_SATISFIED)
        }
        Err(_) => ApduResponse::err(SW_WRONG_DATA),
    }
}
