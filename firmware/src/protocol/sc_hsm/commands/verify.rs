//! VERIFY command handler (INS = 0x20).
//!
//! Verifies the User PIN (P2 = 0x81) or SO-PIN (P2 = 0x88). On success,
//! opens a PIN-authenticated session. On failure, decrements the retry
//! counter. When the retry counter reaches zero, the PIN is blocked
//! and further VERIFY attempts return SW=0x6983 (AUTH BLOCKED).
//!
//! VERIFY with empty data field returns the remaining retry count in SW2
//! (SW = 0x63CX where X = remaining retries).

use subtle::ConstantTimeEq;

use pico2hsm_core::apdu::{
    ApduCommand, ApduResponse, SW_AUTH_BLOCKED, SW_CONDITIONS_NOT_SATISFIED, SW_OK,
    SW_SECURITY_STATUS, SW_WRONG_DATA, SW_WRONG_LENGTH,
};

use crate::protocol::sc_hsm::ScHsmState;
use crate::secure_chip::{
    vault::{self, Check},
    Gate,
};

/// INS byte for VERIFY.
pub const INS_VERIFY: u8 = 0x20;

/// Minimum User PIN length (matches INITIALIZE).  4-digit PINs fall to
/// exhaustive search too quickly even with persisted retry counters.
pub const MIN_PIN_LEN: usize = 6;

/// P2 value for User PIN.
pub const P2_USER_PIN: u8 = 0x81;

/// P2 value for SO-PIN (Security Officer PIN).
pub const P2_SO_PIN: u8 = 0x88;

/// P2 value for one-time session PIN.
pub const P2_SESSION_PIN: u8 = 0x82;

/// Build a retry-count status word: 0x63C0 | remaining.
fn sw_retry(remaining: u8) -> u16 {
    0x63C0 | (remaining as u16 & 0x0F)
}

/// Handle a VERIFY APDU command.
pub fn handle(state: &mut ScHsmState, cmd: &ApduCommand<'_>) -> ApduResponse {
    if cmd.p1 != 0x00 {
        return ApduResponse::err(SW_WRONG_DATA);
    }

    match cmd.p2 {
        P2_USER_PIN => {
            // Empty data = query retry count
            if cmd.data.is_empty() {
                if state.pin_retry_count == 0 {
                    return ApduResponse::err(SW_AUTH_BLOCKED);
                }
                return ApduResponse::err(sw_retry(state.pin_retry_count));
            }

            let pin = cmd.data;
            if pin.len() < MIN_PIN_LEN || pin.len() > 16 {
                return ApduResponse::err(SW_WRONG_LENGTH);
            }

            // If blocked
            if state.pin_retry_count == 0 {
                return ApduResponse::err(SW_AUTH_BLOCKED);
            }

            let stored = match &state.user_pin_hash {
                Some(h) => *h,
                None => return ApduResponse::err(SW_SECURITY_STATUS),
            };

            match vault::check_pin(Gate::User, pin, &state.user_pin_salt, &stored) {
                Check::Right(secret) => {
                    state.vault.secret = secret;
                    state.pin_verified = true;
                    state.pin_retry_count = state.pin_limit;
                    ApduResponse::ok(&[])
                }
                Check::Wrong(left) => {
                    state.pin_verified = false;
                    ApduResponse::err(vault::refuse(&mut state.pin_retry_count, left))
                }
                Check::Stale | Check::NoAnswer => {
                    state.pin_verified = false;
                    ApduResponse::err(vault::SW_CHIP)
                }
            }
        }

        P2_SO_PIN => {
            // Empty data = query retry count
            if cmd.data.is_empty() {
                if state.so_pin_retry_count == 0 {
                    return ApduResponse::err(SW_AUTH_BLOCKED);
                }
                return ApduResponse::err(sw_retry(state.so_pin_retry_count));
            }

            let pin = cmd.data;
            if pin.len() < 6 || pin.len() > 16 {
                return ApduResponse::err(SW_WRONG_LENGTH);
            }

            if state.so_pin_retry_count == 0 {
                return ApduResponse::err(SW_AUTH_BLOCKED);
            }

            let stored = match &state.so_pin_hash {
                Some(h) => *h,
                None => return ApduResponse::err(SW_SECURITY_STATUS),
            };

            match vault::check_pin(Gate::SecurityOfficer, pin, &state.so_pin_salt, &stored) {
                Check::Right(secret) => {
                    state.vault.secret = secret;
                    state.so_pin_verified = true;
                    state.so_pin_retry_count = 5;
                    ApduResponse::ok(&[])
                }
                Check::Wrong(left) => {
                    state.so_pin_verified = false;
                    ApduResponse::err(vault::refuse(&mut state.so_pin_retry_count, left))
                }
                Check::Stale | Check::NoAnswer => {
                    state.so_pin_verified = false;
                    ApduResponse::err(vault::SW_CHIP)
                }
            }
        }

        P2_SESSION_PIN => {
            // It stands in for the box's user PIN, not for the W72's.
            if state.w72.chosen() {
                return ApduResponse::err(SW_CONDITIONS_NOT_SATISFIED);
            }
            // Session PIN must be exactly 8 bytes
            if cmd.data.len() != 8 {
                return ApduResponse::err(SW_WRONG_LENGTH);
            }

            // Retrieve and clear the stored session PIN (always clear to prevent replay)
            let stored = state.session_pin.take();
            let pin = match stored {
                Some(p) => p,
                None => return ApduResponse::err(SW_CONDITIONS_NOT_SATISFIED),
            };
            // It stands in for the user PIN: not while that is blocked or unset.
            if state.pin_retry_count == 0 || state.user_pin_hash.is_none() {
                return ApduResponse::err(SW_AUTH_BLOCKED);
            }

            // Constant-time comparison against the 8-byte candidate
            if pin.ct_eq(cmd.data).into() {
                state.pin_verified = true;
                ApduResponse::ok(&[])
            } else {
                ApduResponse::err(SW_SECURITY_STATUS)
            }
        }

        _ => {
            // Unknown PIN reference (e.g. P2=0x85, device key reference used by
            // sc_pkcs15emu_sc_hsm_init for a status query).  Return
            // "referenced data not found" (SW=0x6A88) so OpenSC maps this to
            // SC_ERROR_DATA_OBJECT_NOT_FOUND and skips the PIN gracefully,
            // rather than SW_WRONG_DATA (0x6A80) which maps to -1205 and
            // causes sc_pkcs15emu_sc_hsm_add_prkd to abort with a fatal error.
            ApduResponse::err(0x6A88)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::protocol::sc_hsm::ScHsmState;
    use pico2hsm_core::apdu::{
        SW_CONDITIONS_NOT_SATISFIED, SW_OK, SW_SECURITY_STATUS, SW_WRONG_LENGTH,
    };

    /// Build a VERIFY APDU with P2=0x82 and a given data payload.
    fn make_session_verify(data: &[u8]) -> heapless::Vec<u8, 32> {
        // CLA INS P1 P2 Lc data...
        let mut apdu: heapless::Vec<u8, 32> = heapless::Vec::new();
        let _ = apdu.extend_from_slice(&[0x00, INS_VERIFY, 0x00, P2_SESSION_PIN]);
        if !data.is_empty() {
            let _ = apdu.push(data.len() as u8);
            let _ = apdu.extend_from_slice(data);
        }
        apdu
    }

    #[test]
    fn session_pin_refused_while_user_pin_blocked() {
        let mut state = ScHsmState::new();
        let stored = [0x01; 8];
        state.session_pin = Some(stored);
        state.user_pin_hash = Some([1; 32]);
        state.pin_retry_count = 0;
        let apdu = make_session_verify(&stored);
        let cmd = ApduCommand::parse(&apdu).unwrap();
        assert_eq!(handle(&mut state, &cmd).sw, SW_AUTH_BLOCKED);
        assert!(!state.pin_verified);
    }

    #[test]
    fn test_session_pin_verify_no_pin_stored() {
        let mut state = ScHsmState::new();
        // session_pin is None
        let apdu = make_session_verify(&[0x01, 0x02, 0x03, 0x04, 0x05, 0x06, 0x07, 0x08]);
        let cmd = ApduCommand::parse(&apdu).unwrap();
        let resp = handle(&mut state, &cmd);
        let sw = resp.sw;
        assert_eq!(sw, SW_CONDITIONS_NOT_SATISFIED);
    }

    #[test]
    fn test_session_pin_verify_wrong_bytes() {
        let mut state = ScHsmState::new();
        let stored = [0xAA, 0xBB, 0xCC, 0xDD, 0xEE, 0xFF, 0x11, 0x22];
        state.session_pin = Some(stored);
        state.user_pin_hash = Some([1; 32]);
        state.pin_retry_count = 3;

        let wrong = [0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00];
        let apdu = make_session_verify(&wrong);
        let cmd = ApduCommand::parse(&apdu).unwrap();
        let resp = handle(&mut state, &cmd);
        let sw = resp.sw;
        assert_eq!(sw, SW_SECURITY_STATUS);
        // Pin must be cleared even on failure (no replay)
        assert!(state.session_pin.is_none());
    }

    #[test]
    fn test_session_pin_verify_correct() {
        let mut state = ScHsmState::new();
        let stored = [0x01, 0x02, 0x03, 0x04, 0x05, 0x06, 0x07, 0x08];
        state.session_pin = Some(stored);
        state.user_pin_hash = Some([1; 32]);
        state.pin_retry_count = 3;

        let apdu = make_session_verify(&stored);
        let cmd = ApduCommand::parse(&apdu).unwrap();
        let resp = handle(&mut state, &cmd);
        let sw = resp.sw;
        assert_eq!(sw, SW_OK);
        assert!(state.pin_verified);
        // Pin must be cleared after use
        assert!(state.session_pin.is_none());
    }

    #[test]
    fn test_session_pin_verify_wrong_length() {
        let mut state = ScHsmState::new();
        state.session_pin = Some([0xAA; 8]);

        // Send only 4 bytes (too short)
        let apdu = make_session_verify(&[0x01, 0x02, 0x03, 0x04]);
        let cmd = ApduCommand::parse(&apdu).unwrap();
        let resp = handle(&mut state, &cmd);
        let sw = resp.sw;
        assert_eq!(sw, SW_WRONG_LENGTH);
    }
}
