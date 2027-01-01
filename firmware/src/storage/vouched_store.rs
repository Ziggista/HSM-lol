//! The key store of a board without room for it in the main chip.
//!
//! Storage V2, the PIN counters, the binding block and the RSA stock, all
//! on one [`Medium`].  What they write counts only once the medium has
//! committed it, so [`VouchedStore`] commits **at the end of every
//! operation** and before its answer; a PIN attempt is committed before the
//! PIN is compared.  An operation whose commit fails has failed.
//!
//! What the secure chip vouches for is the whole medium.  So the attempts
//! left for PIV's and OpenPGP's PINs, which the secure chip doesn't count
//! itself, can't be brought back with an old copy either.
//!
//! If every copy is old ([`Standing::Behind`]), only the SO-PIN is asked
//! for: the secure chip counts its attempts by itself, and it takes that
//! PIN, OPEN DEGRADED, ACCEPT STORE and a press to go on with the old state.

use super::health_log;
use super::keystore::{KeyStore, SoPin, SoPinHome, StoreReport, StoreState};
use super::keystore_v2::{refusal_code, FlashKeyStoreV2, StoreStatus};
use super::mirror::Health;
use super::retry_counter::{
    Anchor, CounterLog, CounterState, Credential, RetryCounterBackend, ValueId,
};
#[cfg(feature = "rsa")]
use super::rsa_pool::{PoolBackend, SizeClass, SlotState, POOL_SLOTS};
use super::store_v2::Refusal;
use super::vouched::{Area, Medium, Standing};
use crate::secure_chip::Secret;
use crate::security::key_management::{KeyObject, KeyType};
use core::cell::RefCell;
use heapless::Vec;
use hmac::{Hmac, Mac};
use pico2hsm_core::error::{HsmError, StorageError};
use pico2hsm_core::key::{AppletId, KeyId};
use sha2::Sha256;
use zeroize::Zeroizing;

/// Where the layers sit on the medium.
pub const BINDING: (u32, u32) = (0, 8);
pub const COUNTERS: (u32, u32) = (8, 16);
pub const RSA_STOCK: (u32, u32) = (24, 12);
pub const KEYS: (u32, u32) = (36, 255);
const _: () = assert!((KEYS.0 + KEYS.1) as usize == super::vouched::SECTORS);

type Cell = &'static RefCell<Medium<'static>>;
type Inner = FlashKeyStoreV2<Area, Area, Attempts>;

fn storage(e: StorageError) -> HsmError {
    HsmError::Storage(e)
}

fn derive(key: &[u8; 32], what: &[u8], more: &[u8]) -> Secret {
    let mut m = <Hmac<Sha256> as Mac>::new_from_slice(key).expect("any length will do");
    m.update(what);
    m.update(more);
    Zeroizing::new(m.finalize().into_bytes().into())
}

/// The key for the codes over the root pages, from the main chip's key.
pub fn root_key(chip_key: &[u8; 32]) -> Secret {
    derive(chip_key, b"hsm6 root pages", &[])
}

/// What the store is encrypted with: both chips have a part in it.
fn store_master(chip_key: &[u8; 32], store_key: &Secret) -> Secret {
    derive(chip_key, b"hsm6 store master", &store_key[..])
}

/// For the health records.
fn now() -> health_log::Now {
    let Some(chip) = crate::port::try_chip() else {
        return health_log::Now::default();
    };
    health_log::Now {
        utc: chip.utc().and_then(|t| t.try_into().ok()).unwrap_or(0),
        #[cfg(port)]
        minutes: (embassy_time::Instant::now().as_secs() / 60) as u32,
        #[cfg(not(port))]
        minutes: 0,
        home: crate::storage::crc32::hash(&chip.id().to_le_bytes()),
        firmware: chip
            .image()
            .first_chunk()
            .and_then(pico2hsm_u5boot::outside::parse)
            .map_or(0, |h| h.security_version()),
    }
}

// ─── PIN attempts ────────────────────────────────────────────────────────────

/// The counter log, with a commit after each record.
pub struct Attempts {
    log: CounterLog<Area>,
    medium: Cell,
    /// While every copy is behind: the secure chip counts the SO-PIN's
    /// attempts, and the count here lasts until the power goes.
    so_in_ram: Option<Option<CounterState>>,
    /// Counts of recovery steps taken while behind, likewise.
    events: [(ValueId, Option<u64>); 3],
}

impl Attempts {
    fn open(medium: Cell) -> Self {
        Attempts {
            log: CounterLog::open(Area::new(medium, COUNTERS.0, COUNTERS.1), COUNTERS.1),
            medium,
            so_in_ram: None,
            events: [
                (ValueId::StoreDegradedOpens, None),
                (ValueId::StoreReanchors, None),
                (ValueId::StoreLastReanchor, None),
            ],
        }
    }

    fn behind(&self) -> bool {
        matches!(self.medium.borrow().standing(), Standing::Behind(_))
    }

    fn event(&mut self, id: ValueId) -> Option<&mut Option<u64>> {
        self.events
            .iter_mut()
            .find(|(i, _)| *i == id)
            .map(|(_, v)| v)
    }

    /// The record has to count, whatever became of it.
    fn commit(&mut self, r: Result<(), StorageError>) -> Result<(), StorageError> {
        self.medium.borrow_mut().commit().and(r)
    }
}

impl RetryCounterBackend for Attempts {
    fn get(&mut self, cred: Credential) -> Result<Option<CounterState>, StorageError> {
        if let (Credential::ScHsmSoPin, Some(Some(s))) = (cred, self.so_in_ram) {
            return Ok(Some(s));
        }
        self.log.get(cred)
    }
    fn put(&mut self, cred: Credential, state: CounterState) -> Result<(), StorageError> {
        if self.behind() {
            return match (cred, &mut self.so_in_ram) {
                (Credential::ScHsmSoPin, Some(so)) => {
                    *so = Some(state);
                    Ok(())
                }
                _ => Err(StorageError::WriteError),
            };
        }
        let r = self.log.put(cred, state);
        self.commit(r)
    }
    fn needs_migration(&mut self) -> bool {
        self.log.needs_migration()
    }
    fn format(&mut self, seeds: &[(Credential, CounterState)]) -> Result<(), StorageError> {
        let r = self.log.format(seeds);
        self.commit(r)
    }
    fn lamport(&mut self) -> Result<u64, StorageError> {
        self.log.lamport()
    }
    fn put_lamport(&mut self, value: u64) -> Result<(), StorageError> {
        let r = self.log.put_lamport(value);
        self.commit(r)
    }
    fn value(&mut self, id: ValueId) -> Result<Option<u64>, StorageError> {
        if let Some(Some(v)) = self.event(id) {
            return Ok(Some(*v));
        }
        self.log.value(id)
    }
    fn put_value(&mut self, id: ValueId, value: u64) -> Result<(), StorageError> {
        if self.behind() {
            let v = self.event(id).ok_or(StorageError::WriteError)?;
            *v = Some(value);
            return Ok(());
        }
        let r = self.log.put_value(id, value);
        self.commit(r)
    }
    fn anchor(&mut self) -> Result<Option<Anchor>, StorageError> {
        self.log.anchor()
    }
    /// Part of a change to the store, which is committed as a whole.
    fn put_anchor(&mut self, a: Anchor) -> Result<(), StorageError> {
        self.log.put_anchor(a)
    }
}

// ─── The store ───────────────────────────────────────────────────────────────

pub struct VouchedStore {
    inner: Inner,
    medium: Cell,
    /// The main chip's own key; `None`: there is no store.
    chip_key: Option<Secret>,
    /// OPEN DEGRADED was allowed: ACCEPT STORE may follow.
    opened: bool,
    /// Repairs already added to the lifetime count.
    counted: u32,
}

impl VouchedStore {
    /// `medium` was opened with [`root_key`]`(chip_key)`.
    pub fn open(medium: Cell, chip_key: Option<Secret>) -> Self {
        let mut s = VouchedStore {
            inner: Inner::new(Area::new(medium, KEYS.0, KEYS.1), None),
            medium,
            chip_key,
            opened: false,
            counted: 0,
        };
        s.mount();
        s
    }

    /// Everything above the medium, from scratch.
    fn mount(&mut self) {
        let area = |(first, n)| Area::new(self.medium, first, n);
        self.opened = false;
        let standing = self.standing();
        let master = self
            .chip_key
            .as_ref()
            .map(|k| store_master(k, self.medium.borrow().store_key()));
        self.inner = Inner::new(area(KEYS), master);
        if !matches!(standing, Standing::Ready | Standing::Behind(_)) || self.chip_key.is_none() {
            return;
        }
        self.inner
            .attach_retry_counters(Attempts::open(self.medium));
        let bound = self.inner.attach_binding(area(BINDING), BINDING.1);
        if standing == Standing::Ready {
            if bound.is_ok() {
                // `status` tells how it went.
                let _ = self.inner.init();
            }
            if self.medium.borrow_mut().commit().is_err() {
                return;
            }
            #[cfg(all(target_arch = "arm", feature = "rsa"))]
            self.inner
                .attach_rsa_pool(super::rsa_pool::PoolRegion::open(area(RSA_STOCK)));
        } else if let SoPinHome::Binding(Some(so)) = self.inner.so_pin_home() {
            if crate::secure_chip::vault::is_bound(&so.hash) {
                if let Some(a) = self.inner.counter_log() {
                    a.so_in_ram = Some(None);
                }
            }
        }
    }

    pub fn standing(&self) -> Standing {
        self.medium.borrow().standing()
    }

    pub fn status(&self) -> StoreStatus {
        if self.chip_key.is_none() {
            return StoreStatus::NoKey;
        }
        match self.standing() {
            Standing::Ready => self.inner.status(),
            // From before a format or a wipe: no key opens it any more.
            Standing::Behind(_) if self.inner.status() == StoreStatus::BindingUnverifiable => {
                StoreStatus::NeedsFormat
            }
            Standing::Behind(n) => {
                let was = Refusal::BehindAnchor(n.into());
                if self.opened {
                    StoreStatus::Degraded {
                        was,
                        lost: n.into(),
                    }
                } else {
                    StoreStatus::Refused(was)
                }
            }
            Standing::Foreign | Standing::Empty => StoreStatus::NeedsFormat,
            Standing::NoWitness | Standing::Stuck => StoreStatus::Down,
        }
    }

    pub fn health(&self) -> Option<Health> {
        Some(self.medium.borrow().health())
    }

    pub fn lock_copies(&mut self, on: bool) {
        self.medium.borrow_mut().lock_backups(on);
    }

    /// A little of the daily check, and a repair if something was found.
    /// `true`: everything has been looked at.
    pub fn check_step(&mut self) -> bool {
        let done = {
            let mut m = self.medium.borrow_mut();
            let done = m.check_step();
            if m.repair_due() {
                m.repair();
            }
            done
        };
        if done {
            self.count_repairs();
        }
        done
    }

    /// A little of the health log's round, as `Medium::record_step`.
    pub fn record_step(&mut self) -> bool {
        self.medium.borrow_mut().record_step(&now())
    }
    pub fn record_due(&self) -> bool {
        self.medium.borrow_mut().record_due()
    }
    pub fn note_firmware(&self, ok: [bool; 3]) {
        self.medium.borrow_mut().note_firmware(ok);
    }

    fn count_repairs(&mut self) {
        let total = self.medium.borrow().health().repairs();
        let new = total.saturating_sub(self.counted);
        if new == 0 || self.status() != StoreStatus::Up {
            return;
        }
        if let Some(log) = self.inner.counter_log() {
            if let Ok(old) = log.value(ValueId::StoreRepairs) {
                let sum = old.unwrap_or(0).saturating_add(new.into());
                if log.put_value(ValueId::StoreRepairs, sum).is_ok() {
                    self.counted = total;
                }
            }
        }
    }

    /// Commit what an operation wrote.  One that failed half way has
    /// written too, and the layers above know how to go on from there.
    fn done<T>(&mut self, r: Result<T, HsmError>) -> Result<T, HsmError> {
        self.medium.borrow_mut().commit().map_err(storage)?;
        r
    }

    /// One step of a wipe, as `keystore_v2` has it: all of it.
    pub fn wipe_by_owner_step(&mut self, owner: AppletId, max: usize) -> Result<bool, HsmError> {
        let r = self.inner.wipe_by_owner_step(owner, max);
        self.done(r)
    }

    /// Of an object that wasn't there before, and is a key.
    fn is_new_key(&mut self, obj: &KeyObject) -> Result<bool, HsmError> {
        Ok(obj.key_type != KeyType::Generic && self.inner.fetch_key(KeyId(obj.key_id))?.is_none())
    }

    fn press(&self) -> Result<(), HsmError> {
        crate::presence::require().map_err(|_| storage(StorageError::IntegrityFailure))
    }
}

impl KeyStore for VouchedStore {
    /// A new key has to have two homes at least.
    fn save_key(&mut self, obj: &KeyObject) -> Result<(), HsmError> {
        if self.medium.borrow().good_copies() < 2 && self.is_new_key(obj)? {
            return Err(storage(StorageError::WriteError));
        }
        let r = self.inner.save_key(obj);
        self.done(r)
    }
    fn fetch_key(&mut self, id: KeyId) -> Result<Option<KeyObject>, HsmError> {
        self.inner.fetch_key(id)
    }
    fn erase_key(&mut self, id: KeyId) -> Result<(), HsmError> {
        let r = self.inner.erase_key(id);
        self.done(r)
    }
    fn wipe_all(&mut self) -> Result<(), HsmError> {
        let r = self.inner.wipe_all();
        self.done(r)
    }
    fn wipe_by_owner(&mut self, owner: AppletId) -> Result<(), HsmError> {
        let r = self.inner.wipe_by_owner(owner);
        self.done(r)
    }
    fn enumerate_keys(&self) -> Vec<KeyId, 64> {
        self.inner.enumerate_keys()
    }
    fn for_each_key(&self, f: &mut dyn FnMut(KeyId)) {
        self.inner.for_each_key(f);
    }
    fn retry_counters(&mut self) -> Option<&mut dyn RetryCounterBackend> {
        self.inner.retry_counters()
    }
    fn so_pin_home(&self) -> SoPinHome {
        self.inner.so_pin_home()
    }
    fn set_binding_so_pin(&mut self, so: Option<&SoPin>) -> Result<(), HsmError> {
        let r = self.inner.set_binding_so_pin(so);
        self.done(r)
    }
    fn reset_sc_hsm(&mut self, so: &SoPin) -> Result<(), HsmError> {
        let r = self.inner.reset_sc_hsm(so);
        self.done(r)
    }
    fn store_report(&self) -> Option<StoreReport> {
        let (state, reason, lost) = match self.status() {
            StoreStatus::Refused(r @ Refusal::BehindAnchor(n)) => {
                (StoreState::Refused, refusal_code(r), n)
            }
            StoreStatus::Degraded { was, lost } => (StoreState::Degraded, refusal_code(was), lost),
            StoreStatus::NeedsFormat => (StoreState::NeedsFormat, 0, 0),
            StoreStatus::Down | StoreStatus::NoKey => (StoreState::Down, 0, 0),
            _ => return self.inner.store_report(),
        };
        Some(StoreReport {
            state,
            reason,
            lost,
            head: self.medium.borrow().number().into(),
        })
    }
    fn storage_health(&self) -> Option<Health> {
        self.health()
    }
    fn scrub(&mut self) -> Result<(), HsmError> {
        self.medium.borrow_mut().check_all();
        self.count_repairs();
        while !self.record_step() {
            crate::watchdog::progress();
        }
        Ok(())
    }
    fn wear(&self) -> Option<[health_log::Chip; 3]> {
        self.medium.borrow().records().copied()
    }
    fn read_health_log(&mut self, chip: u8, at: u32, out: &mut [u8]) -> Result<(), HsmError> {
        let mut m = self.medium.borrow_mut();
        m.read_record(chip.into(), at, out).map_err(storage)
    }

    /// FORMAT STORE: a new, empty store under a new store key.  With a
    /// store that is up, or an old one that has an SO-PIN, only after that
    /// PIN; always with a press.
    fn format_store(&mut self, so_pin_verified: bool) -> Result<(), HsmError> {
        let refused = || storage(StorageError::IntegrityFailure);
        if self.chip_key.is_none() {
            return Err(storage(StorageError::NoStorageKey));
        }
        let free = match self.standing() {
            Standing::NoWitness | Standing::Stuck => return Err(storage(StorageError::WriteError)),
            Standing::Ready => self.inner.format_needs_no_pin(),
            Standing::Behind(_) => matches!(self.so_pin_home(), SoPinHome::Binding(None)),
            Standing::Foreign | Standing::Empty => true,
        };
        if !so_pin_verified && !free {
            return Err(refused());
        }
        self.press()?;
        let key = Zeroizing::new(super::keystore_v2::random().map_err(storage)?);
        let r = self.medium.borrow_mut().reset(key);
        self.mount();
        r.map_err(storage)?;
        // No copy of the old key is left in the secure chip.  A failure is
        // made good at the next start.
        let _ = crate::secure_chip::vault::forget_old_key();
        if self.status() == StoreStatus::Up {
            Ok(())
        } else {
            Err(storage(StorageError::WriteError))
        }
    }

    /// Only the way to ACCEPT STORE here: nothing is mounted, because every
    /// use of a key that counts something would have to write.
    fn open_degraded(&mut self, so_pin_verified: bool) -> Result<(), HsmError> {
        if !so_pin_verified || !matches!(self.standing(), Standing::Behind(_)) {
            return Err(storage(StorageError::IntegrityFailure));
        }
        self.opened = true;
        Ok(())
    }

    fn accept_store(&mut self, so_pin_verified: bool, lost: u64) -> Result<(), HsmError> {
        let refused = storage(StorageError::IntegrityFailure);
        match self.standing() {
            Standing::Behind(n) if self.opened && so_pin_verified && lost == u64::from(n) => {}
            _ => return Err(refused),
        }
        self.press()?;
        let events = self.inner.counter_log().map(|a| a.events);
        let r = self.medium.borrow_mut().accept();
        self.mount();
        r.map_err(storage)?;
        if let Some(log) = self.inner.counter_log() {
            for (id, v) in events.into_iter().flatten() {
                if let Some(v) = v {
                    log.put_value(id, v).map_err(storage)?;
                }
            }
        }
        Ok(())
    }

    #[cfg(feature = "rsa")]
    fn rsa_pool(&mut self) -> Option<&mut dyn PoolBackend> {
        self.inner.rsa_pool()?;
        Some(self)
    }
}

#[cfg(feature = "rsa")]
impl VouchedStore {
    fn stock(&mut self) -> Result<&mut dyn PoolBackend, HsmError> {
        self.inner
            .rsa_pool()
            .ok_or(storage(StorageError::NotFormatted))
    }
}

#[cfg(feature = "rsa")]
impl PoolBackend for VouchedStore {
    fn pool_slots(&mut self) -> Result<[SlotState; POOL_SLOTS], StorageError> {
        self.inner
            .rsa_pool()
            .ok_or(StorageError::NotFormatted)?
            .pool_slots()
    }
    fn pool_put(
        &mut self,
        slot: u8,
        class: SizeClass,
        birth: u32,
        seq: u32,
        obj: &KeyObject,
    ) -> Result<(), HsmError> {
        let r = self.stock()?.pool_put(slot, class, birth, seq, obj);
        self.done(r)
    }
    fn pool_get(&mut self, slot: u8) -> Result<KeyObject, HsmError> {
        self.stock()?.pool_get(slot)
    }
    fn pool_take(&mut self, slot: u8) -> Result<(), HsmError> {
        let r = self.stock()?.pool_take(slot);
        self.done(r)
    }
    fn pool_erase(&mut self, slot: u8) -> Result<(), HsmError> {
        let r = self.stock()?.pool_erase(slot);
        self.done(r)
    }
}

#[cfg(all(test, feature = "secure-chip"))]
#[path = "vouched_store_tests.rs"]
mod tests;
