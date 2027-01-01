//! Everything the firmware needs from a chip that is not an RP2350.
//!
//! The Raspberry Pi boards reach their hardware directly (`cfg(rp)`).  Any
//! other chip implements [`Chip`], a page flash ([`flash::PageFlash`]) and
//! two SPI ports, hands them to this module at start-up, and gets the whole
//! device: applets, crypto, three-copy key store, PIN counters, secure chip.
//!
//! - `flash`: the store regions on internal flash that is written in
//!   16-byte units with an error-correcting code (host-tested);
//! - `run`: start-up, the command loop and the USB side (`cfg(port)`);
//! - `panel`, `screen`, `zeroise`: a front panel, and the wipe that is
//!   started there (host-tested);
//! - `keypad`, `pin_pad`: PINs typed on the front panel (host-tested);
//! - `serial`: the bytes of the serial command line's port;
//! - `update`: a new image over USB, for the loader to install (host-tested).
//!
//! One processor core instead of two.  What ran on the RP2350's core1 runs
//! in thread mode; USB, time extensions and the watchdog feeder run on an
//! interrupt executor and pre-empt it.  So "core1" in shared code (the
//! mailboxes, the stall detector) means "thread mode" here.

pub mod flash;
pub mod keypad;
#[cfg(port)]
pub mod marker;
#[cfg(any(feature = "stm32h7s3", test))]
pub mod nor;
#[cfg(any(all(port, feature = "stm32h7s3"), test))]
pub mod outside;
pub mod panel;
pub mod pin_pad;
#[cfg(port)]
pub mod run;
pub mod screen;
#[cfg(feature = "serial-cli")]
pub mod serial;
pub mod update;
pub mod zeroise;

use core::cell::UnsafeCell;
use core::sync::atomic::{AtomicBool, Ordering};

/// The two lights.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Light {
    Green,
    Red,
}

/// Words that survive a reset the firmware caused (backup registers).
pub const SCRATCH_WORDS: usize = 4;

/// How the chip itself is locked down, as read from the hardware.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Locks {
    /// The debug port is closed for good.
    pub debug_closed: bool,
    /// The first-stage loader can't be changed or skipped.
    pub loader_fixed: bool,
    /// The per-chip key is secret (on STM32U5: not at protection level 0).
    pub key_secret: bool,
    /// Tamper inputs or monitors are on.
    pub tamper_on: bool,
}

/// What a chip does for the firmware.  Called from thread mode and from the
/// USB executor, so every method must be safe from both.
pub trait Chip: Sync {
    /// This chip's own number (not secret).
    fn id(&self) -> u64;
    /// Fill `out` (at most 24 bytes) from the hardware noise source, with
    /// the chip's own checks on.  `false`: the source failed or timed out.
    fn noise(&self, out: &mut [u8]) -> bool;
    fn locks(&self) -> Locks;
    /// Start the hardware watchdog with this timeout.
    fn watchdog_start(&self, timeout_ms: u32);
    fn watchdog_feed(&self);
    /// Whether the last reset was the watchdog's, and whether software
    /// asked for it.
    fn last_reset(&self) -> (bool, bool);
    fn scratch(&self, word: usize) -> u32;
    fn set_scratch(&self, word: usize, value: u32);
    /// Reset the whole chip, peripherals included.
    fn reset(&self) -> !;
    fn button_down(&self) -> bool;
    fn light(&self, light: Light, on: bool);
    fn light_is_on(&self, light: Light) -> bool;
    /// The running image, mapped: header, code, signatures.
    fn image(&self) -> &'static [u8];
    /// Copy a part of it.  Where reading it is slow, all at once is faster.
    fn read_image(&self, from: &[u8], to: &mut [u8]) {
        to.copy_from_slice(from);
    }
    /// Wipe all memory and start the chip's own USB update mode, if it can
    /// still be reached; otherwise just reset.
    fn update_mode(&self) -> !;
    /// The internal flash, if a first-stage loader installs new images from
    /// its staging slot (`pico2hsm_u5boot::map`).
    fn staging(&self) -> Option<&'static dyn flash::PageFlash>;
    /// The clock with its own battery, in seconds since 1970 (UTC).  `None`:
    /// there is none, or it was never set or has lost power since.
    fn utc(&self) -> Option<u64> {
        None
    }
    /// Set it.  `false`: there is none, or it doesn't run.
    fn set_utc(&self, _: u64) -> bool {
        false
    }
}

struct Slot(UnsafeCell<Option<&'static dyn Chip>>);
// SAFETY: written once by `install` before `READY`, read-only afterwards.
unsafe impl Sync for Slot {}
static CHIP: Slot = Slot(UnsafeCell::new(None));
static READY: AtomicBool = AtomicBool::new(false);

/// Set the chip.  Once, first thing at start-up, before anything else in
/// this crate runs.
pub fn install(chip: &'static dyn Chip) {
    assert!(!READY.load(Ordering::Acquire));
    // SAFETY: single-threaded start-up; nobody reads before READY.
    unsafe { *CHIP.0.get() = Some(chip) };
    READY.store(true, Ordering::Release);
}

/// The chip, if one has been installed.
pub fn try_chip() -> Option<&'static dyn Chip> {
    if !READY.load(Ordering::Acquire) {
        return None;
    }
    // SAFETY: see `Slot`.
    unsafe { *CHIP.0.get() }
}

/// The chip.  Panics before [`install`].
pub fn chip() -> &'static dyn Chip {
    try_chip().expect("no chip installed")
}

/// [`Chip::read_image`], with or without a chip.  Both are as long.
pub fn read_image(from: &[u8], to: &mut [u8]) {
    match try_chip() {
        Some(c) => c.read_image(from, to),
        None => to.copy_from_slice(from),
    }
}

/// Whether the storage key came from a secret of this chip.
static KEY_IS_SECRET: AtomicBool = AtomicBool::new(false);

pub fn note_storage_key(secret: bool) {
    KEY_IS_SECRET.store(secret, Ordering::SeqCst);
}

pub fn storage_key_is_secret() -> bool {
    KEY_IS_SECRET.load(Ordering::SeqCst)
}
