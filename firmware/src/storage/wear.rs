//! What a memory chip's driver counts while it works: the raw numbers
//! behind `health_log`.  In RAM only, and small; `health_log` adds them to
//! what the memories keep, about once a day.

use heapless::Vec;

/// Sectors that are counted one by one: the key store, the firmware, the
/// health records and, on the 64 MB flash, the waiting update.
pub const TRACKED: usize = 1280;
/// Slow erases are kept in steps of this many ms.
pub const SLOW_MS: u32 = 2;

/// What happened to a sector.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum Kind {
    /// It didn't come back blank.
    EraseFailed = 1,
    /// It didn't read back as written.
    WriteFailed = 2,
    /// It no longer holds what was written there.
    Wrong = 3,
    /// The chip put one wrong bit right while reading.
    OneBit = 4,
    /// The same with two bits of 16 bytes: the most it can do.
    TwoBits = 5,
    /// The chip found more wrong bits than it can put right.
    ThreeBits = 6,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Note {
    pub sector: u16,
    pub kind: Kind,
    /// It is in the map already.
    pub mapped: bool,
}

/// Since they were last taken.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Sums {
    /// Of 256 bytes on the flash, 512 on the backups.
    pub pages: u32,
    pub erases: u32,
    pub erase_us: u64,
    pub slowest_us: u32,
    /// By [`Kind`], from 1.
    pub events: [u16; 6],
}

#[derive(Clone)]
pub struct Wear {
    /// Erase cycles: see [`Wear::cycle`].
    cycles: [u8; TRACKED],
    /// The slowest erases: sector, steps of [`SLOW_MS`].
    slow: [(u16, u8); 8],
    notes: Vec<Note, 16>,
    /// One bit for each sector that an erase or write failed on: unlike the
    /// notes these never run out of room.
    failed: [u8; TRACKED / 8],
    sums: Sums,
}

impl Wear {
    pub const NEW: Self = Wear {
        cycles: [0; TRACKED],
        slow: [(0, 0); 8],
        notes: Vec::new(),
        failed: [0; TRACKED / 8],
        sums: Sums {
            pages: 0,
            erases: 0,
            erase_us: 0,
            slowest_us: 0,
            events: [0; 6],
        },
    };

    /// `us`: how long it took, 0 if that says nothing about this chip.
    pub fn erased(&mut self, sector: u32, us: u32) {
        let s = &mut self.sums;
        s.erases = s.erases.saturating_add(1);
        s.erase_us = s.erase_us.saturating_add(us.into());
        s.slowest_us = s.slowest_us.max(us);
        self.cycle(sector);
        let steps = (us / 1000 / SLOW_MS).min(255) as u8;
        let at = match self.slow.iter().position(|s| u32::from(s.0) == sector) {
            Some(i) => Some(i),
            None => (0..self.slow.len()).min_by_key(|&i| self.slow[i].1),
        };
        if let Some(s) = at.map(|i| &mut self.slow[i]).filter(|s| s.1 < steps) {
            *s = (sector as u16, steps);
        }
    }

    /// One of those that the data sheet promises so many of.  On the flash
    /// an erase is one; on the backups so is writing a page, which erases it
    /// first (ST's AN5866).
    pub fn cycle(&mut self, sector: u32) {
        if let Some(n) = self.cycles.get_mut(sector as usize) {
            *n = n.saturating_add(1);
        }
    }

    pub fn wrote(&mut self, pages: u32) {
        self.sums.pages = self.sums.pages.saturating_add(pages);
    }

    /// The sums count all of them, the notes the first few.
    pub fn note(&mut self, sector: u32, kind: Kind) {
        let n = &mut self.sums.events[kind as usize - 1];
        *n = n.saturating_add(1);
        if matches!(kind, Kind::EraseFailed | Kind::WriteFailed) {
            if let Some(b) = self.failed.get_mut(sector as usize / 8) {
                *b |= 1 << (sector % 8);
            }
        }
        let sector = sector as u16;
        if !self
            .notes
            .iter()
            .any(|n| (n.sector, n.kind, n.mapped) == (sector, kind, false))
        {
            let _ = self.notes.push(Note {
                sector,
                kind,
                mapped: false,
            });
        }
    }

    pub fn noted(&self) -> bool {
        !self.notes.is_empty()
    }

    /// Cycles of `sector`, its slowest in steps, and whether it failed,
    /// since the last time.
    pub fn take(&mut self, sector: usize) -> (u8, u8, bool) {
        let n = self.cycles.get_mut(sector).map_or(0, core::mem::take);
        let slow = self.slow.iter_mut().find(|s| usize::from(s.0) == sector);
        let slow = slow.map_or(0, |s| core::mem::take(&mut s.1));
        let failed = self.failed.get_mut(sector / 8).is_some_and(|b| {
            let was = *b & 1 << (sector % 8) != 0;
            *b &= !(1 << (sector % 8));
            was
        });
        (n, slow, failed)
    }

    /// The notes about `sector` that aren't in the map yet.
    pub fn map_notes(&mut self, sector: usize, mut f: impl FnMut(Kind)) {
        for n in &mut self.notes {
            if usize::from(n.sector) == sector && !n.mapped {
                n.mapped = true;
                f(n.kind);
            }
        }
    }

    /// The sums, and the notes that are in the map.
    pub fn take_sums(&mut self, mut f: impl FnMut(Note)) -> Sums {
        self.notes.retain(|n| {
            // One beyond the tracked sectors is in no map.
            let done = n.mapped || usize::from(n.sector) >= TRACKED;
            if done {
                f(*n);
            }
            !done
        });
        core::mem::take(&mut self.sums)
    }
}
