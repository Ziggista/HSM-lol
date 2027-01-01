//! Health records of the three memories of family 6: how worn each sector
//! is, what went wrong, and what lies where.  The format is
//! published as product/storage-tracking.md on the branch `main`;
//! tools/python/hsm-flash.py reads it.
//!
//! **Advice for people, and nothing else.**  Nobody vouches for these
//! sectors: whoever opens the box can change them.  So nothing here ever
//! decides which copy is right, where something is written, or whether a key
//! may be used.
//!
//! Each memory holds the same: the records about **all three**.
//! - **Pages** of 256 bytes, a ring of [`PAGES`]: for each chip the health
//!   values, named as in the OCP Datacenter NVMe SSD Specification (log page
//!   C0h), and what happened since the page before.
//! - **Maps**, a ring of [`MAPS`]: for each sector of each chip what it
//!   holds, its erase cycles and its faults.
//!
//! A record's number says where it is, so the same record is at the same
//! place on all three, and [`HealthLog::step`] can fill what one lacks from
//! the others.  A map counts once a page names it.
//!
//! A round ([`HealthLog::step`]) belongs to the daily check.  Between two
//! rounds the counts are in RAM (`wear`), and a power cut loses them; the
//! number of the key store's state then shows how many changes went by
//! uncounted.

use super::mirror::MirrorChip;
use super::wear::{Kind, Sums, TRACKED};
use pico2hsm_core::flash::SECTOR_SIZE as SECTOR;

/// The flash, backup A, backup B.
const CHIPS: usize = 3;
/// Where it is on each memory, in sectors.
pub const FIRST: u32 = 628;
const PAGE: usize = 256;
const PER_SECTOR: u32 = (SECTOR / PAGE) as u32;
const PAGE_SECTORS: u32 = 32;
pub const PAGES: u32 = PAGE_SECTORS * PER_SECTOR;
const MAPS_AT: u32 = FIRST + PAGE_SECTORS;
pub const MAPS: u32 = 12;
/// Sectors of a map, for each chip.
const PARTS: u32 = 3;
const MAP_SECTORS: u32 = PARTS * CHIPS as u32;
pub const SECTORS: u32 = PAGE_SECTORS + MAPS * MAP_SECTORS;

const HEAD: usize = 32;
const ENTRY: usize = 8;
const PER_PART: usize = (SECTOR - HEAD) / ENTRY;
const _: () = assert!(PER_PART * PARTS as usize >= TRACKED);

const PAGE_MAGIC: [u8; 4] = *b"HLOG";
const MAP_MAGIC: [u8; 4] = *b"HMAP";
const VERSION: u8 = 1;

/// Erase cycles that the data sheets promise for each sector: W25Q512JV, M95P32.
pub const ENDURANCE: [u32; CHIPS] = [100_000, 500_000, 500_000];
/// Sectors of each chip in the map.
pub const MAPPED: [usize; CHIPS] = [TRACKED, 1024, 1024];
/// Below this much spare room for the key store, in percent, there is a warning.
pub const SPARE_LOW: u8 = 10;

/// What a sector holds: a kind in the upper 4 bits, a number in the rest.
pub mod role {
    pub const FREE: u16 = 0;
    /// Sector n of the key store, as the layers above count them.
    pub const STORE: u16 = 0x1000;
    /// Part n of its table of hashes and places.
    pub const LEAF: u16 = 0x2000;
    pub const ROOTS: u16 = 0x3000;
    pub const FIRMWARE: u16 = 0x4000;
    pub const WAITING: u16 = 0x5000;
    pub const PAGES: u16 = 0x6000;
    pub const MAP: u16 = 0x7000;
    /// Took no write, and is left alone until the next start.
    pub const ASIDE: u16 = 0x8000;
    /// For nothing yet.
    pub const UNUSED: u16 = 0x9000;
    /// The copy is behind.
    pub const UNKNOWN: u16 = 0xF000;
}

/// What the log itself has at sector `s`; below [`FIRST`] + [`SECTORS`].
pub fn role_of(s: u32) -> u16 {
    match s.checked_sub(MAPS_AT) {
        Some(n) => role::MAP + (n / MAP_SECTORS) as u16,
        None => role::PAGES,
    }
}

fn crc(parts: &[&[u8]]) -> u32 {
    let mut h = crate::storage::crc32::Hasher::new();
    for p in parts {
        h.update(p);
    }
    h.finalize()
}
fn word(b: &[u8], at: usize) -> u32 {
    u32::from_le_bytes([b[at], b[at + 1], b[at + 2], b[at + 3]])
}
fn half(b: &[u8], at: usize) -> u16 {
    u16::from_le_bytes([b[at], b[at + 1]])
}

/// Bits of [`Chip::state`].
pub const ANSWERS: u8 = 1;
pub const STORE_OK: u8 = 2;
pub const FIRMWARE_OK: u8 = 4;

/// Bits of [`Chip::warning`], as NVMe's "critical warning" has them.
pub const LOW_SPARE: u8 = 1;
pub const UNRELIABLE: u8 = 4;
pub const READ_ONLY: u8 = 8;

/// The health of one chip, since `since`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Chip {
    pub state: u8,
    /// Percent of the promised cycles, by the most worn sector; 255 at most.
    pub used: u8,
    /// Percent of the key store's spare places that are left.
    pub spare: u8,
    pub warning: u8,
    pub pages: u32,
    pub erases: u32,
    /// Erase cycles of the most worn sector, and the mean of all.
    pub most: u32,
    pub mean: u32,
    pub worst: u16,
    /// Sectors that an erase or write failed on.
    pub bad: u16,
    /// By [`Kind`], from 1.
    pub events: [u16; 6],
    /// Places put right.
    pub mended: u16,
    /// Of the erases since the page before, in 1/10 ms; 0: not measured.
    pub erase_time: u16,
    pub slowest: u16,
    /// The page that counting began with: a new chip starts over.
    pub since: u32,
}
const CHIP: usize = 48;

impl Chip {
    fn put(&self, b: &mut [u8]) {
        b[..4].copy_from_slice(&[self.state, self.used, self.spare, self.warning]);
        for (i, w) in [self.pages, self.erases, self.most, self.mean]
            .into_iter()
            .enumerate()
        {
            b[4 + 4 * i..8 + 4 * i].copy_from_slice(&w.to_le_bytes());
        }
        let halves = [self.worst, self.bad]
            .into_iter()
            .chain(self.events)
            .chain([self.mended, self.erase_time, self.slowest]);
        for (i, h) in halves.enumerate() {
            b[20 + 2 * i..22 + 2 * i].copy_from_slice(&h.to_le_bytes());
        }
        b[44..48].copy_from_slice(&self.since.to_le_bytes());
    }
    fn get(b: &[u8]) -> Self {
        Chip {
            state: b[0],
            used: b[1],
            spare: b[2],
            warning: b[3],
            pages: word(b, 4),
            erases: word(b, 8),
            most: word(b, 12),
            mean: word(b, 16),
            worst: half(b, 20),
            bad: half(b, 22),
            events: core::array::from_fn(|i| half(b, 24 + 2 * i)),
            mended: half(b, 36),
            erase_time: half(b, 38),
            slowest: half(b, 40),
            since: word(b, 44),
        }
    }
    fn add(&mut self, s: &Sums) {
        self.pages = self.pages.saturating_add(s.pages);
        self.erases = self.erases.saturating_add(s.erases);
        for (a, b) in self.events.iter_mut().zip(s.events) {
            *a = a.saturating_add(b);
        }
        let tenths = |us: u64| u16::try_from(us / 100).unwrap_or(u16::MAX);
        self.erase_time = tenths(s.erase_us / u64::from(s.erases.max(1)));
        self.slowest = tenths(s.slowest_us.into());
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct Page {
    /// From 1.
    number: u32,
    utc: u32,
    /// Times the box was on long enough for a round.
    starts: u32,
    minutes: u32,
    /// Of the key store's state.
    state: u32,
    /// Changes of the key store that no round has counted.
    missed: u32,
    /// The newest whole map; 0: none.
    map: u32,
    firmware: u32,
    locked: bool,
    chips: [Chip; CHIPS],
}
const NOTES_AT: usize = 40 + CHIPS * CHIP;
/// Of 4 bytes each.
const NOTES: usize = 16;
const BOX_AT: usize = NOTES_AT + 4 * NOTES;
const _: () = assert!(BOX_AT + 8 == PAGE);

impl Page {
    /// `notes`: from [`NOTES_AT`] on, already in `b`.
    fn encode(&self, home: u32, notes: u8, b: &mut [u8; PAGE]) {
        b[..4].copy_from_slice(&PAGE_MAGIC);
        let words = [
            self.number,
            self.utc,
            self.starts,
            self.minutes,
            self.state,
            self.missed,
            self.map,
            self.firmware,
        ];
        for (i, w) in words.into_iter().enumerate() {
            b[4 + 4 * i..8 + 4 * i].copy_from_slice(&w.to_le_bytes());
        }
        b[36..40].copy_from_slice(&[VERSION, notes, self.locked.into(), 0]);
        for (c, b) in self.chips.iter().zip(b[40..].chunks_mut(CHIP)) {
            c.put(b);
        }
        b[BOX_AT..BOX_AT + 4].copy_from_slice(&home.to_le_bytes());
        let k = crc(&[&b[..PAGE - 4]]);
        b[PAGE - 4..].copy_from_slice(&k.to_le_bytes());
    }
    fn decode(home: u32, b: &[u8; PAGE]) -> Option<Self> {
        let good = b[..4] == PAGE_MAGIC
            && b[36] == VERSION
            && word(b, BOX_AT) == home
            && word(b, PAGE - 4) == crc(&[&b[..PAGE - 4]]);
        good.then(|| Page {
            number: word(b, 4),
            utc: word(b, 8),
            starts: word(b, 12),
            minutes: word(b, 16),
            state: word(b, 20),
            missed: word(b, 24),
            map: word(b, 28),
            firmware: word(b, 32),
            locked: b[38] != 0,
            chips: core::array::from_fn(|c| Chip::get(&b[40 + c * CHIP..])),
        })
    }
    /// Sector and offset in it of page `number`.
    fn place(number: u32) -> (u32, u32) {
        let at = number % PAGES;
        (FIRST + at / PER_SECTOR, at % PER_SECTOR * PAGE as u32)
    }
}

fn map_place(number: u32, part: u32) -> u32 {
    MAPS_AT + number % MAPS * MAP_SECTORS + part
}
fn map_crc(b: &[u8; SECTOR]) -> u32 {
    crc(&[&b[..HEAD - 4], &b[HEAD..]])
}
fn is_map(b: &[u8; SECTOR], home: u32, number: u32, part: u32) -> bool {
    b[..4] == MAP_MAGIC
        && word(b, 4) == number
        && u32::from(b[16]) * PARTS + u32::from(b[17]) == part
        && b[18] == VERSION
        && word(b, 20) == home
        && word(b, HEAD - 4) == map_crc(b)
}

/// The newest number up to `newest` that a ring of `len` has at `at`.
fn expected(newest: u32, len: u32, at: u32) -> Option<u32> {
    let back = (newest % len + len - at) % len;
    newest.checked_sub(back).filter(|&n| n > 0)
}

/// What the world looks like to a round.
#[derive(Clone, Copy, Debug, Default)]
pub struct Now {
    /// Seconds since 1970, or 0.
    pub utc: u32,
    /// Since the box was switched on.
    pub minutes: u32,
    /// Tells this box's records from another's.
    pub home: u32,
    pub firmware: u32,
}

/// What the key store knows.
pub struct View<'a> {
    pub there: [bool; CHIPS],
    /// The copy of the key store is whole and up to date.
    pub store: [bool; CHIPS],
    pub firmware: [bool; CHIPS],
    pub locked: bool,
    /// Of the state in use.
    pub number: u32,
    /// Since the start.
    pub mended: [u16; CHIPS],
    /// What a sector of a chip holds ([`role`]).
    pub holds: &'a dyn Fn(usize, u32) -> u16,
    /// Places of the key store on each chip, and those a full one takes.
    pub places: (u32, u32),
    pub is_place: &'a dyn Fn(u32) -> bool,
}

impl View<'_> {
    fn state(&self, c: usize) -> u8 {
        [
            (self.there[c], ANSWERS),
            (self.store[c], STORE_OK),
            (self.firmware[c], FIRMWARE_OK),
        ]
        .iter()
        .fold(0, |all, &(on, bit)| if on { all | bit } else { all })
    }
    fn takes(&self, c: usize) -> bool {
        self.there[c] && !(c > 0 && self.locked)
    }
}

/// For one chip, while its map is made.
#[derive(Clone, Copy, Default)]
struct Found {
    sum: u64,
    most: u32,
    worst: u16,
    bad: u16,
    bad_places: u16,
    /// A bad sector where the content can't move elsewhere.
    fixed: bool,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum At {
    Scan(usize, u32),
    Fill(u32),
    Map(u32),
    Page,
}

pub type Memories<'m, 'a> = &'m mut [&'a mut (dyn MirrorChip + Send); CHIPS];

pub struct HealthLog {
    at: At,
    /// The newest page; number 0: none yet.
    last: Page,
    /// This chip has been looked through since it was last away.
    known: [bool; CHIPS],
    /// It has a page of this box.
    ours: [bool; CHIPS],
    found: [Found; CHIPS],
    /// Of the page before, and then of now: what is added is the difference.
    mended: [u16; CHIPS],
    /// The state's number at this start.
    began: u32,
    minutes: u32,
    written: bool,
}

impl Default for HealthLog {
    fn default() -> Self {
        Self::NEW
    }
}

impl HealthLog {
    pub const NEW: Self = HealthLog {
        at: At::Scan(0, 0),
        last: Page {
            number: 0,
            utc: 0,
            starts: 0,
            minutes: 0,
            state: 0,
            missed: 0,
            map: 0,
            firmware: 0,
            locked: false,
            chips: [Chip {
                state: 0,
                used: 0,
                spare: 0,
                warning: 0,
                pages: 0,
                erases: 0,
                most: 0,
                mean: 0,
                worst: 0,
                bad: 0,
                events: [0; 6],
                mended: 0,
                erase_time: 0,
                slowest: 0,
                since: 0,
            }; CHIPS],
        },
        known: [false; CHIPS],
        ours: [false; CHIPS],
        found: [Found {
            sum: 0,
            most: 0,
            worst: 0,
            bad: 0,
            bad_places: 0,
            fixed: false,
        }; CHIPS],
        mended: [0; CHIPS],
        began: 0,
        minutes: 0,
        written: false,
    };

    /// The box starts with the key store's state at this number: what comes
    /// after it is counted.
    pub fn begin(&mut self, number: u32) {
        self.began = number;
    }

    /// As the newest page has it.  `None`: there is none yet.
    pub fn chips(&self) -> Option<&[Chip; CHIPS]> {
        (self.last.number > 0).then_some(&self.last.chips)
    }

    /// Something happened that should not wait for tomorrow.
    pub fn due(&self, mem: Memories<'_, '_>, view: &View<'_>) -> bool {
        let mut noted = false;
        for m in mem.iter_mut() {
            m.wear(&mut |w| noted |= w.noted());
        }
        let changed = |c: usize| view.state(c) != self.last.chips[c].state;
        self.written && (noted || (0..CHIPS).any(changed))
    }

    /// A piece of a round: a sector or so.  `true`: that was the last.
    /// `buf` is scratch.
    pub fn step(
        &mut self,
        mem: Memories<'_, '_>,
        view: &View<'_>,
        now: &Now,
        buf: &mut [u8; SECTOR],
    ) -> bool {
        for c in 0..CHIPS {
            self.known[c] &= view.there[c];
        }
        self.at = match self.at {
            At::Scan(CHIPS, _) => {
                self.scanned(view);
                At::Fill(0)
            }
            At::Scan(c, _) if self.known[c] || !view.there[c] => At::Scan(c + 1, 0),
            At::Scan(c, s) => {
                self.scan(c, s, mem, now.home);
                if s + 1 < PAGE_SECTORS {
                    At::Scan(c, s + 1)
                } else {
                    self.known[c] = true;
                    At::Scan(c + 1, 0)
                }
            }
            At::Fill(SECTORS) => {
                self.found = Default::default();
                At::Map(0)
            }
            At::Fill(s) => {
                if s < PAGE_SECTORS {
                    self.fill_pages(s, mem, view, now.home, buf);
                } else {
                    let at = s - PAGE_SECTORS;
                    self.fill_map(at / MAP_SECTORS, at % MAP_SECTORS, mem, view, now, buf);
                }
                At::Fill(s + 1)
            }
            At::Map(MAP_SECTORS) => At::Page,
            At::Map(part) => {
                self.map(part, mem, view, now, buf);
                At::Map(part + 1)
            }
            At::Page => {
                self.page(mem, view, now);
                self.at = At::Scan(0, 0);
                return true;
            }
        };
        false
    }

    // ── What is there ───────────────────────────────────────────────────

    fn scan(&mut self, c: usize, s: u32, mem: Memories<'_, '_>, home: u32) {
        let mut b = [0u8; PAGE];
        if s == 0 {
            self.ours[c] = false;
        }
        for i in 0..PER_SECTOR {
            let at = (FIRST + s) * SECTOR as u32 + i * PAGE as u32;
            if mem[c].read(at, &mut b).is_err() {
                continue;
            }
            let Some(p) = Page::decode(home, &b) else {
                continue;
            };
            self.ours[c] = true;
            if p.number > self.last.number {
                // A chip that was away may know more than the others did.
                let before = core::mem::replace(&mut self.last, p);
                if self.written {
                    self.last.starts = p.starts.max(before.starts);
                    self.last.minutes = p.minutes.max(before.minutes);
                    for (a, b) in self.last.chips.iter_mut().zip(before.chips) {
                        if b.erases > a.erases {
                            *a = b;
                        }
                    }
                }
            }
        }
    }

    fn scanned(&mut self, view: &View<'_>) {
        for c in 0..CHIPS {
            // No page of this box on it: a new chip, whose counts begin now.
            if view.there[c] && !self.ours[c] {
                self.last.chips[c] = Chip {
                    since: self.last.number + 1,
                    ..Chip::default()
                };
            }
        }
    }

    // ── Filling gaps ────────────────────────────────────────────────────

    fn fill_pages(
        &mut self,
        s: u32,
        mem: Memories<'_, '_>,
        view: &View<'_>,
        home: u32,
        buf: &mut [u8; SECTOR],
    ) {
        buf.fill(0xFF);
        let mut have = [0u16; CHIPS];
        let mut all = 0u16;
        // Pages to come, in a sector begun already, have to be blank.  After
        // a cut write they aren't, or when somebody else wrote there.
        let next = (self.last.number + 1) % PAGES;
        let begun = next / PER_SECTOR == s && next % PER_SECTOR != 0;
        let mut dirty = [false; CHIPS];
        let mut b = [0u8; PAGE];
        for i in (next % PER_SECTOR..PER_SECTOR).filter(|_| begun) {
            for c in (0..CHIPS).filter(|&c| view.there[c]) {
                let at = (FIRST + s) * SECTOR as u32 + i * PAGE as u32;
                dirty[c] |= mem[c].read(at, &mut b).is_ok() && b.iter().any(|&x| x != 0xFF);
            }
        }
        for i in 0..PER_SECTOR {
            let Some(number) = expected(self.last.number, PAGES, s * PER_SECTOR + i) else {
                continue;
            };
            for c in (0..CHIPS).filter(|&c| view.there[c]) {
                let at = (FIRST + s) * SECTOR as u32 + i * PAGE as u32;
                let good = mem[c].read(at, &mut b).is_ok()
                    && Page::decode(home, &b).is_some_and(|p| p.number == number);
                if good {
                    have[c] |= 1 << i;
                    all |= 1 << i;
                    buf[i as usize * PAGE..][..PAGE].copy_from_slice(&b);
                }
            }
        }
        for c in 0..CHIPS {
            if (have[c] == all && !dirty[c]) || !view.takes(c) {
                continue;
            }
            if mem[c].erase_sector(FIRST + s).is_err() {
                continue;
            }
            for i in (0..PER_SECTOR).filter(|i| all & 1 << i != 0) {
                let at = i as usize * PAGE;
                let to = (FIRST + s) * SECTOR as u32 + at as u32;
                let _ = mem[c].write(to, &buf[at..at + PAGE]);
            }
        }
    }

    fn fill_map(
        &mut self,
        slot: u32,
        part: u32,
        mem: Memories<'_, '_>,
        view: &View<'_>,
        now: &Now,
        buf: &mut [u8; SECTOR],
    ) {
        let Some(number) = expected(self.last.map, MAPS, slot) else {
            return;
        };
        let at = map_place(number, part);
        let good: [bool; CHIPS] = core::array::from_fn(|c| {
            view.there[c]
                && mem[c].read(at * SECTOR as u32, buf).is_ok()
                && is_map(buf, now.home, number, part)
        });
        let Some(from) = good.iter().position(|&g| g) else {
            return;
        };
        if !(0..CHIPS).any(|c| !good[c] && view.takes(c))
            || mem[from].read(at * SECTOR as u32, buf).is_err()
            || !is_map(buf, now.home, number, part)
        {
            return;
        }
        for c in (0..CHIPS).filter(|&c| !good[c] && view.takes(c)) {
            let _ =
                mem[c].erase_sector(at).is_ok() && mem[c].write(at * SECTOR as u32, buf).is_ok();
        }
    }

    // ── A new map and page ──────────────────────────────────────────────

    /// Part `part` of the newest map that any memory has, into `buf`.
    fn old_map(
        &self,
        part: u32,
        mem: Memories<'_, '_>,
        there: &[bool; 3],
        home: u32,
        buf: &mut [u8; SECTOR],
    ) {
        let newest = self.last.map;
        let fresh = {
            let c = part as usize / PARTS as usize;
            there[c] && !self.ours[c]
        };
        for number in (newest.saturating_sub(MAPS - 1).max(1)..=newest).rev() {
            for c in (0..CHIPS).filter(|&c| there[c] && !fresh) {
                let at = map_place(number, part) * SECTOR as u32;
                if mem[c].read(at, buf).is_ok() && is_map(buf, home, number, part) {
                    return;
                }
            }
        }
        buf.fill(0);
    }

    fn map(
        &mut self,
        part: u32,
        mem: Memories<'_, '_>,
        view: &View<'_>,
        now: &Now,
        buf: &mut [u8; SECTOR],
    ) {
        self.old_map(part, mem, &view.there, now.home, buf);
        let (c, first) = (
            part as usize / PARTS as usize,
            part as usize % PARTS as usize * PER_PART,
        );
        let found = &mut self.found[c];
        for (i, e) in buf[HEAD..].chunks_exact_mut(ENTRY).enumerate() {
            let s = first + i;
            if s >= MAPPED[c] {
                break;
            }
            let (mut cycles, mut slow) = (0, 0);
            mem[c].wear(&mut |w| {
                let failed;
                (cycles, slow, failed) = w.take(s);
                e[6] = e[6].saturating_add(failed.into());
                w.map_notes(s, |k| {
                    let n = match k {
                        Kind::EraseFailed | Kind::WriteFailed => return,
                        Kind::Wrong | Kind::ThreeBits => 7,
                        // The flash keeps its slowest erase there.
                        Kind::OneBit | Kind::TwoBits => 3,
                    };
                    e[n] = e[n].saturating_add(1);
                });
            });
            let total = u32::from_le_bytes([e[0], e[1], e[2], 0]) + u32::from(cycles);
            e[..3].copy_from_slice(&total.min(0xFF_FFFF).to_le_bytes()[..3]);
            e[3] = e[3].max(slow);
            if view.there[c] {
                e[4..6].copy_from_slice(&(view.holds)(c, s as u32).to_le_bytes());
            }
            found.sum += u64::from(total);
            if total > found.most {
                (found.most, found.worst) = (total, s as u16);
            }
            if e[6] > 0 {
                found.bad += 1;
                let kind = half(e, 4) & 0xF000;
                if (view.is_place)(s as u32) {
                    found.bad_places += 1;
                } else {
                    found.fixed |= kind == role::FIRMWARE || kind == role::WAITING;
                }
            }
        }
        let number = self.last.map + 1;
        buf[..4].copy_from_slice(&MAP_MAGIC);
        for (i, w) in [number, now.utc, view.number].into_iter().enumerate() {
            buf[4 + 4 * i..8 + 4 * i].copy_from_slice(&w.to_le_bytes());
        }
        buf[16..20].copy_from_slice(&[c as u8, (part % PARTS) as u8, VERSION, 0]);
        buf[20..24].copy_from_slice(&now.home.to_le_bytes());
        buf[24..28].fill(0);
        let k = map_crc(buf);
        buf[HEAD - 4..HEAD].copy_from_slice(&k.to_le_bytes());
        let at = map_place(number, part);
        for c in (0..CHIPS).filter(|&c| view.takes(c)) {
            let _ =
                mem[c].erase_sector(at).is_ok() && mem[c].write(at * SECTOR as u32, buf).is_ok();
        }
    }

    fn page(&mut self, mem: Memories<'_, '_>, view: &View<'_>, now: &Now) {
        let mut b = [0u8; PAGE];
        let mut notes = 0;
        let mut p = self.last;
        for c in 0..CHIPS {
            let mut sums = Sums::default();
            mem[c].wear(&mut |w| {
                sums = w.take_sums(|n| {
                    if notes < NOTES {
                        let [lo, hi] = n.sector.to_le_bytes();
                        let at = NOTES_AT + 4 * notes;
                        b[at..at + 4].copy_from_slice(&[c as u8, n.kind as u8, lo, hi]);
                        notes += 1;
                    }
                });
            });
            let (k, f) = (&mut p.chips[c], &self.found[c]);
            k.add(&sums);
            let more = view.mended[c].saturating_sub(self.mended[c]);
            k.mended = k.mended.saturating_add(more);
            self.mended[c] = view.mended[c];
            k.state = view.state(c);
            (k.most, k.worst, k.bad) = (f.most, f.worst, f.bad);
            k.mean = (f.sum / MAPPED[c] as u64) as u32;
            k.used = (u64::from(f.most) * 100 / u64::from(ENDURANCE[c])).min(255) as u8;
            let (places, needed) = view.places;
            let left = places.saturating_sub(needed + u32::from(f.bad_places));
            k.spare = (left * 100 / (places - needed)) as u8;
            k.warning = 0;
            if k.spare < SPARE_LOW {
                k.warning |= LOW_SPARE;
            }
            // Once can be a write that lost its power, and the check mends it.
            let lost = Kind::ThreeBits as usize - 1;
            let again = sums.events[lost] > 0 && self.last.chips[c].events[lost] > 0;
            if f.fixed || k.used >= 100 || again {
                k.warning |= UNRELIABLE;
            }
            // Not a chip that only the lock keeps behind.
            if view.takes(c) && !view.store[c] {
                k.warning |= READ_ONLY;
            }
        }
        if !self.written {
            p.starts += 1;
            if self.last.number > 0 {
                p.missed = p.missed.saturating_add(self.began.saturating_sub(p.state));
            }
        }
        p.number += 1;
        p.map += 1;
        p.utc = now.utc;
        p.minutes = p
            .minutes
            .saturating_add(now.minutes.saturating_sub(self.minutes));
        p.state = view.number;
        p.firmware = now.firmware;
        p.locked = view.locked;
        p.encode(now.home, notes as u8, &mut b);

        let (sector, offset) = Page::place(p.number);
        let at = sector * SECTOR as u32 + offset;
        for c in (0..CHIPS).filter(|&c| view.takes(c)) {
            let mut old = [0u8; PAGE];
            let free = if offset == 0 {
                mem[c].erase_sector(sector).is_ok()
            } else {
                // Else a cut write is there: the next round makes it good.
                mem[c].read(at, &mut old).is_ok() && old.iter().all(|&x| x == 0xFF)
            };
            if free && mem[c].write(at, &b).is_ok() {
                self.ours[c] = true;
            }
        }
        (self.last, self.minutes, self.written) = (p, now.minutes, true);
    }
}

#[cfg(test)]
#[path = "health_log_tests.rs"]
mod tests;
