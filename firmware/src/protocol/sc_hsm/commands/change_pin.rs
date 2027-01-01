//! CHANGE REFERENCE DATA command handler (INS = 0x24).
//!
//! Changes the User PIN or SO-PIN. The command data field contains the
//! old PIN followed by the new PIN. Uses BER-TLV tags 0x80 (old) and 0x81
//! (new), or can be provided as concatenated old||new with Lc = len_old + len_new
//! when P1=0x00.
//!
//! Requires the current PIN to be correct before accepting the new PIN.
//! PIN length constraints: minimum 6 bytes, maximum 16 bytes.

use pico2hsm_core::apdu::{
    ApduCommand, ApduResponse, SW_AUTH_BLOCKED, SW_OK, SW_SECURITY_STATUS, SW_WRONG_DATA,
    SW_WRONG_LENGTH,
};

use super::verify::{P2_SO_PIN, P2_USER_PIN};
use crate::protocol::sc_hsm::ScHsmState;
use crate::secure_chip::{
    vault::{self, Check},
    Gate,
};
use crate::security::pin::PinState;

/// INS byte for CHANGE REFERENCE DATA.
pub const INS_CHANGE_PIN: u8 = 0x24;

fn find_tlv(data: &[u8], tag: u8) -> Option<&[u8]> {
    let mut i = 0;
    while i + 1 < data.len() {
        let t = data[i];
        i += 1;
        let len = data[i] as usize;
        i += 1;
        if i + len > data.len() {
            return None;
        }
        if t == tag {
            return Some(&data[i..i + len]);
        }
        i += len;
    }
    None
}

/// Split CHANGE REFERENCE DATA into (old, new) PIN, or the SW to return.
///
/// P1=0x01: TLV (0x80 old, 0x81 new).  P1=0x00: old||new split at the
/// midpoint.
pub fn split_pins<'a>(cmd: &ApduCommand<'a>) -> Result<(&'a [u8], &'a [u8]), u16> {
    match cmd.p1 {
        0x01 => {
            let old = find_tlv(cmd.data, 0x80).ok_or(SW_WRONG_DATA)?;
            let new = find_tlv(cmd.data, 0x81).ok_or(SW_WRONG_DATA)?;
            Ok((old, new))
        }
        0x00 => {
            let half = cmd.data.len() / 2;
            if half == 0 {
                return Err(SW_WRONG_DATA);
            }
            Ok((&cmd.data[..half], &cmd.data[half..]))
        }
        _ => Err(SW_WRONG_DATA),
    }
}

/// Whether the handler would compare the old PIN (i.e. the APDU is well
/// formed); only such attempts spend a retry.
pub fn compares_credential(cmd: &ApduCommand<'_>) -> bool {
    matches!(split_pins(cmd), Ok((old, new))
        if !old.is_empty() && (super::verify::MIN_PIN_LEN..=16).contains(&new.len()))
}

/// Handle a CHANGE REFERENCE DATA APDU command.
pub fn handle(state: &mut ScHsmState, cmd: &ApduCommand<'_>) -> ApduResponse {
    // P1=0x00: old||new concatenated (no TLV)
    // P1=0x01: TLV-encoded
    // P2 selects which PIN reference

    let (old_pin, new_pin) = match split_pins(cmd) {
        Ok(pins) => pins,
        Err(sw) => return ApduResponse::err(sw),
    };

    if new_pin.len() < super::verify::MIN_PIN_LEN || new_pin.len() > 16 {
        return ApduResponse::err(SW_WRONG_LENGTH);
    }

    match cmd.p2 {
        P2_USER_PIN => {
            if state.pin_retry_count == 0 {
                return ApduResponse::err(SW_AUTH_BLOCKED);
            }
            let stored = match &state.user_pin_hash {
                Some(h) => *h,
                None => return ApduResponse::err(SW_SECURITY_STATUS),
            };
            let secret = match vault::check_pin(Gate::User, old_pin, &state.user_pin_salt, &stored)
            {
                Check::Right(secret) => secret,
                Check::Wrong(left) => {
                    state.pin_verified = false;
                    return ApduResponse::err(vault::refuse(&mut state.pin_retry_count, left));
                }
                Check::Stale | Check::NoAnswer => {
                    state.pin_verified = false;
                    return ApduResponse::err(vault::SW_CHIP);
                }
            };
            match secret {
                // The chip swaps the PIN in one step; flash holds nothing
                // that depends on it.
                Some(secret) => {
                    if let Err(sw) = vault::seal(
                        Gate::User,
                        new_pin,
                        &state.user_pin_salt,
                        state.pin_limit,
                        &secret,
                    ) {
                        return ApduResponse::err(sw);
                    }
                }
                None => {
                    let salt = vault::new_salt();
                    state.user_pin_salt = salt;
                    state.user_pin_hash = Some(vault::hash_without_chip(new_pin, &salt));
                }
            }
            state.pin_retry_count = state.pin_limit;
            state.pin_verified = false; // require re-verify after change
            state.session_pin = None; // stood in for the old PIN
            ApduResponse::ok(&[])
        }

        P2_SO_PIN => {
            if state.so_pin_retry_count == 0 {
                return ApduResponse::err(SW_AUTH_BLOCKED);
            }
            let stored = match &state.so_pin_hash {
                Some(h) => *h,
                None => return ApduResponse::err(SW_SECURITY_STATUS),
            };
            let secret =
                match vault::check_pin(Gate::SecurityOfficer, old_pin, &state.so_pin_salt, &stored)
                {
                    Check::Right(secret) => secret,
                    Check::Wrong(left) => {
                        state.so_pin_verified = false;
                        return ApduResponse::err(vault::refuse(
                            &mut state.so_pin_retry_count,
                            left,
                        ));
                    }
                    Check::Stale | Check::NoAnswer => {
                        state.so_pin_verified = false;
                        return ApduResponse::err(vault::SW_CHIP);
                    }
                };
            match secret {
                // The chip swaps the PIN in one step; flash holds nothing
                // that depends on it.
                Some(secret) => {
                    if let Err(sw) = vault::seal(
                        Gate::SecurityOfficer,
                        new_pin,
                        &state.so_pin_salt,
                        5,
                        &secret,
                    ) {
                        return ApduResponse::err(sw);
                    }
                }
                None => {
                    let salt = vault::new_salt();
                    state.so_pin_salt = salt;
                    state.so_pin_hash = Some(vault::hash_without_chip(new_pin, &salt));
                }
            }
            state.so_pin_retry_count = 5;
            state.so_pin_verified = false;
            state.session_pin = None; // stood in for the old PIN
            ApduResponse::ok(&[])
        }

        _ => ApduResponse::err(SW_WRONG_DATA),
    }
}
