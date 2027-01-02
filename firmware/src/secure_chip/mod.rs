//! The one interface between the firmware and a secure chip.
//!
//! A backend (SE052F, a TPM 2.0, an MCX W72) implements [`SecureChip`], and
//! [`MlDsaSigner`] if it can sign.  Nothing outside a backend knows its bus,
//! commands, object numbers or sessions.
//!
//! What every backend must keep to:
//!
//! - **The link is encrypted and authenticated** before a secret crosses it.
//! - **An attempt is counted before its result is known**, inside the chip,
//!   so cutting the power never gives a free one.
//! - **[`ChipError::Link`] means unknown**, not refused: the attempt may have
//!   been counted.  It is never taken for a wrong PIN or for a missing chip.
//! - Calls block.  They run on core1, while core0 serves USB and asks the PC
//!   for more time, as it does for RSA key generation.  A backend that waits
//!   polls its chip and calls [`busy`] about once a second; after 30 seconds
//!   without it the device takes core1 for stuck and restarts.
//!
//! [`contract`] in the tests checks what can be checked from outside; run it
//! on each backend.

use zeroize::Zeroizing;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ChipError {
    /// Wrong PIN key; this many attempts are left (never 0).
    Wrong(u8),
    /// No attempts left.
    Blocked,
    /// Nothing is set up there.
    Empty,
    /// It can't be done: not by this chip, or not with these values.
    Refused,
    /// No answer, or a bad one.  The outcome is unknown.
    Link,
}

/// Which PIN guards a [`SecureChip::seal`]ed secret.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum Gate {
    User = 0,
    SecurityOfficer = 1,
    /// The W72's own PIN (`sc_hsm::w72_pin`).
    W72 = 2,
}

impl Gate {
    /// Those that this build uses.
    pub const ALL: &[Self] = if cfg!(feature = "w72") {
        &[Self::User, Self::SecurityOfficer, Self::W72]
    } else {
        &[Self::User, Self::SecurityOfficer]
    };
}

pub const GATES: usize = 3;
/// What the chip compares: derived from the PIN, never the PIN itself.
pub const PIN_KEY_LEN: usize = 16;
pub type PinKey = Zeroizing<[u8; PIN_KEY_LEN]>;
pub type Secret = Zeroizing<[u8; 32]>;

/// The newest state of a key store outside the main chip, as the secure chip
/// vouches for it (`storage::vouched`).
#[derive(Clone, PartialEq, Eq)]
pub struct State {
    /// Goes up by one with every change.
    pub number: u32,
    /// Stands for everything the state consists of.
    pub root: [u8; 32],
    /// Goes into every key that the store is encrypted with.
    pub key: Secret,
}

/// Never the key.
impl core::fmt::Debug for State {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        write!(f, "State {}", self.number)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum Kind {
    Se052f = 1,
    Tpm2 = 2,
    McxW72 = 3,
    /// Host tests.
    Mock = 0xFF,
}

/// See [`SecureChip::room`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Room {
    /// PIN objects made so far.  They stay for the life of the chip.
    pub used: u16,
    /// Bytes free for more.
    pub free: u32,
}

pub trait SecureChip {
    fn kind(&self) -> Kind;

    /// Whether the link uses keys that only this board has.
    fn is_ours(&self) -> bool {
        true
    }

    /// Give a new chip this board's link keys, if this build may.  Called
    /// by INITIALIZE.
    fn make_ours(&mut self) -> Result<(), ChipError> {
        Ok(())
    }

    /// How much of the chip is used up, if it can say.
    fn room(&mut self) -> Result<Option<Room>, ChipError> {
        Ok(None)
    }

    /// Fill `out` from the chip's generator.  The caller mixes it into its
    /// own; it never replaces the RP2350's noise source.
    fn random(&mut self, out: &mut [u8]) -> Result<(), ChipError>;

    /// Store `secret` behind `pin`, with `attempts` wrong tries in a row
    /// allowed.  Replaces what the gate held and its count.
    fn seal(
        &mut self,
        gate: Gate,
        pin: &[u8; PIN_KEY_LEN],
        attempts: u8,
        secret: &[u8; 32],
    ) -> Result<(), ChipError>;

    /// The secret, if `pin` is right; that also restores the count.
    fn open(&mut self, gate: Gate, pin: &[u8; PIN_KEY_LEN]) -> Result<Secret, ChipError>;

    /// Delete the gate's secret, whatever its count.
    fn erase(&mut self, gate: Gate) -> Result<(), ChipError>;

    /// A counter that only goes up, over the life of the chip.
    fn counter(&mut self) -> Result<u32, ChipError>;

    /// Raise the counter to `to`; [`ChipError::Refused`] if it is higher.
    fn raise_counter(&mut self, to: u32) -> Result<(), ChipError>;

    /// The newest state it was told; [`ChipError::Empty`]: none yet.
    fn state(&mut self) -> Result<State, ChipError> {
        Err(ChipError::Refused)
    }

    /// Make `next` the newest state, in one step: a power cut leaves the one
    /// before or this one.  Its number is above the last.  An error means
    /// unknown: ask [`state`](Self::state).
    fn commit_state(&mut self, next: &State) -> Result<(), ChipError> {
        let _ = next;
        Err(ChipError::Refused)
    }

    /// Overwrite a store key that is no longer the newest state's.
    fn forget_old_key(&mut self) -> Result<(), ChipError> {
        Ok(())
    }

    /// Overwrite every store key: no copy of the store opens after this.
    /// The state keeps its number, and its root and key are zero.
    fn forget_store_keys(&mut self) -> Result<(), ChipError> {
        Ok(())
    }

    /// The firmware that runs has version `mine`; [`ChipError::Refused`] if
    /// a newer one has run with this chip before.
    fn check_version(&mut self, mine: u32) -> Result<(), ChipError> {
        let _ = mine;
        Err(ChipError::Refused)
    }

    /// The ML-DSA side of the chip, if it has one.
    fn signer(&mut self) -> Option<&mut dyn MlDsaSigner> {
        None
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum ParameterSet {
    MlDsa44 = 44,
    MlDsa65 = 65,
    MlDsa87 = 87,
}

impl ParameterSet {
    pub const fn public_key_len(self) -> usize {
        match self {
            Self::MlDsa44 => 1312,
            Self::MlDsa65 => 1952,
            Self::MlDsa87 => 2592,
        }
    }

    pub const fn signature_len(self) -> usize {
        match self {
            Self::MlDsa44 => 2420,
            Self::MlDsa65 => 3309,
            Self::MlDsa87 => 4627,
        }
    }
}

/// ML-DSA (FIPS 204) inside the chip.
///
/// A key is a **blob** that the caller stores: for a chip that keeps keys
/// outside, wrapped under a key of its own, the wrapped key; for one that
/// keeps them inside, a handle.  Either way it is useless to another chip,
/// so **such a key has no backup** and the caller must say so to its user.
///
/// The key store holds at most `MAX_OBJECT_DATA_SIZE` (2,400) bytes in one
/// object, and a response 4,084: a longer blob takes several objects, and an
/// ML-DSA-87 signature (4,627) more than one response.
pub trait MlDsaSigner {
    fn supports(&self, set: ParameterSet) -> bool;

    /// Longest blob [`generate`](Self::generate) makes.
    fn max_blob_len(&self) -> usize;

    /// Make a key.  `public_key` is exactly `set.public_key_len()` long.
    /// Returns the length of the blob.
    fn generate(
        &mut self,
        set: ParameterSet,
        blob: &mut [u8],
        public_key: &mut [u8],
    ) -> Result<usize, ChipError>;

    /// Sign `message` (pure ML-DSA, `context` up to 255 bytes).  `signature` is exactly
    /// `set.signature_len()` long.  The caller has checked the PIN and the
    /// APPROVE button, and checks the signature before it lets it out.
    fn sign(
        &mut self,
        set: ParameterSet,
        blob: &[u8],
        message: &[u8],
        context: &[u8],
        signature: &mut [u8],
    ) -> Result<(), ChipError>;
}

/// Tell the watchdog that a long call is still at work.
pub fn busy() {
    crate::WATCHDOG_HEARTBEAT.fetch_add(1, core::sync::atomic::Ordering::Relaxed);
}

/// How the device stands with its secure chip.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum Mode {
    /// No chip answers and none was ever used: PINs and keys rest on the
    /// main chip alone, and the device says so.
    Reduced = 0,
    /// A chip answers but holds nothing for this device yet.
    Unused = 1,
    /// The chip guards the PINs and part of the storage key.
    Protected = 2,
    /// The device was set up with a chip that does not answer now.  Its keys
    /// can't be opened; it must not carry on as if it were `Reduced`.
    Missing = 3,
}

/// `set_up`: whether the key store was made with a chip.
pub const fn mode(answers: bool, set_up: bool) -> Mode {
    match (answers, set_up) {
        (false, false) => Mode::Reduced,
        (true, false) => Mode::Unused,
        (true, true) => Mode::Protected,
        (false, true) => Mode::Missing,
    }
}

pub mod se05x;
pub mod vault;
#[cfg(feature = "w72")]
pub mod w72;

#[cfg(test)]
pub(crate) mod mock;

#[cfg(all(test, feature = "secure-chip", feature = "mldsa"))]
pub(crate) mod vault_tests;

#[cfg(test)]
pub(crate) mod contract {
    use super::*;

    const P: [u8; PIN_KEY_LEN] = [1; PIN_KEY_LEN];
    const Q: [u8; PIN_KEY_LEN] = [2; PIN_KEY_LEN];

    /// What any backend has to do.  `chip` holds nothing yet; `restart`
    /// cuts its power.
    pub(crate) fn check<C: SecureChip>(chip: &mut C, mut restart: impl FnMut(&mut C)) {
        let (mut a, mut b) = ([0u8; 32], [0u8; 32]);
        chip.random(&mut a).unwrap();
        chip.random(&mut b).unwrap();
        assert_ne!(a, b);

        let (user, so) = (Gate::User, Gate::SecurityOfficer);
        assert_eq!(chip.open(user, &P).unwrap_err(), ChipError::Empty);
        chip.seal(user, &P, 3, &[7; 32]).unwrap();
        chip.seal(so, &Q, 5, &[8; 32]).unwrap();
        assert_eq!(*chip.open(user, &P).unwrap(), [7; 32]);
        assert_eq!(*chip.open(so, &Q).unwrap(), [8; 32]);

        // Each gate counts for itself, across restarts.
        assert_eq!(chip.open(user, &Q).unwrap_err(), ChipError::Wrong(2));
        restart(chip);
        assert_eq!(chip.open(user, &Q).unwrap_err(), ChipError::Wrong(1));
        // The right PIN restores the count.
        assert_eq!(*chip.open(user, &P).unwrap(), [7; 32]);
        for left in [2, 1] {
            assert_eq!(chip.open(user, &Q).unwrap_err(), ChipError::Wrong(left));
        }
        assert_eq!(chip.open(user, &Q).unwrap_err(), ChipError::Blocked);
        restart(chip);
        // Blocked is blocked, for the right PIN too.
        assert_eq!(chip.open(user, &P).unwrap_err(), ChipError::Blocked);
        assert_eq!(*chip.open(so, &Q).unwrap(), [8; 32]);

        // A new seal starts afresh; erase works on a blocked gate.
        chip.seal(user, &Q, 1, &[9; 32]).unwrap();
        assert_eq!(*chip.open(user, &Q).unwrap(), [9; 32]);
        assert_eq!(chip.open(user, &P).unwrap_err(), ChipError::Blocked);
        chip.erase(user).unwrap();
        assert_eq!(chip.open(user, &Q).unwrap_err(), ChipError::Empty);
        assert_eq!(chip.seal(user, &P, 0, &[0; 32]), Err(ChipError::Refused));

        let start = chip.counter().unwrap();
        chip.raise_counter(start + 5).unwrap();
        restart(chip);
        assert_eq!(chip.counter().unwrap(), start + 5);
        chip.raise_counter(start + 5).unwrap();
        assert_eq!(chip.raise_counter(start + 4), Err(ChipError::Refused));

        if let Some(s) = chip.signer() {
            signer(s);
        }
    }

    pub(crate) fn signer(s: &mut dyn MlDsaSigner) {
        use pico2hsm_pqc::mldsa::{verify, Message, Set, MAX_PK_LEN, MAX_SIG_LEN};
        // The firmware can't check 44: it would need vectors of its own.
        for (set, check) in [
            (ParameterSet::MlDsa65, Set::MlDsa65),
            (ParameterSet::MlDsa87, Set::MlDsa87),
        ] {
            if !s.supports(set) {
                continue;
            }
            let mut blob = [0u8; 8192];
            let blob = &mut blob[..s.max_blob_len()];
            let (mut pk, mut sig) = ([0u8; MAX_PK_LEN], [0u8; MAX_SIG_LEN]);
            let (pk, sig) = (&mut pk[..check.pk_len()], &mut sig[..check.sig_len()]);
            let n = s.generate(set, blob, pk).unwrap();
            s.sign(set, &blob[..n], b"abc", b"ctx", sig).unwrap();
            let m = Message::Pure {
                msg: b"abc",
                ctx: b"ctx",
            };
            assert!(verify(check, pk, m, sig));
            // A changed blob signs nothing that this key's certificate covers.
            blob[n / 2] ^= 1;
            if s.sign(set, &blob[..n], b"abc", b"ctx", sig).is_ok() {
                assert!(!verify(check, pk, m, sig));
            }
        }
    }

    #[test]
    fn the_mock_keeps_the_contract() {
        check(&mut mock::Mock::default(), |_| {});
    }

    #[test]
    fn a_missing_chip_is_not_reduced_mode() {
        assert_eq!(mode(false, false), Mode::Reduced);
        assert_eq!(mode(false, true), Mode::Missing);
        assert_eq!(mode(true, true), Mode::Protected);
    }
}
