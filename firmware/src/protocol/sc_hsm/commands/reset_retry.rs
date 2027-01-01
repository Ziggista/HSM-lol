//! RESET RETRY COUNTER command handler (INS = 0x2C).
//!
//! Resets the User PIN retry counter after a lockout. Two variants:
//! - P1=0x00: Reset using PUK (deblocking key) in the command data
//! - P1=0x02: Reset and set new PIN (PUK + new PIN in command data)
//!
//! Requires SO-PIN or PUK authentication.

use pico2hsm_core::apdu::{
    ApduCommand, ApduResponse, SW_CONDITIONS_NOT_SATISFIED, SW_INS_NOT_SUPPORTED, SW_OK,
    SW_SECURITY_STATUS, SW_WRONG_DATA, SW_WRONG_LENGTH,
};

use crate::protocol::sc_hsm::ScHsmState;
use crate::secure_chip::{vault, Gate};
use crate::security::pin::PinState;

/// INS byte for RESET RETRY COUNTER.
pub const INS_RESET_RETRY: u8 = 0x2C;

/// Handle a RESET RETRY COUNTER APDU command with flash persistence.
pub fn handle_with_store(
    state: &mut ScHsmState,
    store: &mut dyn crate::storage::KeyStore,
    cmd: &ApduCommand<'_>,
) -> ApduResponse {
    let before = (state.user_pin_salt, state.user_pin_hash);
    let resp = handle(state, cmd);
    if resp.sw == pico2hsm_core::apdu::SW_OK
        && crate::protocol::sc_hsm::ScHsm::save_pin_to_store(state, store).is_err()
    {
        // Keep RAM what flash holds: no new PIN that a reboot would
        // silently undo, and the counters as the log has them.
        (state.user_pin_salt, state.user_pin_hash) = before;
        crate::protocol::sc_hsm::ScHsm::reload_counters(state, store);
        return ApduResponse::err(pico2hsm_core::apdu::SW_MEMORY_FAILURE);
    }
    resp
}

/// Handle a RESET RETRY COUNTER APDU command.
pub fn handle(state: &mut ScHsmState, cmd: &ApduCommand<'_>) -> ApduResponse {
    // Requires SO-PIN verified or equivalent authority
    if !state.so_pin_verified {
        return ApduResponse::err(SW_SECURITY_STATUS);
    }

    match cmd.p1 {
        // The chip counts for the PIN it holds, and only that PIN or a new
        // one starts the count afresh.
        0x00 if state.chip_bound() => ApduResponse::err(SW_CONDITIONS_NOT_SATISFIED),

        // P1=0x00: reset counter only (no new PIN)
        0x00 => {
            state.pin_retry_count = state.pin_limit;
            state.pin_verified = false;
            state.session_pin = None; // stood in for the old PIN
            ApduResponse::ok(&[])
        }

        // P1=0x02: reset counter and set new PIN from data
        0x02 => {
            let new_pin = cmd.data;
            if new_pin.len() < super::verify::MIN_PIN_LEN || new_pin.len() > 16 {
                return ApduResponse::err(SW_WRONG_LENGTH);
            }
            // With a chip the salt stays: a cut between the chip and flash
            // must leave a PIN that works.
            let salt = match state.chip_bound() {
                true => state.user_pin_salt,
                false => vault::new_salt(),
            };
            let hash = if state.chip_bound() {
                let Some(secret) = &state.vault.secret else {
                    return ApduResponse::err(SW_SECURITY_STATUS);
                };
                if let Err(sw) = vault::seal(Gate::User, new_pin, &salt, state.pin_limit, secret) {
                    return ApduResponse::err(sw);
                }
                vault::check_value(secret, Gate::User, &salt)
            } else {
                vault::hash_without_chip(new_pin, &salt)
            };
            state.user_pin_salt = salt;
            state.user_pin_hash = Some(hash);
            state.pin_retry_count = state.pin_limit;
            state.pin_verified = false;
            state.session_pin = None; // stood in for the old PIN
            ApduResponse::ok(&[])
        }

        _ => ApduResponse::err(SW_WRONG_DATA),
    }
}
