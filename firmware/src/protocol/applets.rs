//! The card applets beside SC-HSM, and the one place where they are listed.
//!
//! SC-HSM is the device itself and always there.  Everything else is a
//! module that a build has or hasn't.  The dispatcher knows applets only
//! through [`Applet`], so adding one takes:
//!
//! 1. a Cargo feature, and the applet's code behind it;
//! 2. an [`Applet`] implementation;
//! 3. a field and a line in [`Applets`];
//! 4. an entry in [`crate::modules`] and in `firmware/modules.toml`.
//!
//! `docs/MODULES.md` walks through it.

use heapless::Vec;
use pico2hsm_core::apdu::{ApduCommand, ApduResponse};
use pico2hsm_core::error::HsmError;
use pico2hsm_core::op::{self, OpCode};

#[cfg(feature = "applet-openpgp")]
use super::openpgp::OpenPgp;
#[cfg(feature = "applet-piv")]
use super::piv::Piv;
use crate::storage::retry_counter::{CounterState, Credential};
use crate::storage::KeyStore;

/// Seeds for the retry-counter log (`Dispatcher::migrate_retry_counters`).
pub type RetrySeeds = Vec<(Credential, CounterState), 8>;

/// What an applet tells the status display.
#[derive(Clone, Copy, Default)]
pub struct Shown {
    /// `display_snapshot::auth` bits.
    pub auth: u8,
    /// `display_snapshot::blocked` bits.
    pub blocked: u8,
    /// PIN tries left, and the most there can be.
    pub tries: (u8, u8),
    /// Keys it holds.
    pub keys: usize,
}

/// A card applet, as the dispatcher sees it.
pub trait Applet {
    /// Which one it is; no two are the same.
    fn kind(&self) -> op::Applet;
    /// Whether SELECT with this AID means this applet.
    fn is_aid(&self, aid: &[u8]) -> bool;
    /// It was selected: authentication starts over.  Returns the FCI.
    fn select(&mut self) -> ApduResponse;
    /// Run a command that needs no storage.
    fn apdu(&mut self, raw: &[u8]) -> pico2hsm_core::apdu::ResponseBytes;
    /// Run a command.
    fn apdu_with_store(
        &mut self,
        raw: &[u8],
        store: &mut dyn KeyStore,
    ) -> pico2hsm_core::apdu::ResponseBytes;
    /// Read keys and PIN state from the store (boot, USB reset).
    fn load(&mut self, store: &mut dyn KeyStore);
    /// The host session ended: drop every authentication.
    fn end_session(&mut self);
    /// For the display: (algorithm, key reference) of an operation.
    fn op_subject(&self, op: OpCode, cmd: &ApduCommand<'_>) -> (u8, u8);
    /// For the display: live one-shot authorisations.
    fn oneshot(&self) -> u8;
    /// For the display.
    fn shown(&self) -> Shown;
}

/// How many applets this build has beside SC-HSM.
pub const COUNT: usize =
    cfg!(feature = "applet-piv") as usize + cfg!(feature = "applet-openpgp") as usize;

/// The applets of this build.
pub struct Applets {
    #[cfg(feature = "applet-piv")]
    pub piv: Piv,
    #[cfg(feature = "applet-openpgp")]
    pub openpgp: OpenPgp,
}

impl Applets {
    pub fn new() -> Self {
        Applets {
            #[cfg(feature = "applet-piv")]
            piv: Piv::new(),
            #[cfg(feature = "applet-openpgp")]
            openpgp: OpenPgp::new(),
        }
    }

    /// [`Self::new`] into `dest`, one applet at a time: together they are too
    /// large for the stack.
    ///
    /// # Safety
    /// `dest` must be non-null, aligned and valid for writes of `Self`.  Any
    /// value already there is overwritten without being dropped.
    pub unsafe fn init_in_place(dest: *mut Self) {
        let _ = dest;
        // SAFETY: the fields of a place the caller vouches for.
        unsafe {
            #[cfg(feature = "applet-piv")]
            Piv::init_in_place(core::ptr::addr_of_mut!((*dest).piv));
            #[cfg(feature = "applet-openpgp")]
            Self::init_openpgp_in_place(core::ptr::addr_of_mut!((*dest).openpgp));
        }
    }

    /// Its own stack frame: `OpenPgpState` is ~2 KB.
    #[cfg(feature = "applet-openpgp")]
    #[inline(never)]
    unsafe fn init_openpgp_in_place(dest: *mut OpenPgp) {
        // SAFETY: as `init_in_place`.
        unsafe { dest.write(OpenPgp::new()) }
    }

    pub fn all(&self) -> [&dyn Applet; COUNT] {
        [
            #[cfg(feature = "applet-piv")]
            &self.piv,
            #[cfg(feature = "applet-openpgp")]
            &self.openpgp,
        ]
    }

    pub fn all_mut(&mut self) -> [&mut dyn Applet; COUNT] {
        [
            #[cfg(feature = "applet-piv")]
            &mut self.piv,
            #[cfg(feature = "applet-openpgp")]
            &mut self.openpgp,
        ]
    }

    pub fn get(&self, kind: op::Applet) -> Option<&dyn Applet> {
        self.all().into_iter().find(|a| a.kind() == kind)
    }

    pub fn get_mut(&mut self, kind: op::Applet) -> Option<&mut dyn Applet> {
        self.all_mut().into_iter().find(|a| a.kind() == kind)
    }

    /// Retry counts that firmware before the retry-counter log left in the
    /// applets' records.  A new applet has none and needs no line here.
    pub fn legacy_retry_seeds(
        store: &mut dyn KeyStore,
        seeds: &mut RetrySeeds,
    ) -> Result<(), HsmError> {
        let _ = (&store, &seeds);
        #[cfg(feature = "applet-piv")]
        Piv::legacy_retry_seeds(store, seeds)?;
        #[cfg(feature = "applet-openpgp")]
        OpenPgp::legacy_retry_seeds(store, seeds)?;
        Ok(())
    }

    /// Zero those counts, once the log has them.
    pub fn clear_legacy_retry_counts(store: &mut dyn KeyStore) -> Result<(), HsmError> {
        let _ = &store;
        #[cfg(feature = "applet-piv")]
        Piv::clear_legacy_retry_counts(store)?;
        #[cfg(feature = "applet-openpgp")]
        OpenPgp::clear_legacy_retry_counts(store)?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Two applets of one kind, or claiming one AID, would shadow each other.
    #[test]
    fn every_applet_is_reachable() {
        let a = Applets::new();
        for (i, x) in a.all().iter().enumerate() {
            assert!(!matches!(x.kind(), op::Applet::None | op::Applet::Hsm));
            assert!(!x.is_aid(super::super::sc_hsm::SC_HSM_AID) && !x.is_aid(&[]));
            for y in &a.all()[i + 1..] {
                assert_ne!(x.kind() as u8, y.kind() as u8);
            }
        }
    }
}
