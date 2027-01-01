//! The key store of a chip without room for it: three memories outside,
//! none of them trusted, and a secure chip that knows the newest state.
//!
//! [`Medium`] makes the three look like one flash of [`SECTORS`] sectors
//! that nobody can turn back or change.  Storage V2, the PIN counters, the
//! binding block and the RSA stock sit on it unchanged, each on its own
//! [`Area`], as they sit on internal flash elsewhere.
//!
//! # What is vouched for
//! The medium keeps a SHA-256 of every sector.  The hashes are grouped into
//! [`LEAVES`] leaves, and the **root** is a hash over the leaves' hashes and
//! the state's number.  The secure chip ([`Witness`]) holds number and root
//! of the newest state.  Every read is compared with its hash, so what comes
//! out is what the secure chip vouches for, or an error.  An old copy, a
//! swapped chip and a flipped bit all look the same: not the right content.
//!
//! # A change
//! Nothing is ever overwritten in place.  A changed sector goes to a free
//! place on each memory, then the leaves, then a root page; the old state is
//! still whole on every memory.  Then the secure chip is told, and **at that
//! moment the new state counts**.  Only then the replaced places are erased,
//! so that a deleted key is gone when the command is answered.
//!
//! A power cut before that moment leaves the old state, and the command was
//! never answered.  The unfinished state is dropped, not finished: so no
//! memory's word is ever taken for anything.
//!
//! # The start ([`Medium::open`])
//! - Copies whose number and root match are in use.  Each sector may come
//!   from any of them; if one is missing everywhere, every sector of every
//!   memory is searched for content with the right hash.
//! - The others are brought up to date from them.
//! - All behind: [`Standing::Behind`].  Nothing is opened until somebody
//!   with the SO-PIN says so ([`Medium::accept`]).
//!
//! # Locked backups
//! With [`Medium::lock_backups`] on, changes reach the flash alone and the
//! backups fall behind, which is no error.  Unlocking catches them up.
//!
//! # Where things are (the same on all three)
//! ```text
//! 0..1 MiB, 3..4 MiB   places for sectors and leaves, in no order
//! 1..2 MiB             the installed firmware (not touched here)
//! 2 MiB..+128 KiB      root pages, 256 bytes each, a ring
//! sectors 628..768     health records (`health_log`): not vouched for
//! ```

use super::health_log::{self, role, HealthLog, Now, View};
use super::mirror::{Health, MirrorChip};
use super::retry_counter::CounterFlash;
use super::store_v2::{Media, StoreFlash};
use super::wear::Kind;
use crate::secure_chip::{ChipError, Secret, State};
use core::cell::RefCell;
use hmac::{Hmac, Mac};
use pico2hsm_core::error::StorageError;
use sha2::{Digest, Sha256};

const SECTOR: usize = pico2hsm_core::flash::SECTOR_SIZE;
/// Sectors the layers above see: binding, counters, RSA stock (36) and the
/// key store (255) of the 2 MB map.
pub const SECTORS: usize = 36 + 255;
/// Bytes each memory must have.
pub const MEMORY_BYTES: u32 = 4 << 20;
/// The flash, backup A, backup B.
pub const COPIES: usize = 3;

type Hash = [u8; 32];
/// Stands for a sector of nothing but FF, which is kept nowhere.
const BLANK: Hash = [0; 32];

/// Sectors a leaf covers: a hash and a place each.
const PER_LEAF: usize = 120;
pub const LEAVES: usize = SECTORS.div_ceil(PER_LEAF);
const PLACES_AT: usize = PER_LEAF * 32;
const _: () = assert!(PLACES_AT + 2 * PER_LEAF <= SECTOR);

/// Places on each memory for sectors and leaves.
const PLACES: usize = 512;
const NOWHERE: u16 = u16::MAX;
const ROOT_FIRST: u32 = 512;
const ROOT_SECTORS: u32 = 32;
const ROOT_LEN: usize = 256;
const ROOTS_PER_SECTOR: u32 = (SECTOR / ROOT_LEN) as u32;
const ROOTS: u32 = ROOT_SECTORS * ROOTS_PER_SECTOR;
const MAGIC: [u8; 8] = *b"HSM6ROOT";
/// Sectors [`Medium::wipe_ranges`] covers, as (first, count).
pub const OWN_SECTORS: [(u32, u32); 2] = [(0, 256), (512, 512)];

/// The sector of place `p`.
fn sector_of(p: u16) -> u32 {
    let p = u32::from(p);
    if p < 256 {
        p
    } else {
        768 + p - 256
    }
}

/// The place that sector `s` is, if it is one.
fn place_at(s: u32) -> Option<u16> {
    match s {
        0..=255 => Some(s as u16),
        768..=1023 => Some((s - 512) as u16),
        _ => None,
    }
}

/// Who knows the newest state.
pub trait Witness {
    /// `None`: it has never been told one.
    fn state(&mut self) -> Result<Option<State>, ChipError>;
    /// Make `next`, whose number is one above the last, the newest.  After
    /// an error nothing is known.
    fn commit(&mut self, next: &State) -> Result<(), ChipError>;
}

/// The secure chip that `secure_chip::vault` drives.
pub struct Vault;

impl Witness for Vault {
    /// A chip that knows none yet gets this board's link keys first, **for
    /// good**, so that no store key ever goes over a link that others know.
    fn state(&mut self) -> Result<Option<State>, ChipError> {
        let s = crate::secure_chip::vault::state()?;
        if s.is_none() {
            crate::secure_chip::vault::make_ours()?;
        }
        Ok(s)
    }
    fn commit(&mut self, next: &State) -> Result<(), ChipError> {
        crate::secure_chip::vault::commit_state(next)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Standing {
    /// In use.
    Ready,
    /// The secure chip doesn't answer.
    NoWitness,
    /// Every copy is this many states behind.  The newest of them can be
    /// read, but not written.
    Behind(u32),
    /// The memories belong to another device, or to none, or are damaged
    /// beyond repair.
    Foreign,
    /// No memory holds anything, and the secure chip knows a state.
    Empty,
    /// A change could not be finished.  A restart finds out.
    Stuck,
}

#[derive(Clone, Copy, Default)]
struct Set([u32; PLACES / 32]);

impl Set {
    fn has(&self, p: u16) -> bool {
        self.0[usize::from(p) / 32] & 1 << (p % 32) != 0
    }
    fn put(&mut self, p: u16) {
        self.0[usize::from(p) / 32] |= 1 << (p % 32);
    }
    fn take(&mut self, p: u16) {
        self.0[usize::from(p) / 32] &= !(1 << (p % 32));
    }
}

/// What is known about one memory.
struct Copy {
    /// It answered.
    there: bool,
    /// It holds the state in use, apart from what `bad` says.
    current: bool,
    /// Something on it was found damaged: [`Medium::sync`] is due.
    bad: bool,
    place: [u16; SECTORS],
    leaf: [u16; LEAVES],
    /// Taken by the state in use, by the change under way, or broken.
    used: Set,
    /// Taken by the change under way.
    fresh: Set,
    /// To be erased once the change counts.
    freed: Set,
    /// Where the search for a free place starts.
    next: u16,
    /// Where the root page of the state in use is.
    root_at: u32,
    /// Of the next root page.
    turn: u32,
}

impl Copy {
    const NEW: Self = Copy {
        there: false,
        current: false,
        bad: false,
        place: [NOWHERE; SECTORS],
        leaf: [NOWHERE; LEAVES],
        used: Set([0; PLACES / 32]),
        fresh: Set([0; PLACES / 32]),
        freed: Set([0; PLACES / 32]),
        next: 0,
        root_at: ROOTS - 1,
        turn: 0,
    };
}

/// A root page, decoded.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Root {
    number: u32,
    /// Goes up with every page on this memory: a repair writes another page
    /// for the same state.
    turn: u32,
    leaf: [u16; LEAVES],
    leaf_hash: [Hash; LEAVES],
}

fn root_hash(number: u32, leaves: &[Hash; LEAVES]) -> Hash {
    let mut h = Sha256::new();
    h.update(b"hsm6 state");
    h.update(number.to_be_bytes());
    h.update(leaves.as_flattened());
    h.finalize().into()
}

fn leaf_hash(leaf: usize, hashes: &[u8]) -> Hash {
    let mut h = Sha256::new();
    h.update(b"hsm6 leaf");
    h.update([leaf as u8]);
    h.update(hashes);
    h.finalize().into()
}

/// Bytes of hashes in leaf `i`.
fn leaf_len(i: usize) -> usize {
    (SECTORS - i * PER_LEAF).min(PER_LEAF) * 32
}

impl Root {
    const MAC_AT: usize = ROOT_LEN - 32;

    fn mac(key: &[u8; 32], page: &[u8; ROOT_LEN]) -> Hmac<Sha256> {
        let mut m = <Hmac<Sha256> as Mac>::new_from_slice(key).expect("any length will do");
        m.update(&page[..Self::MAC_AT]);
        m
    }
    fn encode(&self, key: &[u8; 32]) -> [u8; ROOT_LEN] {
        let mut b = [0u8; ROOT_LEN];
        b[..8].copy_from_slice(&MAGIC);
        b[8..12].copy_from_slice(&self.number.to_le_bytes());
        b[28..32].copy_from_slice(&self.turn.to_le_bytes());
        for i in 0..LEAVES {
            b[12 + 2 * i..14 + 2 * i].copy_from_slice(&self.leaf[i].to_le_bytes());
            b[32 + 32 * i..64 + 32 * i].copy_from_slice(&self.leaf_hash[i]);
        }
        let m = Self::mac(key, &b).finalize().into_bytes();
        b[Self::MAC_AT..].copy_from_slice(&m);
        b
    }
    /// The code over it says that this device wrote it, not that it is new.
    fn decode(b: &[u8; ROOT_LEN], key: &[u8; 32]) -> Option<Self> {
        if b[..8] != MAGIC || Self::mac(key, b).verify_slice(&b[Self::MAC_AT..]).is_err() {
            return None;
        }
        let mut r = Root {
            number: u32::from_le_bytes([b[8], b[9], b[10], b[11]]),
            turn: u32::from_le_bytes([b[28], b[29], b[30], b[31]]),
            leaf: [NOWHERE; LEAVES],
            leaf_hash: [BLANK; LEAVES],
        };
        for i in 0..LEAVES {
            r.leaf[i] = u16::from_le_bytes([b[12 + 2 * i], b[13 + 2 * i]]);
            r.leaf_hash[i].copy_from_slice(&b[32 + 32 * i..64 + 32 * i]);
        }
        Some(r)
    }
}
const _: () = assert!(32 + 32 * LEAVES <= Root::MAC_AT && 12 + 2 * LEAVES <= 28);

fn progress() {
    #[cfg(target_arch = "arm")]
    crate::watchdog::progress();
}

fn bump(n: &mut u16) {
    *n = n.saturating_add(1);
}

pub type Memory<'a> = &'a mut (dyn MirrorChip + Send);
pub type Chip<'a> = &'a mut (dyn Witness + Send);

pub struct Medium<'a> {
    memory: [Memory<'a>; COPIES],
    witness: Chip<'a>,
    /// For the code over root pages.
    mac_key: Secret,
    copies: [Copy; COPIES],
    hash: [Hash; SECTORS],
    leaf_hash: [Hash; LEAVES],
    /// Leaves that the change under way touches.
    touched: [bool; LEAVES],
    number: u32,
    /// What the secure chip says: the same, unless all copies are behind.
    vouched: u32,
    key: Secret,
    standing: Standing,
    locked: bool,
    /// One sector, as the layers above see it; also scratch.
    buf: [u8; SECTOR],
    cached: Option<u16>,
    /// `buf` differs from what the memories hold.
    dirty: bool,
    health: Health,
    /// Where [`Medium::check_step`] goes on.
    check_at: u32,
    log: HealthLog,
    /// What the firmware's own check found: its copies are good.
    firmware_ok: [bool; COPIES],
}

impl<'a> Medium<'a> {
    /// `memory`: the flash, backup A, backup B.  `new_key`: the store key,
    /// should this device be new.
    pub fn open(
        memory: [Memory<'a>; COPIES],
        witness: Chip<'a>,
        mac_key: Secret,
        new_key: Secret,
        locked: bool,
    ) -> Self {
        let mut m = Self::idle(memory, witness, mac_key, locked);
        m.start(new_key);
        m.log.begin(m.number);
        m
    }

    /// Not opened, and never will be: for a device without its key.
    pub fn closed(memory: [Memory<'a>; COPIES], witness: Chip<'a>) -> Self {
        Self::idle(memory, witness, Secret::default(), true)
    }

    fn idle(
        memory: [Memory<'a>; COPIES],
        witness: Chip<'a>,
        mac_key: Secret,
        locked: bool,
    ) -> Self {
        Medium {
            memory,
            witness,
            mac_key,
            copies: [Copy::NEW; COPIES],
            hash: [BLANK; SECTORS],
            leaf_hash: [BLANK; LEAVES],
            touched: [false; LEAVES],
            number: 0,
            vouched: 0,
            key: Secret::default(),
            standing: Standing::NoWitness,
            locked,
            buf: [0; SECTOR],
            cached: None,
            dirty: false,
            health: Health::default(),
            check_at: 0,
            log: HealthLog::NEW,
            firmware_ok: [true; COPIES],
        }
    }

    fn start(&mut self, new_key: Secret) {
        for c in 0..COPIES {
            progress();
            self.copies[c].there = self.memory[c].probe() && self.set_protection(c);
        }
        let vouched = match self.witness.state() {
            Ok(s) => s,
            Err(_) => return,
        };
        let Some(s) = vouched else {
            // State 1 alone, and no secure chip that knows it: this very step
            // was cut short before.
            self.standing =
                if (0..COPIES).any(|c| self.newest(c, u32::MAX).is_some_and(|r| r.number > 1)) {
                    Standing::Foreign
                } else {
                    self.create(new_key)
                };
            return;
        };
        self.vouched = s.number;
        if s.root == BLANK {
            // Wiped.  Whatever the memories hold opens with no key.
            self.standing = self.create(new_key);
            return;
        }
        self.key = s.key.clone();
        let heads: [Option<Root>; COPIES] = core::array::from_fn(|c| {
            self.find_root(c, |r| {
                r.number == s.number && root_hash(r.number, &r.leaf_hash) == s.root
            })
        });
        if let Some(r) = heads.iter().flatten().next() {
            self.standing = if self.load_state(*r, &heads) {
                Standing::Ready
            } else {
                Standing::Foreign
            };
            self.catch_up();
            return;
        }
        // Only older ones, or other ones with the same number, or nothing.
        let old = (0..COPIES)
            .filter_map(|c| self.newest(c, s.number))
            .max_by_key(|r| r.number);
        self.standing = match old {
            Some(r) => {
                let same = |x: &Root| x.number == r.number && x.leaf_hash == r.leaf_hash;
                let heads = core::array::from_fn(|c| self.find_root(c, same));
                if self.load_state(r, &heads) && self.health.unrepaired == 0 {
                    Standing::Behind(s.number - r.number)
                } else {
                    Standing::Foreign
                }
            }
            None if (0..COPIES).any(|c| self.newest(c, u32::MAX).is_some()) => Standing::Foreign,
            None => Standing::Empty,
        };
    }

    // ── Root pages ──────────────────────────────────────────────────────

    fn read_root(&mut self, c: usize, at: u32) -> Option<Root> {
        let mut b = [0u8; ROOT_LEN];
        let offset = ROOT_FIRST * SECTOR as u32 + at * ROOT_LEN as u32;
        self.memory[c].read(offset, &mut b).ok()?;
        Root::decode(&b, &self.mac_key)
    }

    fn find_root(&mut self, c: usize, want: impl Fn(&Root) -> bool) -> Option<Root> {
        let mut best: Option<Root> = None;
        for at in 0..if self.copies[c].there { ROOTS } else { 0 } {
            let Some(r) = self.read_root(c, at) else {
                continue;
            };
            self.copies[c].turn = self.copies[c].turn.max(r.turn.saturating_add(1));
            if want(&r) && best.map_or(true, |b| r.turn > b.turn) {
                self.copies[c].root_at = at;
                best = Some(r);
            }
        }
        best
    }

    /// The newest state below number `below` on memory `c`.
    fn newest(&mut self, c: usize, below: u32) -> Option<Root> {
        if !self.copies[c].there {
            return None;
        }
        (0..ROOTS)
            .filter_map(|at| self.read_root(c, at))
            .filter(|r| r.number < below)
            .max_by_key(|r| r.number)
    }

    /// Write the root page of the state `number`.  The one before stays.
    fn write_root(&mut self, c: usize, number: u32) -> bool {
        let page = Root {
            number,
            turn: self.copies[c].turn,
            leaf: self.copies[c].leaf,
            leaf_hash: self.leaf_hash,
        }
        .encode(&self.mac_key);
        self.copies[c].turn = self.copies[c].turn.saturating_add(1);
        let mut at = (self.copies[c].root_at + 1) % ROOTS;
        // A page that a cut change left there, or a broken one: on to the
        // next sector.  The one with the newest state is never erased.
        let mut old = [0u8; ROOT_LEN];
        let offset = |at: u32| ROOT_FIRST * SECTOR as u32 + at * ROOT_LEN as u32;
        for _ in 0..3 {
            if at % ROOTS_PER_SECTOR == 0 {
                let s = ROOT_FIRST + at / ROOTS_PER_SECTOR;
                if self.memory[c].erase_sector(s).is_err() {
                    at = (at + ROOTS_PER_SECTOR) % ROOTS;
                    continue;
                }
            }
            let free =
                self.memory[c].read(offset(at), &mut old).is_ok() && old.iter().all(|&b| b == 0xFF);
            if free && self.memory[c].write(offset(at), &page).is_ok() {
                self.copies[c].root_at = at;
                return true;
            }
            at = (at / ROOTS_PER_SECTOR + 1) * ROOTS_PER_SECTOR % ROOTS;
        }
        false
    }

    // ── Places ──────────────────────────────────────────────────────────

    fn read_place(&mut self, c: usize, p: u16) -> bool {
        usize::from(p) < PLACES
            && self.memory[c]
                .read(sector_of(p) * SECTOR as u32, &mut self.buf)
                .is_ok()
    }

    /// For the health records: `p` no longer holds what was put there.
    fn wrong(&mut self, c: usize, p: u16) {
        if usize::from(p) < PLACES {
            self.memory[c].wear(&mut |w| w.note(sector_of(p), Kind::Wrong));
        }
    }

    /// Erase `p` unless it is blank.
    fn clear_place(&mut self, c: usize, p: u16) -> bool {
        let s = sector_of(p);
        let mut b = [0u8; 256];
        let blank = (0..SECTOR / b.len()).all(|i| {
            let at = s * SECTOR as u32 + (i * b.len()) as u32;
            self.memory[c].read(at, &mut b).is_ok() && b.iter().all(|&x| x == 0xFF)
        });
        blank || self.memory[c].erase_sector(s).is_ok()
    }

    /// Put `buf` into a free place on memory `c`.
    fn store(&mut self, c: usize) -> Option<u16> {
        progress();
        let mut tries = 0;
        for i in 0..PLACES as u16 {
            let p = (self.copies[c].next + i) % PLACES as u16;
            if self.copies[c].used.has(p) {
                continue;
            }
            // A place that doesn't take it stays "used" until the next start.
            self.copies[c].used.put(p);
            if self.clear_place(c, p)
                && self.memory[c]
                    .write(sector_of(p) * SECTOR as u32, &self.buf)
                    .is_ok()
            {
                self.copies[c].fresh.put(p);
                self.copies[c].next = (p + 1) % PLACES as u16;
                return Some(p);
            }
            bump(&mut self.health.chip_errors);
            tries += 1;
            if tries == 3 {
                break;
            }
        }
        None
    }

    /// `p` holds something the change under way replaces.
    fn release(&mut self, c: usize, p: u16) {
        if p == NOWHERE {
            return;
        }
        if self.copies[c].fresh.has(p) {
            // No state ever named it.
            if self.clear_place(c, p) {
                self.copies[c].used.take(p);
            }
            self.copies[c].fresh.take(p);
        } else {
            self.copies[c].freed.put(p);
        }
    }

    /// Put the hashes of leaf `i`, and where memory `c` has them, into `buf`.
    fn leaf_to_buf(&mut self, c: usize, i: usize) {
        self.cached = None;
        self.buf.fill(0);
        let hashes = &self.hash[i * PER_LEAF..][..leaf_len(i) / 32];
        self.buf[..leaf_len(i)].copy_from_slice(hashes.as_flattened());
        for (n, b) in self.buf[PLACES_AT..].chunks_exact_mut(2).enumerate() {
            let p = self.copies[c].place.get(i * PER_LEAF + n);
            if n < PER_LEAF {
                b.copy_from_slice(&p.copied().unwrap_or(NOWHERE).to_le_bytes());
            }
        }
    }

    fn store_leaf(&mut self, c: usize, i: usize) -> bool {
        self.leaf_to_buf(c, i);
        let Some(p) = self.store(c) else {
            return false;
        };
        let old = core::mem::replace(&mut self.copies[c].leaf[i], p);
        self.release(c, old);
        true
    }

    /// Memory `c` takes part in changes.
    fn takes(&self, c: usize) -> bool {
        self.copies[c].current && !(c > 0 && self.locked)
    }

    fn drop_copy(&mut self, c: usize) {
        self.copies[c].current = false;
    }

    // ── The start ───────────────────────────────────────────────────────

    /// A new device: an empty state number 1.
    fn create(&mut self, key: Secret) -> Standing {
        self.key = key;
        self.standing = Standing::Ready;
        for c in 0..COPIES {
            self.copies[c].current = self.copies[c].there;
        }
        self.touched = [true; LEAVES];
        match self.commit() {
            Ok(()) => Standing::Ready,
            Err(_) => Standing::Stuck,
        }
    }

    /// Take `root` as the state in use, from the memories that have it.
    /// `false`: a leaf is gone everywhere.
    fn load_state(&mut self, root: Root, heads: &[Option<Root>; COPIES]) -> bool {
        self.number = root.number;
        self.leaf_hash = root.leaf_hash;
        for i in 0..LEAVES {
            let mut known = false;
            for c in 0..COPIES {
                let Some(h) = &heads[c] else { continue };
                if self.read_place(c, h.leaf[i]) && self.take_leaf(i, Some(c)) {
                    self.copies[c].leaf[i] = h.leaf[i];
                    self.copies[c].used.put(h.leaf[i]);
                    known = true;
                } else {
                    self.copies[c].bad = true;
                }
            }
            if !known && !self.search_leaf(i) {
                return false;
            }
        }
        for c in 0..COPIES {
            self.copies[c].current = heads[c].is_some();
        }
        self.verify();
        true
    }

    /// `buf` is leaf `i`?  Then take its hashes, and its places for `c`.
    fn take_leaf(&mut self, i: usize, c: Option<usize>) -> bool {
        if leaf_hash(i, &self.buf[..leaf_len(i)]) != self.leaf_hash[i] {
            return false;
        }
        for n in 0..leaf_len(i) / 32 {
            let s = i * PER_LEAF + n;
            self.hash[s].copy_from_slice(&self.buf[32 * n..32 * n + 32]);
            if let Some(c) = c {
                let at = PLACES_AT + 2 * n;
                self.copies[c].place[s] = u16::from_le_bytes([self.buf[at], self.buf[at + 1]]);
            }
        }
        true
    }

    fn search_leaf(&mut self, i: usize) -> bool {
        (0..COPIES).any(|c| {
            self.copies[c].there
                && (0..PLACES as u16).any(|p| {
                    progress();
                    self.read_place(c, p) && self.take_leaf(i, None)
                })
        })
    }

    /// Read all that the copies in use should hold.  What one lacks is
    /// forgotten there; what all lack is searched for.
    fn verify(&mut self) {
        let mut missing = false;
        for s in 0..SECTORS {
            if self.hash[s] == BLANK {
                for c in &mut self.copies {
                    c.place[s] = NOWHERE;
                }
                continue;
            }
            let mut found = false;
            for c in 0..COPIES {
                if !self.copies[c].current {
                    continue;
                }
                progress();
                let p = self.copies[c].place[s];
                if self.read_place(c, p) && Sha256::digest(self.buf)[..] == self.hash[s] {
                    self.copies[c].used.put(p);
                    found = true;
                } else {
                    self.copies[c].place[s] = NOWHERE;
                    self.copies[c].bad = true;
                    self.wrong(c, p);
                }
            }
            missing |= !found;
        }
        if missing {
            for c in 0..COPIES {
                if self.copies[c].there {
                    self.search(c);
                    // Its loose parts are in use now.
                    self.copies[c].bad |= !self.copies[c].current;
                    self.copies[c].current = true;
                }
            }
        }
        for s in 0..SECTORS {
            if self.hash[s] != BLANK && self.copies.iter().all(|c| c.place[s] == NOWHERE) {
                bump(&mut self.health.unrepaired);
            }
        }
    }

    /// Forget what memory `c` turns out not to have of the state in use.
    fn recheck(&mut self, c: usize) {
        self.cached = None;
        self.copies[c].used = Set::default();
        for s in 0..SECTORS {
            progress();
            let p = self.copies[c].place[s];
            if self.hash[s] != BLANK
                && self.read_place(c, p)
                && Sha256::digest(self.buf)[..] == self.hash[s]
            {
                self.copies[c].used.put(p);
            } else {
                self.copies[c].place[s] = NOWHERE;
            }
        }
        // They are written anew.
        self.copies[c].leaf = [NOWHERE; LEAVES];
    }

    /// Look through memory `c` for content that the state names and that
    /// `c` isn't known to have.
    fn search(&mut self, c: usize) {
        self.cached = None;
        for p in 0..PLACES as u16 {
            progress();
            if self.copies[c].used.has(p) || !self.read_place(c, p) {
                continue;
            }
            if self.buf.iter().all(|&b| b == 0xFF) {
                continue;
            }
            let h: Hash = Sha256::digest(self.buf).into();
            let wanted = |s: &usize| self.hash[*s] == h && self.copies[c].place[*s] == NOWHERE;
            if let Some(s) = (0..SECTORS).find(wanted) {
                self.copies[c].place[s] = p;
                self.copies[c].used.put(p);
            }
        }
    }

    // ── Repair ──────────────────────────────────────────────────────────

    /// Bring every memory that can be written to the state in use.
    fn catch_up(&mut self) {
        for c in 0..COPIES {
            let k = &self.copies[c];
            if k.there && (!k.current || k.bad) && !(c > 0 && self.locked) {
                self.sync(c);
            }
        }
    }

    /// Bring memory `c` to the state in use.  What it has of it is kept,
    /// the rest comes from the others, and everything else is erased.
    fn sync(&mut self, c: usize) -> bool {
        if self.standing != Standing::Ready || self.commit().is_err() {
            return false;
        }
        let was_current = self.copies[c].current;
        self.recheck(c);
        self.search(c);
        let mut n = 0;
        for s in 0..SECTORS {
            if self.hash[s] == BLANK || self.copies[c].place[s] != NOWHERE {
                continue;
            }
            // Lost everywhere: it stays lost, here too.
            if self.load(s).is_err() {
                continue;
            }
            let Some(p) = self.store(c) else {
                self.drop_copy(c);
                return false;
            };
            self.copies[c].place[s] = p;
            n += 1;
        }
        let ok = (0..LEAVES).all(|i| self.store_leaf(c, i)) && self.write_root(c, self.number);
        self.copies[c].current = ok;
        self.copies[c].bad = false;
        self.copies[c].fresh = Set::default();
        if !ok {
            return false;
        }
        if was_current {
            let count = match c {
                0 => &mut self.health.internal_repaired,
                _ => &mut self.health.chip_repaired[c - 1],
            };
            *count = count.saturating_add(n.max(1));
        }
        // What the state no longer names, a deleted key for one.
        self.copies[c].used = Set::default();
        for p in self.copies[c].place.iter().chain(&self.copies[c].leaf) {
            if *p != NOWHERE {
                self.copies[c].used.put(*p);
            }
        }
        self.copies[c].freed = Set::default();
        for p in 0..PLACES as u16 {
            progress();
            if !self.copies[c].used.has(p) && !self.clear_place(c, p) {
                self.copies[c].used.put(p);
                bump(&mut self.health.chip_errors);
            }
        }
        true
    }

    /// A piece of the daily check: one sector of one memory.  `true`: that
    /// was the last one.
    pub fn check_step(&mut self) -> bool {
        if self.standing != Standing::Ready {
            return true;
        }
        let (c, p) = (
            self.check_at as usize / PLACES,
            (self.check_at as usize % PLACES) as u16,
        );
        if p == 0 {
            // Somebody may have put it back, or pulled it out.
            self.copies[c].there = self.memory[c].probe() && self.set_protection(c);
            if !self.copies[c].there {
                self.drop_copy(c);
            }
        }
        if self.commit().is_err() {
            return true;
        }
        let k = &self.copies[c];
        if k.current {
            if let Some(s) = (0..SECTORS).find(|&s| k.place[s] == p) {
                if !self.read_place(c, p) || Sha256::digest(self.buf)[..] != self.hash[s] {
                    self.copies[c].place[s] = NOWHERE;
                    self.copies[c].used.take(p);
                    self.copies[c].bad = true;
                    self.wrong(c, p);
                }
                self.cached = None;
            } else if let Some(i) = (0..LEAVES).find(|&i| k.leaf[i] == p) {
                self.cached = None;
                if !self.read_place(c, p)
                    || leaf_hash(i, &self.buf[..leaf_len(i)]) != self.leaf_hash[i]
                {
                    self.copies[c].bad = true;
                    self.wrong(c, p);
                }
            } else if self.takes(c) && !k.used.has(p) && !self.clear_place(c, p) {
                self.copies[c].used.put(p);
                bump(&mut self.health.chip_errors);
            }
        }
        self.check_at += 1;
        if usize::from(p) == PLACES - 1 {
            if self.copies[c].current {
                let at = self.copies[c].root_at;
                let r = self.read_root(c, at);
                if !r.is_some_and(|r| r.number == self.number && r.leaf_hash == self.leaf_hash) {
                    self.copies[c].bad = true;
                }
            }
            let k = &self.copies[c];
            if k.there && (!k.current || k.bad) && !(c > 0 && self.locked) {
                self.sync(c);
            }
        }
        if self.check_at as usize == COPIES * PLACES {
            self.check_at = 0;
            return true;
        }
        false
    }

    /// Something was found damaged and can be put right now.
    pub fn repair_due(&self) -> bool {
        self.standing == Standing::Ready
            && (0..COPIES)
                .any(|c| self.copies[c].current && self.copies[c].bad && !(c > 0 && self.locked))
    }

    pub fn repair(&mut self) {
        self.catch_up();
    }

    /// Everything, now.
    pub fn check_all(&mut self) {
        self.check_at = 0;
        while !self.check_step() {}
    }

    // ── Health records ──────────────────────────────────────────────────

    /// The health log's turn, with what it may know.  Scratch: `buf`.
    fn with_log<R>(
        &mut self,
        f: impl FnOnce(&mut HealthLog, &mut [Memory<'a>; COPIES], &View<'_>, &mut [u8; SECTOR]) -> R,
    ) -> R {
        self.cached = None;
        let (copies, hash, locked) = (&self.copies, &self.hash, self.locked);
        let image = pico2hsm_u5boot::outside::IMAGE_AT / SECTOR as u32;
        let holds = |c: usize, s: u32| {
            let Some(p) = place_at(s) else {
                return match s {
                    _ if (image..ROOT_FIRST).contains(&s) => role::FIRMWARE + (s - image) as u16,
                    _ if (ROOT_FIRST..ROOT_FIRST + ROOT_SECTORS).contains(&s) => role::ROOTS,
                    _ if s >= health_log::FIRST && s < MEMORY_BYTES / SECTOR as u32 => {
                        health_log::role_of(s)
                    }
                    _ if s >= MEMORY_BYTES / SECTOR as u32 => role::WAITING,
                    _ => role::UNUSED,
                };
            };
            let k = &copies[c];
            if !k.current {
                role::UNKNOWN
            } else if let Some(n) = (0..SECTORS).find(|&n| k.place[n] == p && hash[n] != BLANK) {
                role::STORE + n as u16
            } else if let Some(n) = k.leaf.iter().position(|&l| l == p) {
                role::LEAF + n as u16
            } else if k.used.has(p) {
                role::ASIDE
            } else {
                role::FREE
            }
        };
        let health = &self.health;
        let view = View {
            there: core::array::from_fn(|c| copies[c].there),
            store: core::array::from_fn(|c| copies[c].current && !copies[c].bad),
            firmware: self.firmware_ok,
            locked,
            number: self.number,
            mended: [
                health.internal_repaired,
                health.chip_repaired[0],
                health.chip_repaired[1],
            ],
            holds: &holds,
            is_place: &|s| place_at(s).is_some(),
            places: (PLACES as u32, (SECTORS + LEAVES) as u32),
        };
        f(&mut self.log, &mut self.memory, &view, &mut self.buf)
    }

    /// A piece of the health log's round.  `true`: that was the last.  Only
    /// with the store in use: another box's memories are left alone.
    pub fn record_step(&mut self, now: &Now) -> bool {
        self.commit().is_err() || self.with_log(|log, mem, view, buf| log.step(mem, view, now, buf))
    }

    /// Something happened that the log should have before its next round.
    pub fn record_due(&mut self) -> bool {
        self.commit().is_ok() && self.with_log(|log, mem, view, _| log.due(mem, view))
    }

    pub fn note_firmware(&mut self, ok: [bool; COPIES]) {
        self.firmware_ok = ok;
    }

    /// As last recorded.
    pub fn records(&self) -> Option<&[health_log::Chip; COPIES]> {
        self.log.chips()
    }

    /// Bytes of the health records as memory `c` has them.
    pub fn read_record(&mut self, c: usize, at: u32, out: &mut [u8]) -> Result<(), StorageError> {
        let end = at.checked_add(out.len() as u32);
        if c >= COPIES || !end.is_some_and(|e| e <= health_log::SECTORS * SECTOR as u32) {
            return Err(StorageError::ReadError);
        }
        self.memory[c].read(health_log::FIRST * SECTOR as u32 + at, out)
    }

    // ── What the layers above see ───────────────────────────────────────

    pub fn standing(&self) -> Standing {
        self.standing
    }

    /// Of the state in use.
    pub fn number(&self) -> u32 {
        self.number
    }

    /// Goes into every key that the store is encrypted with.
    pub fn store_key(&self) -> &Secret {
        &self.key
    }

    /// Memories that hold the state in use, or are only kept from it by the
    /// backup lock.  With fewer than two no new keys are to be made.
    pub fn good_copies(&self) -> usize {
        (0..COPIES)
            .filter(|&c| {
                let k = &self.copies[c];
                k.there && (k.current && !k.bad || c > 0 && self.locked)
            })
            .count()
    }

    pub fn health(&self) -> Health {
        let ok = |c: usize| self.copies[c].current && !self.copies[c].bad;
        Health {
            chip_ok: [ok(1), ok(2)],
            main_lost: !ok(0),
            ..self.health
        }
    }

    fn load(&mut self, s: usize) -> Result<(), StorageError> {
        if self.cached == Some(s as u16) {
            return Ok(());
        }
        self.flush()?;
        self.cached = None;
        if self.hash[s] == BLANK {
            self.buf.fill(0xFF);
        } else if !(0..COPIES).any(|c| {
            if !self.copies[c].current || self.copies[c].place[s] == NOWHERE {
                return false;
            }
            let ok = self.read_place(c, self.copies[c].place[s])
                && Sha256::digest(self.buf)[..] == self.hash[s];
            if !ok && !self.copies[c].bad {
                self.copies[c].bad = true;
                self.wrong(c, self.copies[c].place[s]);
            }
            ok
        }) {
            return Err(StorageError::ReadError);
        }
        self.cached = Some(s as u16);
        Ok(())
    }

    /// With the backups locked and the flash gone, nothing can be changed.
    fn writable(&self) -> bool {
        self.standing == Standing::Ready && (0..COPIES).any(|c| self.takes(c))
    }

    fn readable(&self) -> bool {
        matches!(self.standing, Standing::Ready | Standing::Behind(_))
    }

    pub fn read(&mut self, sector: usize, at: usize, out: &mut [u8]) -> Result<(), StorageError> {
        if !self.readable() {
            return Err(StorageError::ReadError);
        }
        self.load(sector)?;
        out.copy_from_slice(&self.buf[at..at + out.len()]);
        Ok(())
    }

    /// As NOR flash does it: bits only go from 1 to 0.
    pub fn program(&mut self, sector: usize, at: usize, data: &[u8]) -> Result<(), StorageError> {
        if !self.writable() {
            return Err(StorageError::WriteError);
        }
        self.load(sector)?;
        for (b, d) in self.buf[at..at + data.len()].iter_mut().zip(data) {
            self.dirty |= *b & d != *b;
            *b &= d;
        }
        Ok(())
    }

    pub fn erase(&mut self, sector: usize) -> Result<(), StorageError> {
        if !self.writable() {
            return Err(StorageError::EraseError);
        }
        if self.cached != Some(sector as u16) {
            self.flush()?;
            self.cached = Some(sector as u16);
        }
        self.buf.fill(0xFF);
        self.dirty = true;
        Ok(())
    }

    /// Write the changed sector in `buf` to new places.
    fn flush(&mut self) -> Result<(), StorageError> {
        let Some(s) = self.cached.filter(|_| self.dirty).map(usize::from) else {
            return Ok(());
        };
        self.dirty = false;
        let h = if self.buf.iter().all(|&b| b == 0xFF) {
            BLANK
        } else {
            Sha256::digest(self.buf).into()
        };
        if h == self.hash[s] {
            return Ok(());
        }
        let mut kept = 0;
        for c in 0..COPIES {
            if !self.takes(c) {
                // Behind from now on.
                self.drop_copy(c);
                continue;
            }
            let p = if h == BLANK {
                Some(NOWHERE)
            } else {
                self.store(c)
            };
            let Some(p) = p else {
                self.drop_copy(c);
                continue;
            };
            let old = core::mem::replace(&mut self.copies[c].place[s], p);
            self.release(c, old);
            kept += 1;
        }
        self.hash[s] = h;
        self.touched[s / PER_LEAF] = true;
        if kept == 0 {
            self.standing = Standing::Stuck;
            return Err(StorageError::WriteError);
        }
        Ok(())
    }

    /// Make everything written so far the newest state.  After `Ok` it is
    /// on every memory in use, and what it replaced is erased.
    pub fn commit(&mut self) -> Result<(), StorageError> {
        if self.standing != Standing::Ready {
            return Err(StorageError::WriteError);
        }
        self.flush()?;
        if self.touched == [false; LEAVES] {
            return Ok(());
        }
        let r = self.commit_touched();
        if r.is_err() {
            self.standing = Standing::Stuck;
        }
        r
    }

    fn commit_touched(&mut self) -> Result<(), StorageError> {
        let number = self
            .vouched
            .checked_add(1)
            .ok_or(StorageError::WriteError)?;
        for i in 0..LEAVES {
            if !self.touched[i] {
                continue;
            }
            let hashes = &self.hash[i * PER_LEAF..][..leaf_len(i) / 32];
            self.leaf_hash[i] = leaf_hash(i, hashes.as_flattened());
            for c in 0..COPIES {
                if !self.takes(c) || !self.store_leaf(c, i) {
                    self.drop_copy(c);
                }
            }
        }
        for c in 0..COPIES {
            if self.copies[c].current && !self.write_root(c, number) {
                self.drop_copy(c);
            }
        }
        if !self.copies.iter().any(|c| c.current) {
            return Err(StorageError::WriteError);
        }
        let next = State {
            number,
            root: root_hash(number, &self.leaf_hash),
            key: self.key.clone(),
        };
        self.tell(&next)?;
        (self.number, self.vouched) = (number, number);
        self.touched = [false; LEAVES];
        // It counts.  Now what it replaced can go.
        for c in 0..COPIES {
            self.copies[c].fresh = Set::default();
            if !self.copies[c].current {
                continue;
            }
            for p in 0..PLACES as u16 {
                if !self.copies[c].freed.has(p) {
                    continue;
                }
                if self.clear_place(c, p) {
                    self.copies[c].used.take(p);
                } else {
                    bump(&mut self.health.chip_errors);
                }
            }
            self.copies[c].freed = Set::default();
        }
        Ok(())
    }

    fn tell(&mut self, next: &State) -> Result<(), StorageError> {
        for _ in 0..3 {
            if self.witness.commit(next).is_ok() {
                return Ok(());
            }
            // No answer doesn't mean that it didn't happen.
            match self.witness.state() {
                Ok(Some(s)) if s == *next => return Ok(()),
                Ok(s) if s.as_ref().map_or(0, |s| s.number) != self.vouched => break,
                _ => {}
            }
        }
        Err(StorageError::WriteError)
    }

    /// Keep changes off backup A and B, or let them catch up.
    pub fn lock_backups(&mut self, on: bool) {
        self.locked = on;
        for c in 1..COPIES {
            if self.copies[c].there {
                self.copies[c].there = self.set_protection(c);
            }
        }
        if !on {
            self.catch_up();
        }
    }

    /// `false`: a backup that refuses to be written although it may be.
    fn set_protection(&mut self, c: usize) -> bool {
        if c == 0 {
            return true;
        }
        // Not being able to lock a chip is no reason not to read it.
        let r = self.memory[c].protect(self.locked);
        self.locked || r.is_ok()
    }

    /// Take the old state that [`Standing::Behind`] shows for the newest.
    pub fn accept(&mut self) -> Result<(), StorageError> {
        if !matches!(self.standing, Standing::Behind(_)) {
            return Err(StorageError::IntegrityFailure);
        }
        if !(0..COPIES).any(|c| self.takes(c)) {
            return Err(StorageError::WriteError);
        }
        self.standing = Standing::Ready;
        self.touched = [true; LEAVES];
        self.commit()?;
        self.catch_up();
        Ok(())
    }

    /// An empty store under a new store key, whatever the memories hold.
    /// What was there can't be read any more, by anyone.
    pub fn reset(&mut self, new_key: Secret) -> Result<(), StorageError> {
        if self.standing == Standing::NoWitness {
            return Err(StorageError::WriteError);
        }
        self.key = new_key;
        self.hash = [BLANK; SECTORS];
        (self.cached, self.dirty) = (None, false);
        for c in 0..COPIES {
            let there = self.copies[c].there;
            let (root_at, turn) = (self.copies[c].root_at, self.copies[c].turn);
            self.copies[c] = Copy {
                there,
                current: there,
                root_at,
                turn,
                ..Copy::NEW
            };
        }
        self.standing = Standing::Ready;
        self.touched = [true; LEAVES];
        self.commit()
    }
}

// ─── Areas ───────────────────────────────────────────────────────────────────

/// A run of the medium's sectors: what one of the layers above sits on.
#[derive(Clone, Copy)]
pub struct Area {
    medium: &'static RefCell<Medium<'static>>,
    first: u32,
    sectors: u32,
}

// SAFETY: the medium is only used in thread mode, by one core; the cell
// itself only ever moves between statics there.
unsafe impl Send for Area {}

impl Area {
    pub const fn new(medium: &'static RefCell<Medium<'static>>, first: u32, sectors: u32) -> Self {
        Area {
            medium,
            first,
            sectors,
        }
    }

    pub fn medium(&self) -> &'static RefCell<Medium<'static>> {
        self.medium
    }

    fn each(
        &self,
        offset: u32,
        len: usize,
        f: &mut dyn FnMut(
            &mut Medium<'static>,
            usize,
            usize,
            core::ops::Range<usize>,
        ) -> Result<(), StorageError>,
    ) -> Result<(), StorageError> {
        let inside = u32::try_from(len)
            .ok()
            .and_then(|l| offset.checked_add(l))
            .is_some_and(|end| end <= self.sectors * SECTOR as u32);
        if !inside {
            return Err(StorageError::ReadError);
        }
        let mut m = self.medium.borrow_mut();
        let mut done = 0;
        while done < len {
            let at = offset as usize + done;
            let n = (SECTOR - at % SECTOR).min(len - done);
            let s = self.first as usize + at / SECTOR;
            f(&mut m, s, at % SECTOR, done..done + n)?;
            done += n;
        }
        Ok(())
    }

    pub fn read(&self, offset: u32, buf: &mut [u8]) -> Result<(), StorageError> {
        self.each(offset, buf.len(), &mut |m, s, at, r| {
            m.read(s, at, &mut buf[r])
        })
    }
    pub fn program(&self, offset: u32, data: &[u8]) -> Result<(), StorageError> {
        progress();
        self.each(offset, data.len(), &mut |m, s, at, r| {
            m.program(s, at, &data[r])
        })
    }
    pub fn erase_sector(&self, sector: u32) -> Result<(), StorageError> {
        progress();
        if sector >= self.sectors {
            return Err(StorageError::EraseError);
        }
        self.medium
            .borrow_mut()
            .erase((self.first + sector) as usize)
    }
}

impl StoreFlash for Area {
    fn media(&self) -> Media {
        Media::Nor
    }
    fn sectors(&self) -> u32 {
        self.sectors
    }
    fn read(&mut self, offset: u32, buf: &mut [u8]) -> Result<(), StorageError> {
        Area::read(self, offset, buf)
    }
    fn program(&mut self, offset: u32, data: &[u8]) -> Result<(), StorageError> {
        Area::program(self, offset, data)
    }
    fn erase_sector(&mut self, sector: u32) -> Result<(), StorageError> {
        Area::erase_sector(self, sector)
    }
}

impl CounterFlash for Area {
    fn read(&mut self, offset: u32, buf: &mut [u8]) -> Result<(), StorageError> {
        Area::read(self, offset, buf)
    }
    fn program(&mut self, offset: u32, data: &[u8]) -> Result<(), StorageError> {
        Area::program(self, offset, data)
    }
    fn erase_sector(&mut self, sector: u32) -> Result<(), StorageError> {
        Area::erase_sector(self, sector)
    }
}

#[cfg(test)]
#[path = "vouched_tests.rs"]
pub(crate) mod tests;
