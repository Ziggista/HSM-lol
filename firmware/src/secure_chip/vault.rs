//! What the firmware does with the secure chip: the SC-HSM PINs, and a
//! storage secret that only the right PIN brings out.
//!
//! INITIALIZE makes a random **storage secret** and seals it in the chip
//! twice, behind the user PIN and behind the SO-PIN.  From then on:
//!
//! - The chip compares the PIN and counts the attempts.  Flash holds no
//!   hash of a PIN, only a check value of the storage secret, so a copy of
//!   the flash and of the fuses gives nothing to try PINs against.
//! - SC-HSM private keys and the DKEK are encrypted under that secret
//!   ([`Guarded`]), inside the encryption the key store always does.
//! - The secret is in RAM only while a PIN is verified.
//!
//! PIV and OpenPGP have PINs of their own and are **not** behind the chip,
//! nor are RSA keys made in advance until GENERATE hands them out.
//!
//! Whether a PIN is the chip's is told by a bit in its stored check value
//! ([`is_bound`]), so the two can't disagree.  The salt next to it is 128
//! random bits either way (SP 800-132).

use super::*;
use crate::protocol::sc_hsm::{FwRng, RESERVED_KEY_REF_MIN};
use crate::security::key_management::{KeyObject, MAX_OBJECT_DATA_SIZE, MAX_PRIVATE_KEY_SIZE};
use crate::security::pin::PinState;
use crate::storage::retry_counter::RetryCounterBackend;
use crate::storage::{KeyStore, SoPin, SoPinHome, StoreReport};
use aes_gcm::{
    aead::{AeadInPlace, KeyInit},
    Aes256Gcm, Nonce, Tag,
};
use hmac::{Hmac, Mac};
use pico2hsm_core::apdu::{SW_AUTH_BLOCKED, SW_WRONG_DATA};
use pico2hsm_core::error::{CryptoError, HsmError};
use pico2hsm_core::key::{AppletId, KeyId};
use rand_core::RngCore;
use sha2::Sha256;
use subtle::ConstantTimeEq;
use zeroize::Zeroize;

/// "Execution error": the secure chip gave no usable answer.  No statement
/// about the PIN, and no attempt is taken off the firmware's own count.
pub const SW_CHIP: u16 = 0x6400;

/// Boards with a place for a chip.  Elsewhere a salt is just random.
const BOARD_HAS_CHIP: bool = cfg!(feature = "secure-chip");

fn mac(key: &[u8; 32], parts: &[&[u8]]) -> Zeroizing<[u8; 32]> {
    let mut m = <Hmac<Sha256> as Mac>::new_from_slice(key).expect("any length will do");
    for p in parts {
        m.update(p);
    }
    Zeroizing::new(m.finalize().into_bytes().into())
}

// ─── The chip, for whoever needs it ──────────────────────────────────────────

pub struct Fitted {
    chip: &'static mut (dyn SecureChip + Send),
    /// This board's part of every PIN key.
    pin_secret: Zeroizing<[u8; 32]>,
    /// It has answered since the start.
    answered: bool,
}

#[cfg(not(test))]
mod slot {
    use super::Fitted;
    use core::cell::UnsafeCell;
    use core::sync::atomic::{AtomicBool, Ordering};

    struct Slot {
        taken: AtomicBool,
        fitted: UnsafeCell<Option<Fitted>>,
    }
    // SAFETY: `with` hands out the contents only while it holds `taken`.
    unsafe impl Sync for Slot {}
    static SLOT: Slot = Slot {
        taken: AtomicBool::new(false),
        fitted: UnsafeCell::new(None),
    };

    /// Core0 uses it before core1 starts, core1 after that; the lock only
    /// makes a mistake there harmless.  Never nest.
    pub(super) fn with<R>(f: impl FnOnce(&mut Option<Fitted>) -> R) -> R {
        while SLOT.taken.swap(true, Ordering::Acquire) {
            core::hint::spin_loop();
        }
        // SAFETY: the lock is held, so this is the only reference.
        let r = f(unsafe { &mut *SLOT.fitted.get() });
        SLOT.taken.store(false, Ordering::Release);
        r
    }
}

#[cfg(test)]
mod slot {
    use super::Fitted;
    use core::cell::RefCell;
    extern crate std;
    std::thread_local!(static SLOT: RefCell<Option<Fitted>> = const { RefCell::new(None) });
    pub(super) fn with<R>(f: impl FnOnce(&mut Option<Fitted>) -> R) -> R {
        SLOT.with(|s| f(&mut s.borrow_mut()))
    }
}

/// Hand over the driver, whether or not a chip answers it.
pub fn install(chip: &'static mut (dyn SecureChip + Send), pin_secret: Zeroizing<[u8; 32]>) {
    slot::with(|s| {
        *s = Some(Fitted {
            chip,
            pin_secret,
            answered: false,
        })
    });
}

#[cfg(test)]
pub(crate) fn remove() {
    slot::with(|s| *s = None);
}

fn with<R>(f: impl FnOnce(&mut Fitted) -> Result<R, ChipError>) -> Result<R, ChipError> {
    slot::with(|s| {
        let fitted = s.as_mut().ok_or(ChipError::Link)?;
        let r = f(fitted);
        fitted.answered |= !matches!(r, Err(ChipError::Link));
        r
    })
}

/// Random bytes from the chip, to be mixed in.
pub fn random(out: &mut [u8]) -> Result<(), ChipError> {
    with(|f| f.chip.random(out))
}

/// Whether a chip answers now.
pub fn answers() -> bool {
    BOARD_HAS_CHIP && random(&mut [0; 8]).is_ok()
}

/// EXTRAS 6A: `[mode, kind, link keys are this board's own]`, then the chip's
/// [`Room`]: PIN objects used so far (2 bytes) and free memory (4 bytes, all
/// FF if not known).  After the mode all are zero if no chip answers.
pub fn status(set_up: bool) -> [u8; 9] {
    let mut out = [0u8; 9];
    let found = answers();
    out[0] = mode(found, set_up) as u8;
    if found {
        let _ = with(|f| {
            out[1..3].copy_from_slice(&[f.chip.kind() as u8, u8::from(f.chip.is_ours())]);
            out[5..].fill(0xFF);
            if let Some(room) = f.chip.room()? {
                out[3..5].copy_from_slice(&room.used.to_be_bytes());
                out[5..].copy_from_slice(&room.free.to_be_bytes());
            }
            Ok(())
        });
    }
    out
}

// ─── PINs ────────────────────────────────────────────────────────────────────

const BOUND: u8 = 0x80;

/// Whether the PIN that `stored` stands for is kept by the chip.
pub fn is_bound(stored: &[u8; 32]) -> bool {
    BOARD_HAS_CHIP && stored[0] & BOUND != 0
}

/// 128 random bits.
pub fn new_salt() -> [u8; 16] {
    let mut salt = [0u8; 16];
    FwRng.fill_bytes(&mut salt);
    salt
}

/// What flash holds in place of a PIN hash.
pub fn check_value(secret: &Secret, gate: Gate, salt: &[u8; 16]) -> [u8; 32] {
    let mut v = *mac(secret, &[b"pico2hsm chip check", &[gate as u8], salt]);
    v[0] |= BOUND;
    v
}

/// What flash holds of a PIN that the chip doesn't keep.
pub fn hash_without_chip(pin: &[u8], salt: &[u8; 16]) -> [u8; 32] {
    let mut h = PinState::hash_pin(pin, b"pico2hsm-device", salt);
    if BOARD_HAS_CHIP {
        h[0] &= !BOUND;
    }
    h
}

/// `salt` is the one next to the check value on flash.  It stays for as long
/// as the PIN is the chip's, so a PIN can change with the chip's own
/// all-or-nothing [`SecureChip::seal`] and no write to flash.
fn pin_key(f: &Fitted, gate: Gate, pin: &[u8], salt: &[u8; 16]) -> PinKey {
    let slow = Zeroizing::new(PinState::hash_pin(pin, b"pico2hsm-chip", salt));
    let key = mac(&f.pin_secret, &[b"pin key", &[gate as u8], &slow[..]]);
    let mut out = PinKey::default();
    out.copy_from_slice(&key[..PIN_KEY_LEN]);
    out
}

pub enum Check {
    Right(Option<Secret>),
    /// The chip took the PIN, but its secret isn't the one this key store
    /// was made with: an INITIALIZE was cut short.  Another INITIALIZE with
    /// this SO-PIN puts it right.
    Stale,
    /// `Some`: the attempts the chip says are left.
    Wrong(Option<u8>),
    /// Nothing is known about the PIN.
    NoAnswer,
}

/// Compare a PIN with what INITIALIZE stored, in the chip or in flash.
pub fn check_pin(gate: Gate, pin: &[u8], salt: &[u8; 16], stored: &[u8; 32]) -> Check {
    use crate::security::anti_glitch::{double_check, DoubleCheckResult};
    if !is_bound(stored) {
        // Twice, against a fault that skips one comparison.
        let once = || bool::from(hash_without_chip(pin, salt).ct_eq(stored));
        let (a, b) = (once(), once());
        return if double_check(a, b) != DoubleCheckResult::Mismatch && a {
            Check::Right(None)
        } else {
            Check::Wrong(None)
        };
    }
    let opened = with(|f| {
        let key = pin_key(f, gate, pin, salt);
        f.chip.open(gate, &key)
    });
    match opened {
        // No comparison to skip here: without the PIN there is no secret.
        Ok(s) if bool::from(check_value(&s, gate, salt).ct_eq(stored)) => Check::Right(Some(s)),
        Ok(_) => Check::Stale,
        Err(ChipError::Wrong(left)) => Check::Wrong(Some(left)),
        Err(ChipError::Blocked) => Check::Wrong(Some(0)),
        Err(_) => Check::NoAnswer,
    }
}

/// Take a failed attempt off `count` and say so.
pub fn refuse(count: &mut u8, chip_says: Option<u8>) -> u16 {
    *count = count.saturating_sub(1).min(chip_says.unwrap_or(u8::MAX));
    match *count {
        0 => SW_AUTH_BLOCKED,
        n => 0x63C0 | u16::from(n & 0x0F),
    }
}

/// Put `secret` behind `pin`.  `salt`: see [`pin_key`].
pub fn seal(
    gate: Gate,
    pin: &[u8],
    salt: &[u8; 16],
    attempts: u8,
    secret: &Secret,
) -> Result<(), u16> {
    with(|f| {
        let key = pin_key(f, gate, pin, salt);
        f.chip.seal(gate, &key, attempts, secret)
    })
    .map_err(|_| SW_CHIP)
}

/// Nobody can log in with the user PIN any more.
pub fn erase(gate: Gate) -> Result<(), u16> {
    with(|f| f.chip.erase(gate)).map_err(|_| SW_CHIP)
}

/// It has held a store key, and holds none now.  A chip that never had one
/// says nothing about the copies that are left: it may be another chip.
pub fn store_key_gone() -> bool {
    matches!(state(), Ok(Some(s)) if *s.key == [0; 32] && s.root == [0; 32])
}

/// The newest state of a store outside the main chip; `None`: the chip was
/// never told one.
pub fn state() -> Result<Option<State>, ChipError> {
    match with(|f| f.chip.state()) {
        Ok(s) => Ok(Some(s)),
        Err(ChipError::Empty) => Ok(None),
        Err(e) => Err(e),
    }
}

pub fn commit_state(next: &State) -> Result<(), ChipError> {
    with(|f| f.chip.commit_state(next))
}

pub fn forget_old_key() -> Result<(), ChipError> {
    with(|f| f.chip.forget_old_key())
}

pub fn check_version(mine: u32) -> Result<(), ChipError> {
    with(|f| f.chip.check_version(mine))
}

/// Give the chip this board's link keys, if it may have them.
pub fn make_ours() -> Result<(), ChipError> {
    with(|f| f.chip.make_ours())
}

/// It has answered since the start.
pub fn answered() -> bool {
    BOARD_HAS_CHIP && slot::with(|s| s.as_ref().is_some_and(|f| f.answered))
}

/// Delete everything the chip keeps for this device, and see that it is
/// gone.
pub fn wipe() -> Result<(), ChipError> {
    with(|f| {
        // First, as this alone makes every copy of an outside store useless.
        f.chip.forget_store_keys()?;
        for &gate in Gate::ALL {
            f.chip.erase(gate)?;
            match f.chip.open(gate, &[0; PIN_KEY_LEN]) {
                Err(ChipError::Empty) => {}
                Err(ChipError::Link) => return Err(ChipError::Link),
                _ => return Err(ChipError::Refused),
            }
        }
        Ok(())
    })
}

/// For INITIALIZE: a new storage secret, or `None` on a board where no chip
/// has answered since it started (which [`status`] then reports).  A chip
/// that did answer and now doesn't is an error, never a way into reduced
/// mode; with `require-secure-chip` so is one that never did.  `has_puk`: a
/// chip takes none, and says so before anything changes.  A new chip gets
/// this board's link keys here, **for good**.
pub fn new_secret(has_puk: bool) -> Result<Option<Secret>, u16> {
    if !BOARD_HAS_CHIP {
        return Ok(None);
    }
    if random(&mut [0; 8]).is_err() {
        return if cfg!(feature = "require-secure-chip") || answered() {
            Err(SW_CHIP)
        } else {
            Ok(None)
        };
    }
    if has_puk {
        return Err(SW_WRONG_DATA);
    }
    with(|f| f.chip.make_ours()).map_err(|_| SW_CHIP)?;
    let mut s = Secret::default();
    FwRng.fill_bytes(&mut s[..]);
    Ok(Some(s))
}

// ─── Keys under the storage secret ───────────────────────────────────────────

/// Part of the SC-HSM state: what a session has had out of the chip.
#[derive(Default)]
pub struct Vault {
    /// The storage secret, while a PIN is verified.
    pub secret: Option<Secret>,
    /// `(shares, KCV)` of the DKEK, for status while it is locked away.
    pub dkek: Option<(u8, [u8; 8])>,
}

const DEVICE_KEY_REF: u8 = 0xFE;
const DKEK_REF: u8 = 0xFD;

/// SC-HSM's private keys, its device key, the DKEK and the parts of M-of-N
/// keys.  Files, certificates and other records are not: they have to be readable without a PIN.
fn is_guarded(id: u32) -> bool {
    let (rest, r) = (id & 0x00FF_FF00, id as u8);
    if id & !0xFF == crate::domain::records::threshold_share(0).0
        || id == crate::protocol::sc_hsm::w72_pin::SECRET.0
    {
        return true;
    }
    rest == 0 && (r < RESERVED_KEY_REF_MIN || r == DEVICE_KEY_REF || r == DKEK_REF)
}

const VERSION: u8 = 1;
const NONCE_LEN: usize = 12;
const TAG_LEN: usize = 16;
/// What [`Guarded`] adds to a private key.
pub(crate) const OVERHEAD: usize = 1 + NONCE_LEN + TAG_LEN;
/// RSA-4096 private keys take up to 2,350 bytes.
const _: () = assert!(MAX_PRIVATE_KEY_SIZE < 2350 || 2350 + OVERHEAD <= MAX_OBJECT_DATA_SIZE);

fn cipher(secret: &Secret, id: u32) -> Aes256Gcm {
    let k = mac(secret, &[b"pico2hsm chip key", &id.to_be_bytes()]);
    Aes256Gcm::new_from_slice(&k[..]).expect("32 bytes")
}

/// Ties the encrypted key to what it may be used for.
fn header(o: &KeyObject) -> [u8; 7] {
    let i = o.key_id.to_be_bytes();
    let (t, a) = (o.key_type as u8, o.algorithm as u8);
    [i[0], i[1], i[2], i[3], t, a, o.key_flags]
}

/// W72 keys are under the W72 PIN's secret, not the box's: their own code
/// does it (`commands/chip_key.rs`).
fn is_chip_key(o: &KeyObject) -> bool {
    o.key_type == crate::security::key_management::KeyType::MlDsaChip
}

pub(crate) fn lock(secret: &Secret, o: &mut KeyObject) -> Result<(), CryptoError> {
    let mut nonce = [0u8; NONCE_LEN];
    FwRng.fill_bytes(&mut nonce);
    let aad = header(o);
    let tag = cipher(secret, o.key_id)
        .encrypt_in_place_detached(Nonce::from_slice(&nonce), &aad, &mut o.private_key)
        .map_err(|_| CryptoError::EncryptFailure)?;
    let mut end = [VERSION; OVERHEAD];
    end[..TAG_LEN].copy_from_slice(&tag);
    end[TAG_LEN..OVERHEAD - 1].copy_from_slice(&nonce);
    o.private_key
        .extend_from_slice(&end)
        .map_err(|_| CryptoError::EncryptFailure)
}

pub(crate) fn unlock(secret: &Secret, o: &mut KeyObject) -> Result<(), CryptoError> {
    let bad = || CryptoError::DecryptFailure;
    let n = o.private_key.len().checked_sub(OVERHEAD).ok_or_else(bad)?;
    let aad = header(o);
    let (key, end) = o.private_key.split_at_mut(n);
    if end[OVERHEAD - 1] != VERSION {
        return Err(bad());
    }
    let (tag, nonce) = end[..OVERHEAD - 1].split_at(TAG_LEN);
    cipher(secret, o.key_id)
        .decrypt_in_place_detached(Nonce::from_slice(nonce), &aad, key, Tag::from_slice(tag))
        .map_err(|_| bad())?;
    o.private_key.truncate(n);
    Ok(())
}

fn copy_of(o: &KeyObject) -> KeyObject {
    KeyObject {
        private_key: o.private_key.clone(),
        public_key: o.public_key.clone(),
        policy: o.policy.clone(),
        ..*o
    }
}

/// The key store as SC-HSM sees it on a board whose chip is set up: private
/// keys go in and come out under the storage secret.
///
/// While no PIN is verified a key comes out **without its private part**,
/// for the commands that only want its public one, and none can be saved.
pub struct Guarded<'a> {
    store: &'a mut dyn KeyStore,
    secret: Option<Secret>,
}

impl<'a> Guarded<'a> {
    pub fn new(store: &'a mut dyn KeyStore, secret: Option<Secret>) -> Self {
        Self { store, secret }
    }
}

impl KeyStore for Guarded<'_> {
    #[inline(never)]
    fn save_key(&mut self, obj: &KeyObject) -> Result<(), HsmError> {
        if !is_guarded(obj.key_id) || is_chip_key(obj) {
            return self.store.save_key(obj);
        }
        let secret = self.secret.as_ref().ok_or(HsmError::NotSupported)?;
        let mut o = copy_of(obj);
        lock(secret, &mut o).map_err(HsmError::Crypto)?;
        self.store.save_key(&o)
    }

    #[inline(never)]
    fn fetch_key(&mut self, id: KeyId) -> Result<Option<KeyObject>, HsmError> {
        let Some(mut o) = self.store.fetch_key(id)? else {
            return Ok(None);
        };
        if is_guarded(id.0) && !is_chip_key(&o) {
            match &self.secret {
                Some(s) => unlock(s, &mut o).map_err(HsmError::Crypto)?,
                None => o.private_key.zeroize(),
            }
        }
        Ok(Some(o))
    }

    fn erase_key(&mut self, id: KeyId) -> Result<(), HsmError> {
        self.store.erase_key(id)
    }
    fn wipe_all(&mut self) -> Result<(), HsmError> {
        self.store.wipe_all()
    }
    fn wipe_by_owner(&mut self, owner: AppletId) -> Result<(), HsmError> {
        self.store.wipe_by_owner(owner)
    }
    fn enumerate_keys(&self) -> heapless::Vec<KeyId, 64> {
        self.store.enumerate_keys()
    }
    fn for_each_key(&self, f: &mut dyn FnMut(KeyId)) {
        self.store.for_each_key(f)
    }
    fn holds_any(&self, owner: AppletId) -> bool {
        self.store.holds_any(owner)
    }
    fn retry_counters(&mut self) -> Option<&mut dyn RetryCounterBackend> {
        self.store.retry_counters()
    }
    fn format_store(&mut self, so_pin_verified: bool) -> Result<(), HsmError> {
        self.store.format_store(so_pin_verified)
    }
    fn so_pin_home(&self) -> SoPinHome {
        self.store.so_pin_home()
    }
    fn set_binding_so_pin(&mut self, so: Option<&SoPin>) -> Result<(), HsmError> {
        self.store.set_binding_so_pin(so)
    }
    fn reset_sc_hsm(&mut self, so: &SoPin) -> Result<(), HsmError> {
        self.store.reset_sc_hsm(so)
    }
    fn store_report(&self) -> Option<StoreReport> {
        self.store.store_report()
    }
    fn storage_health(&self) -> Option<crate::storage::mirror::Health> {
        self.store.storage_health()
    }
    #[cfg(any(feature = "stm32h7s3", test))]
    fn wear(&self) -> Option<[crate::storage::health_log::Chip; 3]> {
        self.store.wear()
    }
    fn read_health_log(&mut self, chip: u8, at: u32, out: &mut [u8]) -> Result<(), HsmError> {
        self.store.read_health_log(chip, at, out)
    }
    fn scrub(&mut self) -> Result<(), HsmError> {
        self.store.scrub()
    }
    fn open_degraded(&mut self, so_pin_verified: bool) -> Result<(), HsmError> {
        self.store.open_degraded(so_pin_verified)
    }
    fn accept_store(&mut self, so_pin_verified: bool, lost: u64) -> Result<(), HsmError> {
        self.store.accept_store(so_pin_verified, lost)
    }
    #[cfg(feature = "rsa")]
    fn rsa_pool(&mut self) -> Option<&mut dyn crate::storage::rsa_pool::PoolBackend> {
        self.store.rsa_pool()
    }
}
