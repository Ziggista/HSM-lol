//! The same for a chip whose firmware is outside: three memories hold it
//! (the flash, backup A, backup B), and it runs from RAM.
//!
//! **The loader** ([`start`]) takes them in that order.  It copies an image
//! into RAM and checks the copy, never the memory: what has been checked is
//! then what runs, whatever a chip answers the second time.  That RAM is
//! outside too, so the image's first part, the core, goes into memory inside
//! the chip and is checked there; the core checks the rest as it is used
//! (stm32h7/inside).  The loader writes nothing but the version log.
//!
//! **The firmware** installs a new image ([`install`]), because it runs from
//! RAM and can replace every copy of itself: backup A, backup B, the flash.
//! So at every moment one memory holds a whole image.  The waiting image
//! stays until all is done, and an install that a power cut stopped goes on
//! at the next start.
//!
//! The lowest accepted version goes up when the new image has **started from
//! the flash**, the last place to get it, so it never shuts out the only
//! copies there are.

use crate::flash::{PageFlash, PAGE, QUAD};
use crate::image::{content_matches, signer, Header, Key, CHIP_H7, HEADER};
use crate::install::Refused;
use crate::version::single;

/// Internal flash: 8 pages of 8 KiB.
pub const LOADER_PAGES: u32 = 6;
pub const VERSION: u32 = 6;
/// The firmware's: a wipe that isn't finished.
pub const WIPE: u32 = 7;
pub const PAGES: u32 = 8;

/// Where each memory has the image, and the most it may take.
pub const IMAGE_AT: u32 = 1 << 20;
pub const IMAGE_MAX: u32 = 1 << 20;
/// What comes after the header, the core, runs from memory inside the chip:
/// as much as `inside.py` may use.
pub const CORE_MAX: usize = (128 << 10) - HEADER;
/// Where a new one waits, on the flash only, in [`PAGE`]s of the flash.
pub const STAGING: u32 = (4 << 20) / PAGE;
pub const STAGING_PAGES: u32 = IMAGE_MAX / PAGE;
pub const SECTOR: usize = 4096;

/// One memory's image area; offsets from its start.
pub trait Slot {
    fn read(&mut self, at: u32, buf: &mut [u8]) -> bool;
    /// Erase a sector of [`SECTOR`] bytes and write it.
    fn replace(&mut self, sector: u32, data: &[u8; SECTOR]) -> bool;
    /// A sector that was whole isn't any more: for whoever keeps count.
    fn wrong(&mut self, sector: u32) {
        let _ = sector;
    }
}

/// An image in RAM, for the checks.
pub struct InRam<'a>(pub &'a [u8]);

impl PageFlash for InRam<'_> {
    fn read(&self, at: u32, buf: &mut [u8]) -> bool {
        let from = self.0.get(at as usize..).and_then(|s| s.get(..buf.len()));
        from.map(|s| buf.copy_from_slice(s)).is_some()
    }
    fn program(&self, _: u32, _: &[u8; QUAD]) -> bool {
        false
    }
    fn erase(&self, _: u32) -> bool {
        false
    }
}

/// The same, with what comes after the header, the core, in other memory.
struct InTwo<'a> {
    core: &'a [u8],
    ram: &'a [u8],
}

impl PageFlash for InTwo<'_> {
    fn read(&self, at: u32, buf: &mut [u8]) -> bool {
        let at = at as usize;
        let Some(from) = self.ram.get(at..).and_then(|s| s.get(..buf.len())) else {
            return false;
        };
        for (i, (to, outside)) in buf.iter_mut().zip(from).enumerate() {
            let inside = (at + i).checked_sub(HEADER).and_then(|i| self.core.get(i));
            *to = *inside.unwrap_or(outside);
        }
        true
    }
    fn program(&self, _: u32, _: &[u8; QUAD]) -> bool {
        false
    }
    fn erase(&self, _: u32) -> bool {
        false
    }
}

pub fn parse(raw: &[u8; HEADER]) -> Option<Header> {
    Header::parse_for(CHIP_H7, raw, IMAGE_MAX)
}

fn checked(flash: &dyn PageFlash, page: u32, keys: &[Key]) -> Option<Header> {
    let mut raw = [0u8; HEADER];
    if !flash.read(page * PAGE, &mut raw) {
        return None;
    }
    parse(&raw)
        .filter(|h| signer(flash, page, h).is_some_and(|k| keys.contains(&k)))
        .filter(|h| content_matches(flash, page, h))
}

/// Twice, with a random delay in between, against a well-timed glitch.
fn good(flash: &dyn PageFlash, page: u32, keys: &[Key], pause: &mut dyn FnMut()) -> Option<Header> {
    let first = checked(flash, page, keys)?;
    pause();
    let second = core::hint::black_box(checked(flash, page, keys))?;
    (first == second).then_some(second)
}

fn load(slot: &mut dyn Slot, ram: &mut [u8], tick: &mut dyn FnMut()) -> bool {
    let Some(head) = ram.first_chunk_mut::<HEADER>() else {
        return false;
    };
    if !slot.read(0, head) {
        return false;
    }
    let Some(len) = parse(head).map(|h| h.len() as usize) else {
        return false;
    };
    let Some(rest) = ram.get_mut(HEADER..len) else {
        return false;
    };
    rest.chunks_mut(16 << 10).enumerate().all(|(i, c)| {
        tick();
        slot.read((HEADER + i * (16 << 10)) as u32, c)
    })
}

/// Find an image that may run and leave it in `ram`, and the part after its
/// header also in `core`, which is what was checked.  Also says from which of
/// `slots` it came: 0 is the flash.
pub fn start(
    slots: &mut [&mut dyn Slot],
    ram: &mut [u8],
    core: &mut [u8],
    internal: &dyn PageFlash,
    keys: &[Key],
    pause: &mut dyn FnMut(),
    tick: &mut dyn FnMut(),
) -> Result<(Header, usize), Refused> {
    let floor = single::floor(internal, VERSION);
    let mut why = Refused::NoImage;
    for (i, slot) in slots.iter_mut().enumerate() {
        tick();
        if !load(*slot, ram, tick) {
            continue;
        }
        tick();
        for (to, from) in core.iter_mut().zip(ram.iter().skip(HEADER)) {
            *to = *from;
        }
        let Some(h) = good(&InTwo { core, ram }, 0, keys, pause) else {
            continue;
        };
        // Read again, also against glitches.
        let again = single::floor(internal, VERSION);
        if h.security_version() < floor || h.security_version() < again {
            why = Refused::TooOld;
            continue;
        }
        if i == 0 && !single::raise(internal, VERSION, h.security_version()) {
            return Err(Refused::Flash);
        }
        return Ok((h, i));
    }
    Err(why)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Outcome {
    /// No image was waiting.
    Nothing,
    /// It is in place: restart.  Which of the three took it.
    Done([bool; 3]),
    /// It is what runs already, and is everywhere now: an install that had
    /// been cut short.  No restart.
    Finished([bool; 3]),
    /// The backups are locked, so it waits on.
    Locked,
    /// It may not run here; it is gone.
    Refused,
    /// No backup took it, so the flash was left alone; it is gone.
    Failed,
}

/// Sector `s` of the image of `len` bytes that starts at `first`.
fn sector_of(flash: &dyn PageFlash, first: u32, len: u32, s: u32) -> Option<[u8; SECTOR]> {
    let mut b = [0xFF; SECTOR];
    let at = s * SECTOR as u32;
    let n = len.saturating_sub(at).min(SECTOR as u32) as usize;
    flash.read(first + at, &mut b[..n]).then_some(b)
}

fn same(slot: &mut dyn Slot, s: u32, want: &[u8; SECTOR]) -> bool {
    let mut b = [0u8; SECTOR];
    slot.read(s * SECTOR as u32, &mut b) && b == *want
}

/// Put the waiting image into one memory, its header last.
fn put(slot: &mut dyn Slot, waiting: &dyn PageFlash, len: u32, tick: &mut dyn FnMut()) -> bool {
    let sectors = len.div_ceil(SECTOR as u32);
    let mut get = |s| {
        tick();
        sector_of(waiting, STAGING * PAGE, len, s)
    };
    if (0..sectors).all(|s| get(s).is_some_and(|b| same(slot, s, &b))) {
        return true;
    }
    slot.replace(0, &[0xFF; SECTOR])
        && (0..sectors)
            .rev()
            .all(|s| get(s).is_some_and(|b| slot.replace(s, &b) && same(slot, s, &b)))
}

/// Install what is waiting on the flash.  For the start of the firmware,
/// before anything else uses the memories.  `slots`: the flash, A, B.
/// `running`: the header of this very firmware.
pub fn install(
    waiting: &dyn PageFlash,
    slots: &mut [&mut dyn Slot; 3],
    keys: &[Key],
    running: &[u8; HEADER],
    locked: bool,
    pause: &mut dyn FnMut(),
    tick: &mut dyn FnMut(),
) -> Outcome {
    let mut raw = [0u8; HEADER];
    if !waiting.read(STAGING * PAGE, &mut raw) || parse(&raw).is_none() {
        return Outcome::Nothing;
    }
    if locked {
        return Outcome::Locked;
    }
    tick();
    let forget = |o| {
        waiting.erase(STAGING);
        o
    };
    let oldest = parse(running).map_or(0, |h| h.security_version());
    let new = good(waiting, STAGING, keys, pause);
    let Some(h) = new.filter(|h| h.security_version() >= oldest) else {
        return forget(Outcome::Refused);
    };
    let mut took = [false; 3];
    for i in [1, 2] {
        took[i] = put(slots[i], waiting, h.len(), tick);
    }
    // While the flash is being written a backup has to be whole.
    if !took[1] && !took[2] {
        return forget(Outcome::Failed);
    }
    took[0] = put(slots[0], waiting, h.len(), tick);
    forget(if h.raw == *running {
        Outcome::Finished(took)
    } else {
        Outcome::Done(took)
    })
}

/// Sector `s` of a memory's image is that of `running`, of `len` bytes.
pub fn same_as(slot: &mut dyn Slot, running: &dyn PageFlash, len: u32, s: u32) -> bool {
    sector_of(running, 0, len, s).is_some_and(|want| same(slot, s, &want))
}

/// Make it so.
pub fn restore(slot: &mut dyn Slot, running: &dyn PageFlash, len: u32, s: u32) -> bool {
    sector_of(running, 0, len, s).is_some_and(|want| slot.replace(s, &want) && same(slot, s, &want))
}

#[cfg(test)]
mod tests {
    extern crate std;
    use super::*;
    use crate::install::tests::{image_for, signer as make_signer, Signer};
    use crate::model::Model;
    use std::{vec, vec::Vec};

    /// Writes until the power goes, over all memories.
    struct Fuel(std::cell::Cell<Option<u32>>);

    struct Mem<'a> {
        bytes: Vec<u8>,
        dead: bool,
        fuel: &'a Fuel,
    }

    impl Slot for Mem<'_> {
        fn read(&mut self, at: u32, buf: &mut [u8]) -> bool {
            buf.copy_from_slice(&self.bytes[at as usize..][..buf.len()]);
            !self.dead
        }
        fn replace(&mut self, s: u32, data: &[u8; SECTOR]) -> bool {
            let to = &mut self.bytes[s as usize * SECTOR..][..SECTOR];
            let left = self.fuel.0.get();
            if self.dead || left == Some(0) {
                return false;
            }
            self.fuel.0.set(left.map(|n| n - 1));
            to.fill(0xFF);
            if left == Some(1) {
                to[..1000].copy_from_slice(&data[..1000]);
                return false;
            }
            to.copy_from_slice(data);
            true
        }
    }

    const LEN: usize = 20_000;
    const AREA: usize = 40_960;

    struct Rig<'a> {
        mem: [Mem<'a>; 3],
        inside: &'static Model,
        waiting: &'static Model,
        ram: Vec<u8>,
        core: Vec<u8>,
        key: Key,
    }

    impl<'a> Rig<'a> {
        fn new(fuel: &'a Fuel, key: Key, img: &[u8]) -> Self {
            let mem = || {
                let mut bytes = vec![0xFF; AREA];
                bytes[..img.len()].copy_from_slice(img);
                Mem {
                    bytes,
                    dead: false,
                    fuel,
                }
            };
            Rig {
                mem: [mem(), mem(), mem()],
                inside: Model::leak(PAGES),
                waiting: Model::leak(STAGING + 5),
                ram: [img, &vec![0; AREA - img.len()]].concat(),
                core: vec![0; 5_000],
                key,
            }
        }
        fn start(&mut self) -> Result<(u32, usize), Refused> {
            let [f, a, b] = &mut self.mem;
            let r = start(
                &mut [f, a, b],
                &mut self.ram,
                &mut self.core,
                self.inside,
                &[self.key],
                &mut || {},
                &mut || {},
            );
            r.map(|(h, i)| {
                assert_eq!(self.ram[..HEADER], h.raw);
                assert_eq!(self.ram[HEADER..][..5_000], self.core);
                (h.security_version(), i)
            })
        }
        fn wait(&mut self, img: &[u8]) {
            self.waiting.cut_after(None);
            for p in 0..5 {
                self.waiting.erase(STAGING + p);
            }
            for (i, q) in img.chunks(QUAD).enumerate() {
                let at = STAGING * PAGE + (i * QUAD) as u32;
                assert!(self.waiting.program(at, q.try_into().unwrap()));
            }
        }
        /// As the image in RAM.
        fn install(&mut self, locked: bool) -> Outcome {
            let running = self.ram.first_chunk().unwrap();
            let [f, a, b] = &mut self.mem;
            install(
                self.waiting,
                &mut [f, a, b],
                &[self.key],
                running,
                locked,
                &mut || {},
                &mut || {},
            )
        }
        fn holds(&self, img: &[u8]) -> [bool; 3] {
            [0, 1, 2].map(|i| self.mem[i].bytes[..img.len()] == *img)
        }
    }

    fn img(sk: &Signer, version: u32) -> Vec<u8> {
        image_for(CHIP_H7, sk, version, version as u8, LEN)
    }

    #[test]
    fn any_one_memory_starts_the_device() {
        let (sk, key) = make_signer(1);
        let good = img(&sk, 3);
        let fuel = Fuel(None.into());
        for have in 0..8usize {
            for how in 0..3 {
                let mut r = Rig::new(&fuel, key, &good);
                for c in (0..3).filter(|c| have & 1 << c == 0) {
                    match how {
                        0 => r.mem[c].dead = true,
                        1 => r.mem[c].bytes[9_000] ^= 1,
                        _ => r.mem[c].bytes.fill(0xFF),
                    }
                }
                let first = (0..3).find(|c| have & 1 << c != 0);
                let want = first.map(|c| (3, c)).ok_or(Refused::NoImage);
                assert_eq!(r.start(), want);
                // The version only goes up when the flash is good.
                let floor = single::floor(r.inside, VERSION);
                assert_eq!(floor, if have & 1 != 0 { 3 } else { 0 });
            }
        }
    }

    #[test]
    fn foreign_old_and_other_chips_images_are_passed_over() {
        let ((sk, key), (other, _)) = (make_signer(1), make_signer(2));
        let fuel = Fuel(None.into());
        let mut r = Rig::new(&fuel, key, &img(&sk, 5));
        assert_eq!(r.start(), Ok((5, 0)));
        for bad in [
            img(&other, 9),
            img(&sk, 4),
            image_for(crate::image::CHIP, &sk, 9, 9, LEN),
        ] {
            r.mem[0].bytes[..LEN].copy_from_slice(&bad);
            assert_eq!(r.start(), Ok((5, 1)));
        }
        for m in &mut r.mem {
            m.bytes[..LEN].copy_from_slice(&img(&sk, 4));
        }
        assert_eq!(r.start(), Err(Refused::TooOld));
    }

    #[test]
    fn what_counts_is_the_core_inside() {
        let (sk, key) = make_signer(1);
        let good_one = img(&sk, 3);
        let core = good_one[HEADER..][..5_000].to_vec();
        let ok =
            |core: &[u8], ram: &[u8]| good(&InTwo { core, ram }, 0, &[key], &mut || {}).is_some();
        assert!(ok(&core, &good_one));
        for at in [0, 2_500, 4_999] {
            let mut bad = core.clone();
            bad[at] ^= 1;
            assert!(!ok(&bad, &good_one), "{at}");
            // Outside, nothing looks at it any more, and nothing runs it.
            let mut outside = good_one.clone();
            outside[HEADER + at] ^= 1;
            assert!(ok(&core, &outside), "{at}");
        }
        let mut outside = good_one.clone();
        outside[HEADER + 5_000] ^= 1;
        assert!(!ok(&core, &outside));
    }

    #[test]
    fn an_install_survives_a_power_cut_anywhere() {
        let (sk, key) = make_signer(1);
        let (old, new) = (img(&sk, 3), img(&sk, 4));
        // Three memories, five sectors each and the header twice: at 19 only
        // the last step is missing.
        for cut in 0..=19 {
            let fuel = Fuel(None.into());
            let mut r = Rig::new(&fuel, key, &old);
            assert_eq!(r.start(), Ok((3, 0)));
            r.wait(&new);
            fuel.0.set(Some(cut));
            // No power for the last step, forgetting the image, either.
            r.waiting.cut_after(Some(0));
            r.install(false);
            fuel.0.set(None);
            r.waiting.cut_after(None);
            // Whatever happened, it starts, and the install goes on.
            let (running, _) = r.start().unwrap();
            let first = running == 3;
            let o = r.install(false);
            let want = if first {
                Outcome::Done
            } else {
                Outcome::Finished
            };
            assert_eq!(o, want([true; 3]), "{cut}");
            assert_eq!(r.holds(&new), [true; 3], "{cut}");
            assert_eq!(r.start(), Ok((4, 0)));
            assert_eq!(r.install(false), Outcome::Nothing);
        }
    }

    #[test]
    fn the_flash_is_not_touched_without_a_good_backup() {
        let (sk, key) = make_signer(1);
        let (old, new) = (img(&sk, 3), img(&sk, 4));
        let fuel = Fuel(None.into());
        let mut r = Rig::new(&fuel, key, &old);
        r.mem[1].dead = true;
        r.wait(&new);
        assert_eq!(r.install(true), Outcome::Locked);
        assert_eq!(r.holds(&old), [true; 3]);
        assert_eq!(r.install(false), Outcome::Done([true, false, true]));
        let mut r = Rig::new(&fuel, key, &old);
        (r.mem[1].dead, r.mem[2].dead) = (true, true);
        r.wait(&new);
        assert_eq!(r.install(false), Outcome::Failed);
        assert_eq!(r.holds(&old), [true; 3]);
        assert_eq!(r.start(), Ok((3, 0)));
    }

    #[test]
    fn what_the_loader_would_refuse_is_not_installed() {
        let ((sk, key), (other, _)) = (make_signer(1), make_signer(2));
        let old = img(&sk, 3);
        let fuel = Fuel(None.into());
        let mut r = Rig::new(&fuel, key, &old);
        let mut hurt = img(&sk, 4);
        hurt[9_000] ^= 1;
        for bad in [img(&other, 9), img(&sk, 2), hurt] {
            r.wait(&bad);
            assert_eq!(r.install(false), Outcome::Refused);
            assert_eq!(r.holds(&old), [true; 3]);
            assert_eq!(r.install(false), Outcome::Nothing);
        }
    }

    #[test]
    fn a_damaged_copy_is_restored_from_the_running_one() {
        let (sk, key) = make_signer(1);
        let good = img(&sk, 3);
        let fuel = Fuel(None.into());
        let mut r = Rig::new(&fuel, key, &good);
        r.mem[2].bytes[5_000] ^= 1;
        r.mem[2].bytes[19_999] ^= 1;
        let (ram, len) = (&InRam(&good), good.len() as u32);
        let fixed = [0, 1, 2, 3, 4]
            .map(|s| !same_as(&mut r.mem[2], ram, len, s) && restore(&mut r.mem[2], ram, len, s));
        assert_eq!(fixed, [false, true, false, false, true]);
        assert_eq!(r.holds(&good), [true; 3]);
    }
}
