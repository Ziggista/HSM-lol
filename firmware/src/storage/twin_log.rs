//! A second copy of the counter log.
//!
//! The log (`retry_counter`) holds the PIN retry counters and the keystore
//! anchor.  Damage to its anchor would lock the whole key store, and the
//! external chips must not hold it: an old copy put back would bring back
//! spent PIN tries.  So its second copy is on internal flash too.
//!
//! [`TwinLog`] writes both copies, first `a`, then `b`, and reads `a`.
//! [`TwinLog::open`] first settles any difference: every slot of the log is
//! self-checking (a header, or a record bound to its sector's sequence
//! number), so the valid slot of the two is taken.  A slot where only `a` is
//! written and torn, or only `a` got the last record, is a power cut: a
//! whole record is kept, a torn one dropped, as the log itself would.

use pico2hsm_core::error::StorageError;

use super::retry_counter::{slot_header_seq, slot_record_valid, CounterFlash, SLOT_SIZE};

const SECTOR: usize = pico2hsm_core::flash::SECTOR_SIZE;
const BLANK: [u8; SLOT_SIZE] = [0xFF; SLOT_SIZE];

/// See the module docs.
pub struct TwinLog<A, B> {
    a: A,
    b: B,
    repaired: u16,
}

impl<A: CounterFlash, B: CounterFlash> TwinLog<A, B> {
    /// Settle and repair the two copies of `sectors` sectors each.
    pub fn open(a: A, b: B, sectors: u32) -> Self {
        let mut t = TwinLog { a, b, repaired: 0 };
        for s in 0..sectors {
            // A copy that cannot be repaired leaves the other as it is.
            let _ = t.settle(s);
        }
        t
    }

    /// Sectors where [`Self::open`] found damage and repaired it.
    pub fn repaired(&self) -> u16 {
        self.repaired
    }

    fn slots(&mut self, at: u32) -> Result<[[u8; SLOT_SIZE]; 2], StorageError> {
        let mut s = [BLANK; 2];
        self.a.read(at, &mut s[0])?;
        self.b.read(at, &mut s[1])?;
        Ok(s)
    }

    /// The right content of a slot, and whether taking it repairs damage.
    fn pick(
        x: [u8; SLOT_SIZE],
        y: [u8; SLOT_SIZE],
        ok: impl Fn(&[u8; SLOT_SIZE]) -> bool,
    ) -> ([u8; SLOT_SIZE], bool) {
        if x == y {
            return (x, false);
        }
        match (ok(&x), ok(&y)) {
            (true, false) => (x, y != BLANK),
            (false, true) => (y, true),
            (true, true) => (x, false),
            (false, false) if x == BLANK || y == BLANK => (BLANK, false),
            (false, false) => {
                // Both damaged: cells that lost charge read 1, cells that
                // gained it read 0.
                let and = core::array::from_fn(|i| x[i] & y[i]);
                let or = core::array::from_fn(|i| x[i] | y[i]);
                if ok(&and) {
                    (and, true)
                } else if ok(&or) {
                    (or, true)
                } else {
                    (x, false)
                }
            }
        }
    }

    fn settle(&mut self, sector: u32) -> Result<(), StorageError> {
        let base = sector * SECTOR as u32;
        let [ha, hb] = self.slots(base)?;
        // The newer header names the sector's content.
        let (header, mut damage) = match (slot_header_seq(&ha), slot_header_seq(&hb)) {
            (Some(p), Some(q)) => (if q > p { hb } else { ha }, false),
            _ => Self::pick(ha, hb, |h| slot_header_seq(h).is_some()),
        };
        let Some(seq) = slot_header_seq(&header) else {
            return Ok(()); // not in use: the log ignores it and erases it first
        };
        let mut image = [0xFFu8; SECTOR];
        image[..SLOT_SIZE].copy_from_slice(&header);
        let mut differ = [ha != header, hb != header];
        for i in 1..SECTOR / SLOT_SIZE {
            let [x, y] = self.slots(base + (i * SLOT_SIZE) as u32)?;
            let (s, d) = Self::pick(x, y, |r| slot_record_valid(seq, r));
            image[i * SLOT_SIZE..][..SLOT_SIZE].copy_from_slice(&s);
            damage |= d;
            differ[0] |= x != s;
            differ[1] |= y != s;
        }
        if differ[0] {
            Self::rewrite(&mut self.a, sector, &image)?;
        }
        if differ[1] {
            Self::rewrite(&mut self.b, sector, &image)?;
        }
        if damage {
            self.repaired = self.repaired.saturating_add(1);
        }
        Ok(())
    }

    fn rewrite<F: CounterFlash>(
        f: &mut F,
        sector: u32,
        image: &[u8; SECTOR],
    ) -> Result<(), StorageError> {
        let base = sector * SECTOR as u32;
        f.erase_sector(sector)?;
        // The header last, as the log commits a sector.
        for (i, p) in image.chunks(256).enumerate().rev() {
            if p.iter().any(|&x| x != 0xFF) {
                f.program(base + (i * 256) as u32, p)?;
            }
        }
        Ok(())
    }
}

impl<A: CounterFlash, B: CounterFlash> CounterFlash for TwinLog<A, B> {
    fn read(&mut self, offset: u32, buf: &mut [u8]) -> Result<(), StorageError> {
        self.a.read(offset, buf)
    }
    fn program(&mut self, offset: u32, data: &[u8]) -> Result<(), StorageError> {
        let r = self.a.program(offset, data);
        // One good copy is enough; the other is repaired at the next boot.
        let _ = self.b.program(offset, data);
        r
    }
    fn erase_sector(&mut self, sector: u32) -> Result<(), StorageError> {
        let r = self.a.erase_sector(sector);
        let _ = self.b.erase_sector(sector);
        r
    }
}
