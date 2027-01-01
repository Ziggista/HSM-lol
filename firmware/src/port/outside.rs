//! The three memories of family 6, shared by the key store and by the
//! firmware's own copies on them.
//!
//! Sharing is by turns, in thread mode: the key store ([`Shared`] as a
//! `MirrorChip`), a new firmware on its way in (`PageFlash`, flash only),
//! the installer at the start and the daily check (`Slot`).  None keeps a
//! memory between two calls.

use super::nor::{Nor, NorPort};
use super::zeroise::Outside;
use crate::storage::mirror::{M95p32, MirrorChip, SpiPort, Wiped};
use crate::storage::vouched::OWN_SECTORS;
use crate::storage::wear::{Kind, Wear};
use core::cell::RefCell;
use pico2hsm_core::error::StorageError;
use pico2hsm_u5boot::flash::{PageFlash, QUAD};
use pico2hsm_u5boot::image::{content_matches, Header, Key, HEADER};
use pico2hsm_u5boot::outside::{self, Outcome, Slot, IMAGE_AT, SECTOR};

#[cfg(port)]
pub type Lock<T> = embassy_sync::blocking_mutex::Mutex<
    embassy_sync::blocking_mutex::raw::ThreadModeRawMutex,
    RefCell<T>,
>;
#[cfg(not(port))]
pub use host::Lock;

/// The same for tests.
#[cfg(not(port))]
mod host {
    extern crate std;
    use core::cell::RefCell;

    pub struct Lock<T>(std::sync::Mutex<RefCell<T>>);
    impl<T> Lock<T> {
        pub const fn new(t: RefCell<T>) -> Self {
            Lock(std::sync::Mutex::new(t))
        }
        pub fn lock<R>(&self, f: impl FnOnce(&RefCell<T>) -> R) -> R {
            f(&self.0.lock().unwrap())
        }
    }
}

/// One of the memories.
pub struct Shared<T: 'static>(pub &'static Lock<T>);

impl<T> Clone for Shared<T> {
    fn clone(&self) -> Self {
        *self
    }
}
impl<T> Copy for Shared<T> {}

pub const fn share<T>(t: T) -> Lock<T> {
    Lock::new(RefCell::new(t))
}

impl<T> Shared<T> {
    fn with<R>(&self, f: impl FnOnce(&mut T) -> R) -> R {
        self.0.lock(|c: &RefCell<T>| f(&mut c.borrow_mut()))
    }
}

impl<T: MirrorChip> MirrorChip for Shared<T> {
    fn probe(&mut self) -> bool {
        self.with(|m| m.probe())
    }
    fn read(&mut self, offset: u32, buf: &mut [u8]) -> Result<(), StorageError> {
        self.with(|m| m.read(offset, buf))
    }
    fn write(&mut self, offset: u32, data: &[u8]) -> Result<(), StorageError> {
        self.with(|m| m.write(offset, data))
    }
    fn erase_sector(&mut self, sector: u32) -> Result<(), StorageError> {
        self.with(|m| m.erase_sector(sector))
    }
    fn protect(&mut self, on: bool) -> Result<(), StorageError> {
        self.with(|m| m.protect(on))
    }
    fn wear(&mut self, f: &mut dyn FnMut(&mut Wear)) {
        self.with(|m| m.wear(f));
    }
}

/// The firmware's place on it.
impl<T: MirrorChip> Slot for Shared<T> {
    fn read(&mut self, at: u32, buf: &mut [u8]) -> bool {
        MirrorChip::read(self, IMAGE_AT + at, buf).is_ok()
    }
    fn replace(&mut self, sector: u32, data: &[u8; SECTOR]) -> bool {
        const FIRST: u32 = IMAGE_AT / SECTOR as u32;
        crate::watchdog::progress();
        self.erase_sector(FIRST + sector).is_ok()
            && self.write(IMAGE_AT + sector * SECTOR as u32, data).is_ok()
    }
    fn wrong(&mut self, sector: u32) {
        let at = IMAGE_AT / SECTOR as u32 + sector;
        self.wear(&mut |w| w.note(at, Kind::Wrong));
    }
}

/// Where a new firmware waits.
impl<P: NorPort + Send> PageFlash for Shared<Nor<P>> {
    fn read(&self, at: u32, buf: &mut [u8]) -> bool {
        self.with(|m| m.page_read(at, buf))
    }
    fn program(&self, at: u32, quad: &[u8; QUAD]) -> bool {
        self.with(|m| m.page_program(at, quad))
    }
    fn erase(&self, page: u32) -> bool {
        self.with(|m| m.page_erase(page))
    }
}

impl<P: NorPort> Outside for Shared<Nor<P>> {
    fn wipe(&mut self, each: &mut dyn FnMut()) -> Wiped {
        self.with(|m| m.wipe_sectors(&OWN_SECTORS, each))
    }
}
impl<S: SpiPort> Outside for Shared<M95p32<S>> {
    fn wipe(&mut self, each: &mut dyn FnMut()) -> Wiped {
        self.with(|m| m.0.wipe_sectors(&OWN_SECTORS, each))
    }
}

/// Install a firmware that waits on the flash, if there is one.  For the
/// start, before the key store is opened.
pub fn install<F, A, B>(
    (flash, a, b): (&mut Shared<F>, &mut Shared<A>, &mut Shared<B>),
    running: &[u8],
    keys: &[Key],
    locked: bool,
    pause: &mut dyn FnMut(),
) -> Outcome
where
    F: MirrorChip,
    A: MirrorChip,
    B: MirrorChip,
    Shared<F>: PageFlash,
{
    let Some(running) = running.first_chunk::<HEADER>() else {
        return Outcome::Nothing;
    };
    if !flash.probe() {
        return Outcome::Nothing;
    }
    if !locked {
        // They may still be protected from before.  A chip that stays so
        // fails to take the image.
        for m in [a as &mut dyn MirrorChip, b] {
            let _ = m.probe() && m.protect(false).is_ok();
        }
    }
    let waiting = *flash;
    outside::install(
        &waiting,
        &mut [flash, a, b],
        keys,
        running,
        locked,
        pause,
        &mut crate::watchdog::progress,
    )
}

/// The daily look at the three copies of the running firmware, a sector at
/// a time, and the repair of those that differ from it.
pub struct FirmwareCheck {
    memory: usize,
    sector: u32,
    /// The running copy, in RAM, still has its signed hash.  Looked at once
    /// a round, before the first repair: it must not spread damage.
    sound: Option<bool>,
    /// A sector stayed wrong.
    failed: [bool; 3],
    /// As the last whole round found them.
    pub bad: [bool; 3],
}

/// The image in the working memory, read in large parts (see
/// `port::read_image`).
struct Running<'a>(&'a [u8]);

impl PageFlash for Running<'_> {
    fn read(&self, at: u32, buf: &mut [u8]) -> bool {
        let from = self.0.get(at as usize..).and_then(|s| s.get(..buf.len()));
        from.map(|s| super::read_image(s, buf)).is_some()
    }
    fn program(&self, _: u32, _: &[u8; QUAD]) -> bool {
        false
    }
    fn erase(&self, _: u32) -> bool {
        false
    }
}

impl FirmwareCheck {
    pub const NEW: Self = FirmwareCheck {
        memory: 0,
        sector: 0,
        sound: None,
        failed: [false; 3],
        bad: [false; 3],
    };

    /// `true`: that was the last one.
    pub fn step(
        &mut self,
        memories: &mut [&mut dyn Slot; 3],
        running: &[u8],
        locked: bool,
    ) -> bool {
        let Some(h) = running.first_chunk().and_then(outside::parse) else {
            return true;
        };
        if running.len() < h.len() as usize {
            return true;
        }
        let running = &Running(running);
        let c = self.memory;
        let slot = &mut *memories[c];
        if !outside::same_as(slot, running, h.len(), self.sector) {
            slot.wrong(self.sector);
            let fixed = !(c > 0 && locked)
                && self.is_sound(running, &h)
                && outside::restore(slot, running, h.len(), self.sector);
            self.failed[c] |= !fixed;
        }
        self.sector += 1;
        if self.sector * (SECTOR as u32) < h.len() {
            return false;
        }
        (self.memory, self.sector) = (c + 1, 0);
        if self.memory < memories.len() {
            return false;
        }
        *self = FirmwareCheck {
            bad: self.failed,
            ..Self::NEW
        };
        true
    }

    fn is_sound(&mut self, running: &Running<'_>, h: &Header) -> bool {
        *self
            .sound
            .get_or_insert_with(|| content_matches(running, 0, h))
    }
}

#[cfg(test)]
#[path = "outside_tests.rs"]
mod tests;
