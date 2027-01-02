//! The W72's own PIN, and the switch that says which chip a PIN is for.
//!
//! DIP switch 7 points the user PIN at the main chip (off) or at the W72
//! (on).  At the W72, VERIFY, CHANGE and RESET of the user PIN (P2 = `81`)
//! work on a second PIN, so PC software needs to know nothing about it:
//!
//! | Switch 7 | The PIN is | It opens |
//! |---|---|---|
//! | off | the box's user PIN | every key but the W72's |
//! | on | the W72's PIN | the W72's keys, and no other |
//!
//! Files and certificates can be written with either.  Moving the switch
//! ends the login.  **The switch protects nothing**: it only says which PIN
//! is asked for.  What protects the keys is that each PIN opens a secret of
//! its own in the secure chip ([`Gate::W72`]), and that the stored W72 keys
//! are encrypted under this one.
//!
//! The security officer sets the W72's PIN (RESET RETRY COUNTER with the
//! switch on), also when it was forgotten: a copy of the secret is kept under
//! the one that the SO-PIN opens.  The secure chip counts wrong PINs, and so
//! does the retry-counter log.  Without a secure chip there is no such PIN,
//! and so no key in the W72.

use pico2hsm_core::apdu::{
    ApduCommand, ApduResponse, SW_AUTH_BLOCKED, SW_CONDITIONS_NOT_SATISFIED, SW_MEMORY_FAILURE,
    SW_SECURITY_STATUS, SW_WRONG_DATA, SW_WRONG_LENGTH,
};
use pico2hsm_core::key::{AppletId, KeyId};
use rand_core::RngCore;

use super::commands::{change_pin, verify::MIN_PIN_LEN};
use super::{FwRng, ScHsmState};
use crate::secure_chip::{
    vault::{self, Check},
    Gate, Secret,
};
use crate::security::key_management::{AlgorithmId, KeyObject, KeyType};
use crate::storage::KeyStore;

/// Applet byte of what belongs to W72 keys and is no key or file itself.  In
/// SC-HSM's store group, so INITIALIZE wipes it.  Bits 15 to 8: 0 for the
/// two below, else a part of a key (`commands/chip_key.rs`).
pub(crate) const APPLET: u32 = AppletId::SigningChip as u32;
/// The W72 PIN's secret, for the security officer (`vault::is_guarded`).
pub(crate) const SECRET: KeyId = KeyId(APPLET << 16);
/// `salt(16) | check value(32)`.
const RECORD: KeyId = KeyId(APPLET << 16 | 1);

/// Session state, and what the W72's PIN needs in RAM.
#[derive(Default)]
pub struct W72Pin {
    /// Where the switch stood at the last command.
    at_w72: bool,
    /// What the W72's PIN opened, while it is verified.
    open: Option<Secret>,
    /// A PIN has been set.
    pub(crate) set: bool,
    pub(crate) tries: u8,
}

/// Which chip the switch points at now: `true` for the W72.
pub fn switch() -> bool {
    #[cfg(test)]
    return tests::SWITCH.with(core::cell::Cell::get);
    #[cfg(all(not(test), port, feature = "w72"))]
    return crate::port::panel::switches().is_some_and(|s| s.pin_to_w72);
    #[cfg(all(not(test), not(all(port, feature = "w72"))))]
    false
}

impl W72Pin {
    /// Whether the user PIN is the W72's at the moment.
    pub fn chosen(&self) -> bool {
        self.at_w72
    }

    pub fn is_open(&self) -> bool {
        self.open.is_some()
    }

    pub(crate) fn secret(&self) -> Option<&Secret> {
        self.open.as_ref()
    }

    pub fn lock(&mut self) {
        self.open = None;
    }

    #[cfg(test)]
    pub(crate) fn open_for_test(&mut self) {
        self.open = Some(Secret::new([0x72; 32]));
    }
}

impl ScHsmState {
    /// Look at the switch; if it was moved, the login with either PIN ends.
    pub(crate) fn follow_switch(&mut self) {
        let now = switch();
        if now != self.w72.at_w72 {
            self.w72.at_w72 = now;
            self.w72.lock();
            self.pin_verified = false;
            self.session_pin = None;
            self.op_buf.invalidate();
        }
    }

    /// Somebody is logged in, with whichever PIN.
    pub fn logged_in(&self) -> bool {
        self.pin_verified || self.so_pin_verified || self.w72.is_open()
    }

    /// Whether the PIN for the chip that holds `key_ref` is verified.
    pub(crate) fn may_use(&self, key_ref: u8) -> bool {
        #[cfg(feature = "w72")]
        if super::commands::chip_key::is_chip_key(self, key_ref) {
            return self.w72.is_open();
        }
        let _ = key_ref;
        self.pin_verified
    }
}

fn record(store: &mut dyn KeyStore) -> Result<Option<([u8; 16], [u8; 32])>, u16> {
    let Some(obj) = store.fetch_key(RECORD).map_err(|_| SW_MEMORY_FAILURE)? else {
        return Ok(None);
    };
    let (salt, check) = obj
        .private_key
        .split_first_chunk()
        .ok_or(SW_MEMORY_FAILURE)?;
    let check = check.try_into().map_err(|_| SW_MEMORY_FAILURE)?;
    Ok(Some((*salt, check)))
}

fn save(store: &mut dyn KeyStore, id: KeyId, data: &[&[u8]]) -> Result<(), u16> {
    let mut obj = KeyObject::new(KeyType::Generic, id.0, AppletId::ScHsm, AlgorithmId::AesGcm);
    for d in data {
        let _ = obj.private_key.extend_from_slice(d);
    }
    store.save_key(&obj).map_err(|_| SW_MEMORY_FAILURE)
}

/// At start: whether there is a PIN.
pub(super) fn load(state: &mut ScHsmState, store: &mut dyn KeyStore) {
    state.w72.set = matches!(record(store), Ok(Some(_)));
}

/// The secret, if `pin` is right.  The caller has spent a try on flash.
fn check(state: &mut ScHsmState, store: &mut dyn KeyStore, pin: &[u8]) -> Result<Secret, u16> {
    state.w72.lock();
    if !state.w72.set {
        return Err(SW_SECURITY_STATUS);
    }
    if state.w72.tries == 0 {
        return Err(SW_AUTH_BLOCKED);
    }
    let (salt, stored) = record(store)?.ok_or(SW_SECURITY_STATUS)?;
    match vault::check_pin(Gate::W72, pin, &salt, &stored) {
        Check::Right(Some(secret)) => {
            state.w72.tries = state.pin_limit;
            Ok(secret)
        }
        Check::Wrong(left) => Err(vault::refuse(&mut state.w72.tries, left)),
        Check::Right(None) | Check::Stale | Check::NoAnswer => Err(vault::SW_CHIP),
    }
}

fn answer(r: Result<(), u16>) -> ApduResponse {
    match r {
        Ok(()) => ApduResponse::ok(&[]),
        Err(sw) => ApduResponse::err(sw),
    }
}

/// VERIFY.
pub(super) fn verify(
    state: &mut ScHsmState,
    store: &mut dyn KeyStore,
    cmd: &ApduCommand<'_>,
) -> ApduResponse {
    answer(match cmd.data {
        [] if !state.w72.set => Err(SW_SECURITY_STATUS),
        [] if state.w72.tries == 0 => Err(SW_AUTH_BLOCKED),
        [] => Err(0x63C0 | u16::from(state.w72.tries & 0x0F)),
        pin if !(MIN_PIN_LEN..=16).contains(&pin.len()) => Err(SW_WRONG_LENGTH),
        pin => check(state, store, pin).map(|s| state.w72.open = Some(s)),
    })
}

/// CHANGE REFERENCE DATA.
pub(super) fn change(
    state: &mut ScHsmState,
    store: &mut dyn KeyStore,
    cmd: &ApduCommand<'_>,
) -> ApduResponse {
    let mut run = || {
        let (old, new) = change_pin::split_pins(cmd)?;
        if !(MIN_PIN_LEN..=16).contains(&new.len()) {
            return Err(SW_WRONG_LENGTH);
        }
        let secret = check(state, store, old)?;
        // The salt stays, so nothing on flash depends on the PIN.
        let (salt, _) = record(store)?.ok_or(SW_MEMORY_FAILURE)?;
        vault::seal(Gate::W72, new, &salt, state.pin_limit, &secret)
    };
    answer(run())
}

/// RESET RETRY COUNTER: the security officer sets the PIN, the first or a
/// new one.  The keys stay.
pub(super) fn reset(
    state: &mut ScHsmState,
    store: &mut dyn KeyStore,
    cmd: &ApduCommand<'_>,
) -> ApduResponse {
    let mut run = || {
        if !state.so_pin_verified {
            return Err(SW_SECURITY_STATUS);
        }
        match cmd.p1 {
            0x02 => {}
            // Only a PIN starts the secure chip's count afresh.
            0x00 => return Err(SW_CONDITIONS_NOT_SATISFIED),
            _ => return Err(SW_WRONG_DATA),
        }
        let new = cmd.data;
        if !(MIN_PIN_LEN..=16).contains(&new.len()) {
            return Err(SW_WRONG_LENGTH);
        }
        if state.vault.secret.is_none() {
            return Err(SW_CONDITIONS_NOT_SATISFIED);
        }
        state.w72.lock();
        let mut secret = Secret::default();
        match store.fetch_key(SECRET).map_err(|_| SW_MEMORY_FAILURE)? {
            Some(obj) if obj.private_key.len() == secret.len() => {
                secret.copy_from_slice(&obj.private_key)
            }
            Some(_) => return Err(SW_MEMORY_FAILURE),
            None => {
                FwRng.fill_bytes(&mut secret[..]);
                save(store, SECRET, &[&secret[..]])?;
            }
        }
        // Flash first: a cut leaves a PIN that can be set again, and never
        // one that the chip holds and flash knows nothing of.
        let salt = match record(store)? {
            Some((salt, _)) => salt,
            None => vault::new_salt(),
        };
        let check = vault::check_value(&secret, Gate::W72, &salt);
        save(store, RECORD, &[&salt, &check])?;
        vault::seal(Gate::W72, new, &salt, state.pin_limit, &secret)?;
        state.w72.set = true;
        state.w72.tries = state.pin_limit;
        super::ScHsm::sync_counters(state, store).map_err(|_| SW_MEMORY_FAILURE)
    };
    answer(run())
}

#[cfg(test)]
pub(crate) mod tests {
    use core::cell::Cell;
    extern crate std;
    std::thread_local! {
        /// Where this test's switch 7 stands.
        pub(crate) static SWITCH: Cell<bool> = const { Cell::new(false) };
    }
}
