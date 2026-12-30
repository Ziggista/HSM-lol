//! The boot keys: who may sign firmware for this board (EXTRAS 67).
//!
//! The fuses hold the SHA-256 of two secp256k1 public keys, the owner's
//! working key (slot 0) and spare (slot 1); provisioning closes slots 2 and
//! 3 for good.  An owner whose working key leaks signs the firmware with
//! the spare, installs it, and then retires the working key here.  The other
//! ways to do that need BOOTSEL's fuse access, which a finished board has
//! closed.
//!
//! Retiring needs the `retire-boot-key` feature; builds for test boards, whose
//! one key has no spare, leave it out.  It writes BOOT_FLAGS1 on fuse page 1,
//! which must stay writable to Secure code (docs/PROVISIONING.md, stage 10).
//!
//! Retiring cannot be undone, and retiring the wrong key would leave a board
//! that never starts again, so [`may_retire`] wants proof that the other key
//! works: the firmware running now, under secure boot, was signed with it.

use sha2::{Digest, Sha256};

/// Key slots in use; the other two are closed at provisioning.
pub const SLOTS: usize = 2;
/// Version, flags, valid, invalid, running slot, rollback version, and the
/// two fingerprints.
pub const REPORT_LEN: usize = 6 + 32 * SLOTS;
const NONE: u8 = 0xFF;

/// What the fuses and the flash say.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct State {
    pub secure_boot: bool,
    /// BOOT_FLAGS0.SECURE_PARTITION_TABLE: the flash layout must be signed
    /// too.  Provisioning leaves it off.
    pub signed_table: bool,
    /// BOOT_FLAGS1: a bit per slot.
    pub valid: u8,
    pub invalid: u8,
    pub fingerprints: [[u8; 32]; SLOTS],
    /// Fingerprints of the keys that signed the firmware and the layout.
    pub image: Option<[u8; 32]>,
    pub table: Option<[u8; 32]>,
}

impl State {
    fn usable(&self, slot: usize) -> bool {
        (self.valid & !self.invalid) >> slot & 1 == 1
    }

    /// The usable slot with this fingerprint.
    fn slot_of(&self, key: Option<[u8; 32]>) -> Option<usize> {
        let key = key?;
        (0..SLOTS).find(|&s| self.usable(s) && self.fingerprints[s] == key)
    }

    pub fn report(&self) -> [u8; REPORT_LEN] {
        let mut out = [0; REPORT_LEN];
        out[0] = 1;
        out[1] = u8::from(self.secure_boot) | u8::from(self.signed_table) << 1;
        out[2] = self.valid;
        out[3] = self.invalid;
        out[4] = self.slot_of(self.image).map_or(NONE, |s| s as u8);
        out[5] = crate::image_version::ROLLBACK as u8;
        for (o, f) in out[6..].chunks_exact_mut(32).zip(&self.fingerprints) {
            o.copy_from_slice(f);
        }
        out
    }
}

/// Whether `slot`, named by its fingerprint too, may be retired.
pub fn may_retire(state: &State, slot: usize, fingerprint: &[u8]) -> bool {
    let other = |key| state.slot_of(key).is_some_and(|s| s != slot);
    slot < SLOTS
        && state.valid >> slot & 1 == 1
        && fingerprint == state.fingerprints[slot]
        && state.secure_boot
        && other(state.image)
        && (!state.signed_table || other(state.table))
}

/// Fingerprint of the key in the last signature of a block loop, whose first
/// block is at word 0; `read` gives a word of the image.
/// (RP2350 datasheet 5.9; `picotool seal` adds the block with the signature.)
pub fn signer(read: impl Fn(u32) -> Option<u32>) -> Option<[u8; 32]> {
    const START: u32 = 0xFFFF_DED3;
    const END: u32 = 0xAB12_3579;
    const LAST: u8 = 0xFF;
    const SIGNATURE: u8 = 0x09;
    const SECP256K1: u32 = 1;
    let mut found = None;
    let mut at = 0u32;
    for _ in 0..4 {
        if read(at)? != START {
            return None;
        }
        let mut item = at + 1;
        loop {
            let header = read(item)?;
            let kind = header as u8;
            // Items with bit 7 set have a two-byte size.
            let size = header >> 8 & if kind & 0x80 != 0 { 0xFFFF } else { 0xFF };
            if kind == LAST {
                if size != item - at - 1 {
                    return None;
                }
                break;
            }
            if size == 0 || item - at > 0x180 {
                return None;
            }
            if kind == SIGNATURE && header >> 24 == SECP256K1 && size == 33 {
                let mut h = Sha256::new();
                for i in 1..=16 {
                    h.update(read(item + i)?.to_le_bytes());
                }
                found = Some(h.finalize().into());
            }
            item += size;
        }
        if read(item + 2)? != END {
            return None;
        }
        at = at.checked_add_signed(read(item + 1)? as i32 / 4)?;
        if at == 0 {
            return found;
        }
    }
    None
}

#[cfg(target_arch = "arm")]
mod device {
    use super::*;
    use embassy_rp::otp::{read_ecc_word, read_raw_word, write_raw_word};

    const BOOT_FLAGS0: usize = 0x48;
    const BOOT_FLAGS1: usize = 0x4B;
    const BOOTKEY0: usize = 0x80;
    const SECURE_PARTITION_TABLE: u32 = 1 << 9;
    const KEY_INVALID: u32 = 1 << 8;

    /// Boot flags have three copies; the bootrom takes the majority.
    fn majority(row: usize) -> Option<u32> {
        let [a, b, c] = [0, 1, 2].map(|i| read_raw_word(row + i));
        let (a, b, c) = (a.ok()?, b.ok()?, c.ok()?);
        Some(a & b | b & c | a & c)
    }

    pub fn state() -> Option<State> {
        let flags = majority(BOOT_FLAGS1)?;
        let mut fingerprints = [[0; 32]; SLOTS];
        for (s, f) in fingerprints.iter_mut().enumerate() {
            for (i, b) in f.chunks_exact_mut(2).enumerate() {
                b.copy_from_slice(&read_ecc_word(BOOTKEY0 + 16 * s + i).ok()?.to_le_bytes());
            }
        }
        let slot_words = crate::storage::flash_layout::FIRMWARE_END / 4;
        Some(State {
            secure_boot: crate::security::boot::is_secure_boot_enabled(),
            signed_table: majority(BOOT_FLAGS0)? & SECURE_PARTITION_TABLE != 0,
            valid: flags as u8 & 0xF,
            invalid: (flags >> 8) as u8 & 0xF,
            fingerprints,
            image: signer(|w| {
                // SAFETY: the running image's slot is mapped here.
                (w < slot_words)
                    .then(|| unsafe { (0x1000_0000 as *const u32).add(w as usize).read_volatile() })
            }),
            table: signer(|w| {
                let mut word = [0; 4];
                (w < crate::storage::flash_layout::SECTOR / 4).then(|| {
                    crate::storage::flash_chip::xip_read(w * 4, &mut word);
                    u32::from_le_bytes(word)
                })
            }),
        })
    }

    /// Burn KEY_INVALID for `slot`.  Safe to repeat after a power cut.
    pub fn retire(slot: usize, fingerprint: &[u8]) -> Result<State, Refused> {
        let state = state().ok_or(Refused::Fuses)?;
        if !may_retire(&state, slot, fingerprint) {
            return Err(Refused::NotNow);
        }
        for row in BOOT_FLAGS1..BOOT_FLAGS1 + 3 {
            let now = read_raw_word(row).map_err(|_| Refused::Fuses)?;
            write_raw_word(row, now | KEY_INVALID << slot).map_err(|_| Refused::Fuses)?;
        }
        self::state()
            .filter(|s| s.invalid >> slot & 1 == 1)
            .ok_or(Refused::Fuses)
    }
}

pub enum Refused {
    /// [`may_retire`] said no.
    NotNow,
    /// The fuses could not be read or written.
    Fuses,
}

#[cfg(target_arch = "arm")]
pub use device::{retire, state};

/// Host builds have no fuses.
#[cfg(not(target_arch = "arm"))]
pub fn state() -> Option<State> {
    None
}
#[cfg(not(target_arch = "arm"))]
pub fn retire(_slot: usize, _fingerprint: &[u8]) -> Result<State, Refused> {
    Err(Refused::Fuses)
}

#[cfg(test)]
mod tests {
    use super::*;
    extern crate std;
    use std::vec::Vec;

    const A: [u8; 32] = [0xA; 32];
    const B: [u8; 32] = [0xB; 32];
    const GOOD: State = State {
        secure_boot: true,
        signed_table: false,
        valid: 0b0011,
        invalid: 0b1100,
        fingerprints: [A, B],
        image: Some(B),
        table: Some(A),
    };

    #[test]
    fn only_a_proven_spare_lets_the_other_key_go() {
        assert!(may_retire(&GOOD, 0, &A));
        // Again, to finish after a power cut.
        assert!(may_retire(
            &State {
                invalid: 0b1101,
                ..GOOD
            },
            0,
            &A
        ));
        // Not the key the firmware runs on, a wrong name, or a closed slot.
        assert!(!may_retire(&GOOD, 1, &B));
        assert!(!may_retire(&GOOD, 0, &B));
        assert!(!may_retire(&GOOD, 0, &[]));
        assert!(!may_retire(&GOOD, 2, &A));
        for bad in [
            State {
                secure_boot: false,
                ..GOOD
            },
            State {
                image: Some(A),
                ..GOOD
            },
            State {
                image: None,
                ..GOOD
            },
            State {
                image: Some([1; 32]),
                ..GOOD
            },
            // The other key is itself retired, or was never made valid.
            State {
                invalid: 0b1110,
                ..GOOD
            },
            State {
                valid: 0b0001,
                ..GOOD
            },
            // The layout must be signed, and only the leaving key signed it.
            State {
                signed_table: true,
                ..GOOD
            },
        ] {
            assert!(!may_retire(&bad, 0, &A), "{bad:?}");
        }
        assert!(may_retire(
            &State {
                signed_table: true,
                table: Some(B),
                ..GOOD
            },
            0,
            &A
        ));
    }

    #[test]
    fn report() {
        let r = GOOD.report();
        assert_eq!(r[..5], [1, 1, 3, 12, 1]);
        assert_eq!((&r[6..38], &r[38..]), (&A[..], &B[..]));
        assert_eq!(
            State {
                image: None,
                ..GOOD
            }
            .report()[4],
            NONE
        );
    }

    /// A block loop as `picotool seal` leaves it: the first block points to
    /// a second one with the signature, which points back.
    fn image() -> Vec<u32> {
        let mut w = std::vec![0u32; 64];
        w[..7].copy_from_slice(&[
            0xFFFF_DED3,
            0x1021_0142,
            0x0000_01FF,
            40 * 4,
            0xAB12_3579,
            0,
            0,
        ]);
        let mut b = std::vec![0xFFFF_DED3, 0x1021_0142, 0x0100_2109];
        b.extend(1..=16u32);
        b.extend([0; 16]);
        b.extend([
            (b.len() as u32 - 1) << 8 | 0xFF,
            (-160i32) as u32,
            0xAB12_3579,
        ]);
        w.truncate(40);
        w.extend(b);
        w
    }

    #[test]
    fn finds_the_key_that_signed() {
        let w = image();
        let get = |v: &Vec<u32>| signer(|i| v.get(i as usize).copied());
        let key: Vec<u8> = (1..=16u32).flat_map(u32::to_le_bytes).collect();
        assert_eq!(get(&w), Some(Sha256::digest(key).into()));
        for at in [0, 2, 4, 40, w.len() - 3, w.len() - 1] {
            let mut bad = w.clone();
            bad[at] ^= 0x100;
            assert_eq!(get(&bad), None, "{at}");
        }
        let mut unsigned = w.clone();
        unsigned[3] = 0;
        assert_eq!(get(&unsigned), None);
        assert_eq!(signer(|_| Some(0xFFFF_FFFF)), None);
        // A sealed image, if one is at hand.
        if let Ok(path) = std::env::var("SEALED_IMAGE") {
            let bytes = std::fs::read(path).unwrap();
            let words: Vec<u32> = bytes
                .chunks_exact(4)
                .map(|c| u32::from_le_bytes(c.try_into().unwrap()))
                .collect();
            let f: std::string::String = get(&words)
                .unwrap()
                .iter()
                .map(|b| std::format!("{b:02x}"))
                .collect();
            assert_eq!(f, std::env::var("SEALED_KEY").unwrap());
        }
    }
}
