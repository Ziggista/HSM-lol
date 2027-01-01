//! Three-copy key store: internal flash plus two external memory chips.
//!
//! [`Mirrored`] sits under the Storage V2 engine as its [`StoreFlash`].  The
//! internal flash is the working copy (reads never touch the chips, so core1
//! can read as before); every program and erase is repeated on both chips.
//!
//! # Error detection
//! Each copy of each 4 KiB sector has a [`Tag`]: a CRC-32 of the sector and
//! a generation that grows with every change.  The internal copy's tags are
//! an append-only log in the "spare" flash region ([`TagLog`]); each chip
//! keeps its own in its last sector.
//!
//! # Repair ([`Mirrored::scrub_step`]; at boot, on request, and when a read
//! fails)
//! - Internal copy matches its tag: it is right.  A chip that differs is
//!   rewritten from it.  So a swapped or rolled-back chip never outvotes the
//!   device's own flash.
//! - It does not match: a chip holding exactly the tagged content restores
//!   it; failing that a chip with a newer generation; failing that a bitwise
//!   majority of the three copies, if it matches the tag.
//! - Nothing matches: the internal copy is left as it is, and counted.  The
//!   engine's own MACs decide what of it is usable.
//!
//! The CRC only finds *accidental* damage.  Authenticity stays with the
//! layer above: objects are AES-GCM sealed, the journal carries HMACs, and
//! the anchor and PIN counters are never on the chips.
//!
//! # Power cuts
//! A change goes: internal content, internal tag, chip A, chip B; it is
//! acknowledged after that.  A cut before the internal tag puts the sector
//! back to its old content from a chip, as if the change had not begun (it
//! was never acknowledged).  A cut later leaves the internal copy right and
//! the chips are caught up at the next boot.
//!
//! # Locked chips ([`Mirrored::lock_copies`])
//! A person can freeze the chips' content with a switch.  The store goes on
//! without them, as with a chip that has failed: the first change leaves
//! them behind ([`Health::chip_ok`] goes false, which is no error), and the
//! scrub after unlocking catches them up.
//!
//! # Chip layout (the first 1 MiB of the chip)
//! ```text
//! sector 0..255   the keystore region, byte for byte
//! sector 255      page 0..5: tags, 51 per 512-byte page
//!                 page 5: the sealed binding block (aux)
//! ```

use pico2hsm_core::error::StorageError;

use super::retry_counter::CounterFlash;
use super::store_v2::{Media, StoreFlash};
use super::wear::{Kind, Wear};

const SECTOR: usize = pico2hsm_core::flash::SECTOR_SIZE;
/// Page of the external chips: a write never crosses one.
pub const PAGE: usize = 512;
/// Most sectors a chip mirrors.
pub const MAX_SECTORS: usize = 255;
/// Bytes a chip must have.
pub const CHIP_BYTES: u32 = 0x10_0000;
/// External chips.
pub const CHIPS: usize = 2;

const TAG_LEN: usize = 10;
const TAGS_PER_PAGE: usize = PAGE / TAG_LEN;
const TAG_BASE: u32 = (MAX_SECTORS * SECTOR) as u32;
/// Where a chip keeps the sealed binding block.
const AUX_BASE: u32 = TAG_BASE + 5 * PAGE as u32;
/// Longest [`StoreFlash::aux_write`].
pub const AUX_MAX: usize = PAGE;
const _: () = assert!(MAX_SECTORS <= 5 * TAGS_PER_PAGE);
const _: () = assert!(AUX_BASE as usize + AUX_MAX <= CHIP_BYTES as usize);

/// One external memory chip.
pub trait MirrorChip {
    /// Whether a suitable chip answers.
    fn probe(&mut self) -> bool;
    fn read(&mut self, offset: u32, buf: &mut [u8]) -> Result<(), StorageError>;
    /// Replace the bytes at `offset` (no erase needed) and verify them.
    fn write(&mut self, offset: u32, data: &[u8]) -> Result<(), StorageError>;
    /// Bring a 4 KiB sector back to 0xFF.
    fn erase_sector(&mut self, sector: u32) -> Result<(), StorageError>;
    /// Refuse every write and erase from now on, or take them again.
    /// `Err`: it is not as asked.
    fn protect(&mut self, on: bool) -> Result<(), StorageError> {
        let _ = on;
        Ok(())
    }
    /// What the driver has counted, if it counts.
    fn wear(&mut self, f: &mut dyn FnMut(&mut Wear)) {
        let _ = f;
    }
}

/// What the redundancy has seen since power-up (STORE HEALTH).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Health {
    /// The first copy is not in use.  Only where it isn't the working copy
    /// (`vouched`).
    pub main_lost: bool,
    /// Chip answers and holds a full copy.
    pub chip_ok: [bool; CHIPS],
    /// Internal sectors restored from a chip or by majority.
    pub internal_repaired: u16,
    /// Chip sectors that had gone bad and were rewritten.
    pub chip_repaired: [u16; CHIPS],
    /// Internal sectors no copy could restore.
    pub unrepaired: u16,
    /// Chip writes that failed.
    pub chip_errors: u16,
    /// Counter-log sectors repaired from their second copy.
    pub log_repaired: u16,
    /// Binding blocks restored from a chip.
    pub binding_repaired: u16,
}

impl Health {
    /// Every copy works and nothing is lost.
    pub fn whole(&self) -> bool {
        !self.main_lost
            && self.chip_ok == [true; CHIPS]
            && self.unrepaired == 0
            && self.chip_errors == 0
    }

    /// Everything put right since power-up.
    pub fn repairs(&self) -> u32 {
        [
            self.internal_repaired,
            self.chip_repaired[0],
            self.chip_repaired[1],
            self.log_repaired,
            self.binding_repaired,
        ]
        .iter()
        .map(|&n| u32::from(n))
        .sum()
    }
}

fn bump(n: &mut u16) {
    *n = n.saturating_add(1);
}

/// Checksum and generation of one copy of one sector.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Tag {
    gen: u32,
    crc: u32,
}

fn crc(parts: &[&[u8]]) -> u32 {
    let mut h = crate::storage::crc32::Hasher::new();
    for p in parts {
        h.update(p);
    }
    h.finalize()
}

impl Tag {
    /// Chip form.  Bound to the sector number; all 0xFF never decodes.
    fn encode(&self, sector: u32) -> [u8; TAG_LEN] {
        let mut b = [0u8; TAG_LEN];
        b[..4].copy_from_slice(&self.gen.to_le_bytes());
        b[4..8].copy_from_slice(&self.crc.to_le_bytes());
        let c = crc(&[b"tag", &sector.to_le_bytes(), &b[..8]]);
        b[8..].copy_from_slice(&c.to_le_bytes()[..2]);
        b
    }
    fn decode(sector: u32, b: &[u8; TAG_LEN]) -> Option<Self> {
        let t = Tag {
            gen: u32::from_le_bytes([b[0], b[1], b[2], b[3]]),
            crc: u32::from_le_bytes([b[4], b[5], b[6], b[7]]),
        };
        (b.iter().any(|&x| x != 0xFF) && t.encode(sector) == *b).then_some(t)
    }
    fn chip_offset(sector: u32) -> u32 {
        let s = sector as usize;
        TAG_BASE + (s / TAGS_PER_PAGE * PAGE + s % TAGS_PER_PAGE * TAG_LEN) as u32
    }
}

// ─── The internal copy's tags ────────────────────────────────────────────────

const SLOT: usize = 16;
const BANKS: u32 = 2;
const LOG_MAGIC: u32 = u32::from_le_bytes(*b"P2TG");

/// Append-only tag log: two banks, each `sectors / 2` sectors of 16-byte
/// slots.  Slot 0 is the bank header (written last); the rest are tags, the
/// last valid one per sector counting.  A full bank is compacted into the
/// other one, which is erased first; the full one stays until then.
struct TagLog<T> {
    flash: T,
    bank_sectors: u32,
    bank: u32,
    seq: u32,
    head: u32,
    tags: [Option<Tag>; MAX_SECTORS],
}

fn slot(a: u32, b: u32, c: u32, seq: u32) -> [u8; SLOT] {
    let mut s = [0u8; SLOT];
    s[..4].copy_from_slice(&a.to_le_bytes());
    s[4..8].copy_from_slice(&b.to_le_bytes());
    s[8..12].copy_from_slice(&c.to_le_bytes());
    let k = crc(&[&s[..12], &seq.to_le_bytes()]);
    s[12..].copy_from_slice(&k.to_le_bytes());
    s
}

fn word(s: &[u8; SLOT], i: usize) -> u32 {
    u32::from_le_bytes([s[i], s[i + 1], s[i + 2], s[i + 3]])
}

impl<T: CounterFlash> TagLog<T> {
    /// `false`: no valid bank (a new device).
    fn open(flash: T, sectors: u32) -> Result<(Self, bool), StorageError> {
        let mut l = TagLog {
            flash,
            bank_sectors: sectors / BANKS,
            bank: 0,
            seq: 0,
            head: u32::MAX,
            tags: [None; MAX_SECTORS],
        };
        let mut found = false;
        for bank in 0..BANKS {
            let h = l.read(bank, 0)?;
            let seq = word(&h, 4);
            if word(&h, 0) == LOG_MAGIC && h == slot(LOG_MAGIC, seq, 0, seq) && seq > l.seq {
                (l.bank, l.seq, found) = (bank, seq, true);
            }
        }
        if found {
            l.head = 1;
            for i in 1..l.slots() {
                let s = l.read(l.bank, i)?;
                if s.iter().all(|&b| b == 0xFF) {
                    continue;
                }
                l.head = i + 1;
                let (n, gen, crc) = (word(&s, 0), word(&s, 4), word(&s, 8));
                if s == slot(n, gen, crc, l.seq) && (n as usize) < MAX_SECTORS {
                    l.tags[n as usize] = Some(Tag { gen, crc });
                }
            }
        }
        Ok((l, found))
    }

    fn slots(&self) -> u32 {
        self.bank_sectors * (SECTOR / SLOT) as u32
    }

    fn at(&self, bank: u32, i: u32) -> u32 {
        bank * self.bank_sectors * SECTOR as u32 + i * SLOT as u32
    }

    fn read(&mut self, bank: u32, i: u32) -> Result<[u8; SLOT], StorageError> {
        let mut s = [0u8; SLOT];
        let at = self.at(bank, i);
        self.flash.read(at, &mut s)?;
        Ok(s)
    }

    fn put(&mut self, bank: u32, i: u32, s: &[u8; SLOT]) -> Result<(), StorageError> {
        let at = self.at(bank, i);
        self.flash.program(at, s)?;
        if self.read(bank, i)? == *s {
            Ok(())
        } else {
            Err(StorageError::WriteError)
        }
    }

    /// Write every tag to the other bank and make it current.
    fn compact(&mut self) -> Result<(), StorageError> {
        let bank = if self.seq == 0 {
            0
        } else {
            (self.bank + 1) % BANKS
        };
        let seq = self.seq.checked_add(1).ok_or(StorageError::WriteError)?;
        for s in 0..self.bank_sectors {
            self.flash.erase_sector(bank * self.bank_sectors + s)?;
        }
        let mut i = 1;
        for n in 0..MAX_SECTORS {
            if let Some(t) = self.tags[n] {
                self.put(bank, i, &slot(n as u32, t.gen, t.crc, seq))?;
                i += 1;
            }
        }
        self.put(bank, 0, &slot(LOG_MAGIC, seq, 0, seq))?;
        (self.bank, self.seq, self.head) = (bank, seq, i);
        Ok(())
    }

    fn set(&mut self, sector: u32, t: Tag) -> Result<(), StorageError> {
        self.tags[sector as usize] = Some(t);
        for _ in 0..2 {
            if self.head < self.slots() {
                let i = self.head;
                self.head += 1; // used up, whatever happens
                if self
                    .put(self.bank, i, &slot(sector, t.gen, t.crc, self.seq))
                    .is_ok()
                {
                    return Ok(());
                }
            }
        }
        self.compact()
    }
}

// ─── The mirrored store ──────────────────────────────────────────────────────

/// Where [`Mirrored::scrub_sector`] restores the internal copy from.
#[derive(Clone, Copy)]
enum From {
    Chip(usize),
    Majority,
}

/// See the module docs.
pub struct Mirrored<I, T, A, B> {
    inner: I,
    tags: TagLog<T>,
    a: A,
    b: B,
    /// The chip answered at the last scrub start and has not failed since.
    up: [bool; CHIPS],
    /// The chip's tag area was not blank at the start of this scrub: a bad
    /// sector on it is damage, not a new chip being filled.
    used: [bool; CHIPS],
    /// Write-protected ([`Self::lock_copies`]).
    locked: [bool; CHIPS],
    /// As [`Mirrored::lock_copies`] was last told.
    lock: bool,
    health: Health,
    buf: [u8; SECTOR],
}

impl<I: StoreFlash, T: CounterFlash, A: MirrorChip, B: MirrorChip> Mirrored<I, T, A, B> {
    /// Open the three copies.  Run [`Self::scrub`] before using the store.
    /// `tag_sectors` (even) is the size of the `tags` region.
    pub fn open(inner: I, tags: T, tag_sectors: u32, a: A, b: B) -> Result<Self, StorageError> {
        let (tags, known) = TagLog::open(tags, tag_sectors)?;
        let mut m = Mirrored {
            inner,
            tags,
            a,
            b,
            up: [false; CHIPS],
            used: [false; CHIPS],
            locked: [false; CHIPS],
            lock: false,
            health: Health::default(),
            buf: [0; SECTOR],
        };
        if m.inner.sectors() as usize > MAX_SECTORS {
            return Err(StorageError::ReadError);
        }
        if !known && m.internal_blank()? {
            // A new device: whatever a second-hand chip holds is not ours.
            let t = Tag {
                gen: 1,
                crc: crc(&[&[0xFF; SECTOR]]),
            };
            for s in 0..m.inner.sectors() {
                m.tags.tags[s as usize] = Some(t);
            }
        }
        if !known {
            // If the region is worn out, `follow` refuses changes; what is
            // stored stays readable.
            let _ = m.tags.compact();
        }
        Ok(m)
    }

    fn internal_blank(&mut self) -> Result<bool, StorageError> {
        for s in 0..self.inner.sectors() {
            self.inner.read(s * SECTOR as u32, &mut self.buf)?;
            if self.buf.iter().any(|&b| b != 0xFF) {
                return Ok(false);
            }
        }
        Ok(true)
    }

    fn chip_read(&mut self, c: usize, offset: u32, buf: &mut [u8]) -> Result<(), StorageError> {
        match c {
            0 => self.a.read(offset, buf),
            _ => self.b.read(offset, buf),
        }
    }

    /// Whether chip `c` takes the change that is due now.  A locked one is
    /// behind from here on.
    fn writable(&mut self, c: usize) -> bool {
        self.up[c] &= !self.locked[c];
        self.up[c]
    }

    /// Write-protect the chips, or let them be written again.  A chip that
    /// won't be unlocked (its W pin is still low) counts as locked.
    pub fn lock_copies(&mut self, on: bool) {
        self.lock = on;
        let r = [self.a.protect(on), self.b.protect(on)];
        self.locked = r.map(|r| on || r.is_err());
    }

    /// A write to chip `c`.  A failure takes the chip out of use until the
    /// next scrub; the store goes on without it.
    fn chip_write(&mut self, c: usize, offset: u32, data: &[u8]) {
        if !self.writable(c) {
            return;
        }
        let r = match c {
            0 => self.a.write(offset, data),
            _ => self.b.write(offset, data),
        };
        self.chip_result(c, r);
    }

    fn chip_erase(&mut self, c: usize, sector: u32) {
        if !self.writable(c) {
            return;
        }
        let r = match c {
            0 => self.a.erase_sector(sector),
            _ => self.b.erase_sector(sector),
        };
        self.chip_result(c, r);
    }

    fn chip_result(&mut self, c: usize, r: Result<(), StorageError>) {
        if r.is_err() {
            self.up[c] = false;
            bump(&mut self.health.chip_errors);
        }
    }

    fn internal_crc(&mut self, sector: u32) -> Result<u32, StorageError> {
        let mut h = crate::storage::crc32::Hasher::new();
        let mut b = [0u8; 256];
        for i in 0..SECTOR / b.len() {
            self.inner
                .read(sector * SECTOR as u32 + (i * b.len()) as u32, &mut b)?;
            h.update(&b);
        }
        Ok(h.finalize())
    }

    /// Chip `c`'s tag for `sector`, and the CRC its content really has.
    fn chip_state(&mut self, c: usize, sector: u32) -> Option<(Option<Tag>, u32)> {
        if !self.up[c] {
            return None;
        }
        let mut t = [0u8; TAG_LEN];
        let mut h = crate::storage::crc32::Hasher::new();
        let mut b = [0u8; 256];
        let mut read = || {
            self.chip_read(c, Tag::chip_offset(sector), &mut t)?;
            for i in 0..SECTOR / b.len() {
                self.chip_read(c, sector * SECTOR as u32 + (i * b.len()) as u32, &mut b)?;
                h.update(&b);
            }
            Ok(())
        };
        let r = read();
        let ok = r.is_ok();
        self.chip_result(c, r);
        if !ok {
            return None;
        }
        Some((Tag::decode(sector, &t), h.finalize()))
    }

    /// After a change to the internal copy: its new tag, then the chips.
    fn follow(&mut self, sector: u32, changed: Option<(u32, usize)>) -> Result<(), StorageError> {
        let gen = self.tags.tags[sector as usize].map_or(0, |t| t.gen);
        let t = Tag {
            gen: gen.wrapping_add(1),
            crc: self.internal_crc(sector)?,
        };
        self.tags.set(sector, t)?;
        let mut page = [0u8; PAGE];
        for c in 0..CHIPS {
            match changed {
                None => self.chip_erase(c, sector),
                Some((mut at, mut left)) => {
                    while left > 0 {
                        let n = left.min(PAGE - at as usize % PAGE);
                        self.inner.read(at, &mut page[..n])?;
                        self.chip_write(c, at, &page[..n]);
                        at += n as u32;
                        left -= n;
                    }
                }
            }
            self.chip_write(c, Tag::chip_offset(sector), &t.encode(sector));
        }
        Ok(())
    }

    /// Fill `buf` with the bitwise majority of the three copies.
    fn vote(&mut self, sector: u32) -> Result<(), StorageError> {
        let (mut i, mut a, mut b) = ([0u8; 256], [0u8; 256], [0u8; 256]);
        for k in 0..SECTOR / i.len() {
            let at = sector * SECTOR as u32 + (k * i.len()) as u32;
            self.inner.read(at, &mut i)?;
            self.chip_read(0, at, &mut a)?;
            self.chip_read(1, at, &mut b)?;
            for (j, out) in self.buf[k * 256..][..256].iter_mut().enumerate() {
                *out = (i[j] & a[j]) | (i[j] & b[j]) | (a[j] & b[j]);
            }
        }
        Ok(())
    }

    /// Bring the internal copy to `want`, from `from`.
    fn restore(&mut self, sector: u32, from: From, want: u32) -> Result<(), StorageError> {
        let base = sector * SECTOR as u32;
        match from {
            From::Chip(0) => self.a.read(base, &mut self.buf)?,
            From::Chip(_) => self.b.read(base, &mut self.buf)?,
            From::Majority => self.vote(sector)?,
        }
        if crc(&[&self.buf]) != want {
            return Err(StorageError::ReadError);
        }
        self.inner.erase_sector(sector)?;
        for (i, p) in self.buf.chunks(256).enumerate() {
            if p.iter().any(|&x| x != 0xFF) {
                self.inner.program(base + (i * 256) as u32, p)?;
            }
        }
        if self.internal_crc(sector)? != want {
            return Err(StorageError::WriteError);
        }
        Ok(())
    }

    fn scrub_sector(&mut self, sector: u32) -> Result<(), StorageError> {
        let have = self.internal_crc(sector)?;
        let chips = [self.chip_state(0, sector), self.chip_state(1, sector)];
        // Each chip's tag, if its content matches it.
        let good = chips.map(|c| c.and_then(|(t, crc)| t.filter(|t| t.crc == crc)));
        let tag = self.tags.tags[sector as usize];
        let mut now = tag.filter(|t| t.crc == have);
        if now.is_none() {
            let newest = (0..CHIPS)
                .filter(|&c| good[c].is_some())
                .max_by_key(|&c| good[c].map(|t| t.gen));
            // Exactly the tagged content, even if the chip's own tag is bad.
            let exact = tag.and_then(|t| {
                (0..CHIPS)
                    .find(|&c| chips[c].is_some_and(|(_, crc)| crc == t.crc))
                    .map(|c| (c, t))
            });
            let same = good.iter().flatten().find(|t| t.crc == have).copied();
            let newer = newest
                .and_then(|c| good[c].map(|t| (c, t)))
                .filter(|(_, t)| tag.map_or(true, |i| t.gen > i.gen));
            let fixed = if let Some((c, t)) = exact {
                self.restore(sector, From::Chip(c), t.crc)
                    .is_ok()
                    .then_some(t)
            } else if let Some(t) = same {
                Some(t) // only the tag was lost
            } else if let Some((c, t)) = newer {
                self.restore(sector, From::Chip(c), t.crc)
                    .is_ok()
                    .then_some(t)
            } else {
                None
            };
            let fixed = match (fixed, tag) {
                (None, Some(t)) if chips.iter().all(|c| c.is_some()) => self
                    .restore(sector, From::Majority, t.crc)
                    .is_ok()
                    .then_some(t),
                (f, _) => f,
            };
            let t = match fixed {
                Some(t) => {
                    bump(&mut self.health.internal_repaired);
                    t
                }
                None => {
                    // Nothing to repair it from: keep it, for the engine's
                    // MACs to judge.  Without any tag this is adoption of
                    // an existing store, not damage.
                    if tag.is_some() {
                        bump(&mut self.health.unrepaired);
                    }
                    Tag {
                        gen: tag.map_or(0, |t| t.gen).wrapping_add(1),
                        crc: self.internal_crc(sector)?,
                    }
                }
            };
            if tag != Some(t) {
                self.tags.set(sector, t)?;
            }
            now = Some(t);
        }
        let Some(t) = now else {
            return Err(StorageError::ReadError);
        };
        for c in 0..CHIPS {
            let Some((ctag, crc)) = chips[c] else {
                continue;
            };
            if ctag == Some(t) && crc == t.crc {
                continue;
            }
            // Behind (a cut, or a chip that was out of use) is not damage.
            let behind = good[c].is_some() || !self.used[c];
            if crc != t.crc {
                let base = sector * SECTOR as u32;
                self.inner.read(base, &mut self.buf)?;
                for i in 0..SECTOR / PAGE {
                    if !self.writable(c) {
                        break;
                    }
                    let (at, p) = (base + (i * PAGE) as u32, &self.buf[i * PAGE..][..PAGE]);
                    let r = match c {
                        0 => self.a.write(at, p),
                        _ => self.b.write(at, p),
                    };
                    self.chip_result(c, r);
                }
            }
            self.chip_write(c, Tag::chip_offset(sector), &t.encode(sector));
            if self.up[c] && !behind {
                bump(&mut self.health.chip_repaired[c]);
            }
        }
        Ok(())
    }

    /// Look for the chips and whether they were in use before.
    fn probe(&mut self) {
        self.up = [self.a.probe(), self.b.probe()];
        for c in 0..CHIPS {
            let mut page = [0u8; PAGE];
            self.used[c] = self.up[c]
                && (0..5).any(|p| {
                    self.chip_read(c, TAG_BASE + p * PAGE as u32, &mut page)
                        .is_ok()
                        && page.iter().any(|&b| b != 0xFF)
                });
        }
    }

    /// Check and repair every sector.
    pub fn scrub(&mut self) -> Result<(), StorageError> {
        let mut at = 0;
        while let Some(next) = self.scrub_step(at, u32::MAX)? {
            at = next;
        }
        Ok(())
    }

    /// The parts (tests damage them).
    #[cfg(test)]
    pub(crate) fn into_parts(self) -> (I, T, A, B) {
        (self.inner, self.tags.flash, self.a, self.b)
    }
}

impl<I: StoreFlash, T: CounterFlash, A: MirrorChip, B: MirrorChip> StoreFlash
    for Mirrored<I, T, A, B>
{
    fn media(&self) -> Media {
        self.inner.media()
    }
    fn sectors(&self) -> u32 {
        self.inner.sectors()
    }
    fn read(&mut self, offset: u32, buf: &mut [u8]) -> Result<(), StorageError> {
        self.inner.read(offset, buf)
    }
    fn program(&mut self, offset: u32, data: &[u8]) -> Result<(), StorageError> {
        let (mut at, mut rest) = (offset, data);
        while !rest.is_empty() {
            let n = rest.len().min(SECTOR - at as usize % SECTOR);
            // Tag and mirror what is really there, also after a failure:
            // the engine decides what a failed program means.
            let r = self.inner.program(at, &rest[..n]);
            self.follow(at / SECTOR as u32, Some((at, n)))?;
            r?;
            at += n as u32;
            rest = &rest[n..];
        }
        Ok(())
    }
    fn erase_sector(&mut self, sector: u32) -> Result<(), StorageError> {
        self.inner.erase_sector(sector)?;
        self.follow(sector, None)
    }
    fn sync(&mut self) -> Result<(), StorageError> {
        self.inner.sync()
    }
    fn scrub_step(&mut self, from: u32, count: u32) -> Result<Option<u32>, StorageError> {
        if from == 0 {
            self.probe();
            // A chip that was away when it should have been unlocked.
            if !self.lock && self.locked != [false; CHIPS] {
                self.lock_copies(false);
            }
        }
        let end = from.saturating_add(count).min(self.inner.sectors());
        for s in from..end {
            #[cfg(target_arch = "arm")]
            crate::watchdog::progress();
            self.scrub_sector(s)?;
        }
        Ok((end < self.inner.sectors()).then_some(end))
    }
    fn lock_copies(&mut self, on: bool) {
        Mirrored::lock_copies(self, on);
    }
    fn health(&self) -> Option<Health> {
        Some(Health {
            chip_ok: self.up,
            ..self.health
        })
    }
    fn aux_read(&mut self, copy: usize, buf: &mut [u8]) -> bool {
        copy < CHIPS && self.up[copy] && self.chip_read(copy, AUX_BASE, buf).is_ok()
    }
    fn aux_write(&mut self, data: &[u8]) {
        if data.len() <= AUX_MAX {
            for c in 0..CHIPS {
                self.chip_write(c, AUX_BASE, data);
            }
        }
    }
}

// ─── ST M95P08 / M95P16 / M95P32 ─────────────────────────────────────────────

/// One SPI bus with one chip select.
pub trait SpiPort {
    /// Drive chip select (active low).
    fn select(&mut self, on: bool);
    /// Clock `buf` out and replace it with what came back.
    fn transfer(&mut self, buf: &mut [u8]) -> Result<(), StorageError>;
    /// Wait at least `us` microseconds.
    fn delay_us(&mut self, us: u32);
}

/// ST M95Pxx page EEPROM.  Page write (0x02) replaces 1..=512 bytes of one
/// page, erasing it itself, so there is no erase-before-write and the
/// once-per-16-bytes limit of page program (0x0A) does not apply.
pub struct M95p<S>(pub S);

/// The 4 MiB one of the family, with all of it in use, and counted.
pub struct M95p32<S>(pub M95p<S>, pub Wear);

/// Bytes of the largest chip of the family.
const LARGEST: u32 = 4 << 20;

/// How [`M95p::wipe`] ended.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Wiped {
    /// Every byte read back as erased.
    Yes,
    /// Write-protected, and it won't be unlocked.
    Locked,
    NoAnswer,
    Failed,
}

/// Longest wait for a write or sector erase, far above the data sheet's.
const BUSY_US: u32 = 60_000;
const BUSY_POLL_US: u32 = 50;

/// Status register: SRWD, TB and BP2 to BP0.  All of BP set protects the
/// whole chip.  With SRWD set, these bits can't change while the W pin is
/// low; without it the pin does nothing (ST's M95P08 data sheet, tables 4 to 6).
const PROTECTION: u8 = 0b1101_1100;
const PROTECT_ALL: u8 = 0b1001_1100;

impl<S: SpiPort> M95p<S> {
    /// The protection bits.
    pub fn protection(&mut self) -> Result<u8, StorageError> {
        self.wait()?;
        let mut s = [0x05, 0];
        self.frame(&mut s, &mut [])?;
        Ok(s[1] & PROTECTION)
    }

    /// Erase all the firmware ever writes to, and see that it is blank.
    pub fn wipe(&mut self, each: impl FnMut()) -> Wiped {
        self.wipe_sectors(&[(0, CHIP_BYTES / SECTOR as u32)], each)
    }

    /// The same for these runs of sectors (first, count).
    pub fn wipe_sectors(&mut self, runs: &[(u32, u32)], mut each: impl FnMut()) -> Wiped {
        if !self.probe() {
            return Wiped::NoAnswer;
        }
        if self.protect(false).is_err() {
            return Wiped::Locked;
        }
        for s in runs.iter().flat_map(|&(first, n)| first..first + n) {
            each();
            if self.erase_sector(s).is_err() {
                // The switch may have been turned on just now.
                return match self.protection() {
                    Ok(0) | Err(_) => Wiped::Failed,
                    Ok(_) => Wiped::Locked,
                };
            }
        }
        Wiped::Yes
    }

    /// Its size in bytes, from the JEDEC ID: ST, SPI, 2^n bytes.
    fn size(&mut self) -> Option<u32> {
        let mut id = [0x9F, 0, 0, 0];
        self.frame(&mut id, &mut []).ok()?;
        (id[1..3] == [0x20, 0x00] && (0x14..=0x16).contains(&id[3])).then(|| 1 << id[3])
    }

    fn frame(&mut self, head: &mut [u8], body: &mut [u8]) -> Result<(), StorageError> {
        self.0.select(true);
        let r = self.0.transfer(head).and_then(|()| match body.len() {
            0 => Ok(()),
            _ => self.0.transfer(body),
        });
        self.0.select(false);
        self.0.delay_us(1);
        r
    }
    fn addressed(op: u8, offset: u32) -> [u8; 4] {
        let a = offset.to_be_bytes();
        [op, a[1], a[2], a[3]]
    }
    fn wait(&mut self) -> Result<(), StorageError> {
        for _ in 0..BUSY_US / BUSY_POLL_US {
            let mut s = [0x05, 0];
            self.frame(&mut s, &mut [])?;
            if s[1] & 1 == 0 {
                return Ok(());
            }
            self.0.delay_us(BUSY_POLL_US);
        }
        Err(StorageError::WriteError)
    }
    fn enable(&mut self) -> Result<(), StorageError> {
        self.wait()?;
        self.frame(&mut [0x06], &mut [])
    }
    /// The safety register (0x15, its second byte): what the last read met.
    /// A chip that isn't there reads as FF.
    fn safety(&mut self) -> u8 {
        let mut b = [0x15, 0, 0];
        match self.frame(&mut b, &mut []) {
            Ok(()) if b[2] != 0xFF => b[2],
            _ => 0,
        }
    }
    fn check(offset: u32, len: usize) -> Result<(), StorageError> {
        match offset.checked_add(len as u32) {
            Some(end) if end <= LARGEST => Ok(()),
            _ => Err(StorageError::WriteError),
        }
    }
}

impl<S: SpiPort> MirrorChip for M95p<S> {
    fn probe(&mut self) -> bool {
        self.0.select(false);
        self.0.delay_us(100);
        // A reset of the processor alone can come in the middle of a write,
        // during which the chip answers only the status read.
        if self.wait().is_err() {
            // Or it is in deep power-down (nothing here puts it there).
            let _ = self.frame(&mut [0xAB], &mut []);
            self.0.delay_us(100);
        }
        self.size().is_some() && self.wait().is_ok()
    }
    fn read(&mut self, offset: u32, buf: &mut [u8]) -> Result<(), StorageError> {
        Self::check(offset, buf.len())?;
        buf.fill(0);
        self.frame(&mut Self::addressed(0x03, offset), buf)
    }
    fn write(&mut self, offset: u32, data: &[u8]) -> Result<(), StorageError> {
        Self::check(offset, data.len())?;
        let mut page = [0u8; PAGE];
        let (mut at, mut rest) = (offset, data);
        while !rest.is_empty() {
            let n = rest.len().min(PAGE - at as usize % PAGE);
            self.enable()?;
            page[..n].copy_from_slice(&rest[..n]);
            self.frame(&mut Self::addressed(0x02, at), &mut page[..n])?;
            self.wait()?;
            self.read(at, &mut page[..n])?;
            if page[..n] != rest[..n] {
                return Err(StorageError::WriteError);
            }
            at += n as u32;
            rest = &rest[n..];
        }
        Ok(())
    }
    fn erase_sector(&mut self, sector: u32) -> Result<(), StorageError> {
        let base = sector * SECTOR as u32;
        Self::check(base, SECTOR)?;
        self.enable()?;
        self.frame(&mut Self::addressed(0x20, base), &mut [])?;
        self.wait()?;
        let mut b = [0u8; 256];
        for i in 0..SECTOR / b.len() {
            self.read(base + (i * b.len()) as u32, &mut b)?;
            if b.iter().any(|&x| x != 0xFF) {
                return Err(StorageError::EraseError);
            }
        }
        Ok(())
    }
    fn protect(&mut self, on: bool) -> Result<(), StorageError> {
        let want = if on { PROTECT_ALL } else { 0 };
        if self.protection()? == want {
            return Ok(());
        }
        self.enable()?;
        self.frame(&mut [0x01, want], &mut [])?;
        if self.protection()? == want {
            Ok(())
        } else {
            Err(StorageError::WriteError)
        }
    }
}

/// Bits of the safety register: one, two, three wrong bits in 16 bytes.  The
/// chip puts up to two right (DS12964 rev 6, 4.11 and 5.2.2).
const WRONG_BITS: [(u8, Kind); 3] = [
    (0x08, Kind::OneBit),
    (0x04, Kind::TwoBits),
    (0x02, Kind::ThreeBits),
];

impl<S: SpiPort> M95p32<S> {
    pub const fn new(port: S) -> Self {
        M95p32(M95p(port), Wear::NEW)
    }

    /// A failure says something about a sector only if the chip is there and
    /// takes writes.
    fn failed(&mut self, offset: u32, kind: Kind) {
        if self.0.size().is_some() && matches!(self.0.protection(), Ok(0)) {
            self.1.note(offset / SECTOR as u32, kind);
        }
    }
}

impl<S: SpiPort> MirrorChip for M95p32<S> {
    fn probe(&mut self) -> bool {
        self.0.probe() && self.0.size() == Some(LARGEST)
    }
    fn read(&mut self, offset: u32, buf: &mut [u8]) -> Result<(), StorageError> {
        self.0.read(offset, buf)?;
        let s = self.0.safety();
        for (bit, kind) in WRONG_BITS {
            if s & bit != 0 {
                self.1.note(offset / SECTOR as u32, kind);
            }
        }
        Ok(())
    }
    fn write(&mut self, offset: u32, data: &[u8]) -> Result<(), StorageError> {
        let r = self.0.write(offset, data);
        match r {
            Ok(()) => {
                self.1.wrote(data.len().div_ceil(PAGE) as u32);
                // Of all pages of a sector the first stands for the rest:
                // they are always written in turn.
                if offset as usize % SECTOR < PAGE {
                    self.1.cycle(offset / SECTOR as u32);
                }
            }
            Err(_) => self.failed(offset, Kind::WriteFailed),
        }
        r
    }
    fn erase_sector(&mut self, sector: u32) -> Result<(), StorageError> {
        let r = self.0.erase_sector(sector);
        match r {
            // These chips don't get slower with age, says their data sheet.
            Ok(()) => self.1.erased(sector, 0),
            Err(_) => self.failed(sector * SECTOR as u32, Kind::EraseFailed),
        }
        r
    }
    fn protect(&mut self, on: bool) -> Result<(), StorageError> {
        self.0.protect(on)
    }
    fn wear(&mut self, f: &mut dyn FnMut(&mut Wear)) {
        f(&mut self.1);
    }
}
