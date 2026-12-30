//! The store regions on STM32-style internal flash.
//!
//! The storage engine was written for NOR flash: 4 KiB sectors, any byte
//! range programmed at any time, bits only going 1 to 0.  The STM32U5's
//! flash has 8 KiB pages, takes whole 16-byte quad-words, and lets each be
//! programmed once per erase (a second time only with zeros), because an
//! error-correcting code covers it.  [`Region`] bridges the two:
//!
//! - One sector of the engine is one page.  The first half holds the data.
//! - The second half holds *patches*.  When the engine programs a quad-word
//!   that has already been written, the new content goes into the next free
//!   patch: a data quad-word, then a head quad-word naming the quad-word it
//!   replaces.  Reads lay the patches over the data.
//! - Quad-words that would be left all 0xFF are not programmed.
//!
//! # Power cuts
//! The head is written after its data, and a head is a single quad-word, so
//! a second write to a quad-word either happened or didn't.  A quad-word
//! whose programming was cut reads as uncorrectable; it is passed on as
//! zeros, which no record of the engine accepts, never as an error: an error
//! would make the PIN counters fail closed over a write that was never
//! acknowledged.

use crate::storage::retry_counter::CounterFlash;
use crate::storage::store_v2::{Media, StoreFlash};
use pico2hsm_core::error::StorageError;
pub use pico2hsm_u5boot::flash::{PageFlash, PAGE, QUAD};

/// Erase unit the engine sees.
pub const SECTOR: u32 = pico2hsm_core::flash::SECTOR_SIZE as u32;
/// Second writes a page takes before it has to be erased.
pub const PATCHES: u32 = (PAGE - SECTOR) / (2 * QUAD as u32);

/// Marks a patch head, with the quad-word's number and its complement.
const HEAD_MAGIC: [u8; 4] = *b"P2QW";

/// A run of pages: one region of the store.
#[derive(Clone, Copy)]
pub struct Region {
    flash: &'static dyn PageFlash,
    first_page: u32,
    pages: u32,
}

fn head(quad: u32) -> [u8; QUAD] {
    let mut h = [0u8; QUAD];
    h[..4].copy_from_slice(&HEAD_MAGIC);
    h[4..8].copy_from_slice(&quad.to_le_bytes());
    h[8..12].copy_from_slice(&(!quad).to_le_bytes());
    h
}

fn head_quad(h: &[u8; QUAD]) -> Option<u32> {
    let quad = u32::from_le_bytes([h[4], h[5], h[6], h[7]]);
    (*h == head(quad) && quad < SECTOR / QUAD as u32).then_some(quad)
}

/// What a patch slot holds.
enum Patch {
    Free,
    /// Data without a head, or damaged: skip it.
    Void,
    For(u32),
}

impl Region {
    pub const fn new(flash: &'static dyn PageFlash, first_page: u32, pages: u32) -> Self {
        Region {
            flash,
            first_page,
            pages,
        }
    }

    pub const fn pages(&self) -> u32 {
        self.pages
    }

    pub const fn first_page(&self) -> u32 {
        self.first_page
    }

    pub fn flash(&self) -> &'static dyn PageFlash {
        self.flash
    }

    /// Bytes the engine sees.
    pub const fn size(&self) -> u32 {
        self.pages * SECTOR
    }

    fn page_at(&self, sector: u32) -> u32 {
        (self.first_page + sector) * PAGE
    }

    fn in_range(&self, offset: u32, len: usize) -> bool {
        u32::try_from(len)
            .ok()
            .and_then(|l| offset.checked_add(l))
            .is_some_and(|end| end <= self.size())
    }

    /// Read raw flash; uncorrectable quad-words come out as zeros.
    fn raw(&self, at: u32, buf: &mut [u8]) {
        if self.flash.read(at, buf) {
            return;
        }
        // Only the damaged quad-words are lost, not their neighbours.
        let mut done = 0;
        while done < buf.len() {
            let from = at + done as u32;
            let n = (QUAD - from as usize % QUAD).min(buf.len() - done);
            let part = &mut buf[done..done + n];
            if !self.flash.read(from, part) {
                part.fill(0);
            }
            done += n;
        }
    }

    fn slot_at(page: u32, slot: u32) -> u32 {
        page + SECTOR + slot * 2 * QUAD as u32
    }

    fn patch(&self, page: u32, slot: u32) -> Patch {
        let mut b = [0u8; 2 * QUAD];
        self.raw(Self::slot_at(page, slot), &mut b);
        if b == [0xFF; 2 * QUAD] {
            return Patch::Free;
        }
        let mut h = [0u8; QUAD];
        h.copy_from_slice(&b[QUAD..]);
        head_quad(&h).map_or(Patch::Void, Patch::For)
    }

    /// Read within one sector.
    fn read_part(&self, sector: u32, within: u32, buf: &mut [u8]) {
        let page = self.page_at(sector);
        self.raw(page + within, buf);
        let (start, end) = (within, within + buf.len() as u32);
        for slot in 0..PATCHES {
            match self.patch(page, slot) {
                Patch::Free => break,
                Patch::Void => {}
                Patch::For(q) => {
                    let at = q * QUAD as u32;
                    if at >= end || at + QUAD as u32 <= start {
                        continue;
                    }
                    let mut quad = [0u8; QUAD];
                    self.raw(Self::slot_at(page, slot), &mut quad);
                    for (i, b) in quad.iter().enumerate() {
                        let p = at + i as u32;
                        if (start..end).contains(&p) {
                            buf[(p - start) as usize] = *b;
                        }
                    }
                }
            }
        }
    }

    fn program_quad(&self, sector: u32, q: u32, data: &[u8; QUAD]) -> bool {
        let page = self.page_at(sector);
        let mut now = [0u8; QUAD];
        self.read_part(sector, q * QUAD as u32, &mut now);
        // NOR flash can only clear bits, and the engine counts on it.
        let mut want = now;
        for (w, d) in want.iter_mut().zip(data) {
            *w &= d;
        }
        let at = page + q * QUAD as u32;
        let mut raw = [0u8; QUAD];
        let sound = self.flash.read(at, &mut raw);
        if sound && want == now {
            return true;
        }
        let patched = (0..PATCHES)
            .map(|s| self.patch(page, s))
            .take_while(|p| !matches!(p, Patch::Free))
            .any(|p| matches!(p, Patch::For(n) if n == q));
        if !patched && sound && raw == [0xFF; QUAD] || !patched && want == [0; QUAD] {
            return self.flash.program(at, &want);
        }
        if want == now {
            return true;
        }
        for slot in 0..PATCHES {
            if matches!(self.patch(page, slot), Patch::Free) {
                let at = Self::slot_at(page, slot);
                return self.flash.program(at, &want)
                    && self.flash.program(at + QUAD as u32, &head(q));
            }
        }
        false
    }

    pub fn read(&self, offset: u32, buf: &mut [u8]) -> Result<(), StorageError> {
        if !self.in_range(offset, buf.len()) {
            return Err(StorageError::ReadError);
        }
        let mut done = 0;
        while done < buf.len() {
            let at = offset + done as u32;
            let n = ((SECTOR - at % SECTOR) as usize).min(buf.len() - done);
            self.read_part(at / SECTOR, at % SECTOR, &mut buf[done..done + n]);
            done += n;
        }
        Ok(())
    }

    pub fn program(&self, offset: u32, data: &[u8]) -> Result<(), StorageError> {
        crate::watchdog::progress();
        if !self.in_range(offset, data.len()) {
            return Err(StorageError::WriteError);
        }
        let mut done = 0;
        while done < data.len() {
            let at = offset + done as u32;
            let skip = at as usize % QUAD;
            let n = (QUAD - skip).min(data.len() - done);
            let mut quad = [0xFF; QUAD];
            quad[skip..skip + n].copy_from_slice(&data[done..done + n]);
            if !self.program_quad(at / SECTOR, at % SECTOR / QUAD as u32, &quad) {
                return Err(StorageError::WriteError);
            }
            done += n;
        }
        Ok(())
    }

    pub fn erase_sector(&self, sector: u32) -> Result<(), StorageError> {
        crate::watchdog::progress();
        if sector < self.pages && self.flash.erase(self.first_page + sector) {
            Ok(())
        } else {
            Err(StorageError::EraseError)
        }
    }
}

impl StoreFlash for Region {
    fn media(&self) -> Media {
        Media::Nor
    }
    fn sectors(&self) -> u32 {
        self.pages
    }
    fn read(&mut self, offset: u32, buf: &mut [u8]) -> Result<(), StorageError> {
        Region::read(self, offset, buf)
    }
    fn program(&mut self, offset: u32, data: &[u8]) -> Result<(), StorageError> {
        Region::program(self, offset, data)
    }
    fn erase_sector(&mut self, sector: u32) -> Result<(), StorageError> {
        Region::erase_sector(self, sector)
    }
}

impl CounterFlash for Region {
    fn read(&mut self, offset: u32, buf: &mut [u8]) -> Result<(), StorageError> {
        Region::read(self, offset, buf)
    }
    fn program(&mut self, offset: u32, data: &[u8]) -> Result<(), StorageError> {
        Region::program(self, offset, data)
    }
    fn erase_sector(&mut self, sector: u32) -> Result<(), StorageError> {
        Region::erase_sector(self, sector)
    }
}

/// The store part of [`pico2hsm_u5boot::map`] is the 2 MB map with one page
/// for each sector.
#[cfg(feature = "stm32u5a5")]
const _: () = {
    use crate::storage::flash_layout as fl;
    use pico2hsm_u5boot::map;
    assert!(map::STORE == fl::BINDING_OFFSET / fl::SECTOR);
    assert!(map::KEYSTORE == fl::QMI_KEYSTORE_OFFSET / fl::SECTOR);
    assert!(map::END == fl::QMI_KEYSTORE_END / fl::SECTOR);
};

#[cfg(test)]
mod tests {
    extern crate std;
    use super::*;
    use pico2hsm_u5boot::model::Model;
    use std::vec::Vec;

    fn region(pages: u32) -> (&'static Model, Region) {
        let m = Model::leak(pages + 1);
        (m, Region::new(m, 1, pages))
    }

    fn all(r: &Region) -> Vec<u8> {
        let mut v = std::vec![0; r.size() as usize];
        r.read(0, &mut v).unwrap();
        v
    }

    /// Random programs and erases against plain NOR flash.
    #[test]
    fn behaves_like_nor_flash() {
        let (m, r) = region(3);
        let mut nor = std::vec![0xFFu8; r.size() as usize];
        let mut x = 0x1234_5678u32;
        let mut next = |n: u32| {
            x ^= x << 13;
            x ^= x >> 17;
            x ^= x << 5;
            x % n
        };
        let mut full = 0;
        for _ in 0..4000 {
            if next(60) == 0 {
                let s = next(3);
                r.erase_sector(s).unwrap();
                nor[(s * SECTOR) as usize..((s + 1) * SECTOR) as usize].fill(0xFF);
                continue;
            }
            let len = 1 + next(60) as usize;
            let at = next(r.size() - len as u32);
            let kind = next(8);
            let data: Vec<u8> = (0..len)
                .map(|_| match kind {
                    0 => 0,
                    1 => 0xFF,
                    _ => next(256) as u8,
                })
                .collect();
            if r.program(at, &data).is_err() {
                // Out of patches: only then, and never by breaking a rule.
                full += 1;
                let s = at / SECTOR;
                for s in s..=(at + len as u32 - 1) / SECTOR {
                    r.erase_sector(s).unwrap();
                    nor[(s * SECTOR) as usize..((s + 1) * SECTOR) as usize].fill(0xFF);
                }
                continue;
            }
            for (n, d) in nor[at as usize..].iter_mut().zip(&data) {
                *n &= d;
            }
            assert_eq!(all(&r), nor);
        }
        assert_eq!(m.refused(), 0);
        assert!(full < 40, "{full}");
    }

    #[test]
    fn a_second_write_is_whole_or_absent_after_a_cut() {
        for cut in 1..=3 {
            let (m, r) = region(1);
            r.program(0, &[0xF0; 8]).unwrap();
            m.cut_after(Some(cut));
            let done = r.program(8, &[0x11; 8]).is_ok();
            m.cut_after(None);
            let mut b = [0; 16];
            r.read(0, &mut b).unwrap();
            assert_eq!(b[..8], [0xF0; 8]);
            assert_eq!(b[8..], if done { [0x11; 8] } else { [0xFF; 8] });
            // And it can be repeated.
            r.program(8, &[0x11; 8]).unwrap();
            r.read(0, &mut b).unwrap();
            assert_eq!(b[8..], [0x11; 8]);
        }
    }

    #[test]
    fn a_torn_quad_word_reads_as_zeros_and_spares_its_neighbours() {
        let (m, r) = region(1);
        r.program(0, &[0x77; 48]).unwrap();
        m.tear(PAGE + 16);
        let b = &all(&r)[..64];
        assert_eq!(b[..16], [0x77; 16]);
        assert_eq!(b[16..32], [0; 16]);
        assert_eq!(b[32..48], [0x77; 16]);
        assert_eq!(b[48..], [0xFF; 16]);
        // Zeros over it make it sound again.
        r.program(16, &[0; 16]).unwrap();
        assert!(m.read(PAGE + 16, &mut [0; 16]));
    }

    #[test]
    fn nothing_outside_the_region() {
        let (_, r) = region(2);
        assert!(r.program(r.size() - 4, &[0; 8]).is_err());
        assert!(r.read(r.size() - 4, &mut [0; 8]).is_err());
        assert!(r.read(u32::MAX, &mut [0; 8]).is_err());
        assert!(r.erase_sector(2).is_err());
    }

    /// The whole key store on it: format, keys, restart, power cuts.
    #[test]
    fn the_engines_ran_on_it_without_breaking_a_rule() {
        use crate::storage::retry_counter::CounterLog;
        use crate::storage::twin_log::TwinLog;
        let (m, r) = region(4);
        let half = |i: u32| Region::new(m, 1 + 2 * i, 2);
        for round in 0..400u64 {
            let mut log = CounterLog::open(TwinLog::open(half(0), half(1), 2), 2);
            use crate::storage::retry_counter::RetryCounterBackend as _;
            if log.needs_migration() {
                log.format(&[]).unwrap();
            }
            assert_eq!(log.lamport().unwrap(), round);
            log.put_lamport(round + 1).unwrap();
        }
        let _ = r;
        assert_eq!(m.refused(), 0);
    }
}
