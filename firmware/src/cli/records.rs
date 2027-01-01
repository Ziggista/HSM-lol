//! What the command line keeps in the key store, next to the keys: the
//! certificates of this box's keys, the register of certificates they have
//! issued, each CA's settings, and the log.
//!
//! ```text
//! KeyId bits  31–24  23–16  15–8  7–0
//! certificate 0      0x11   0x01  slot * 4 + part
//! register    0      0x11   0x02  page
//! CA settings 0      0x11   0x03  0
//! log         0      0x11   0x04  page
//! ```
//!
//! They are one object each, so as safe from power cuts as a key: a write
//! is there or it isn't.  Like the keys they go when the box is set up
//! again; the log alone is then written back.

use super::{No, Yes, BUF};
use crate::security::key_management::{AlgorithmId, KeyObject, KeyType, MAX_OBJECT_DATA_SIZE};
use crate::storage::KeyStore;
use heapless::Vec;
use pico2hsm_core::key::{AppletId, KeyId};
use sha2::{Digest, Sha256};

const CERT: u8 = 1;
const REGISTER: u8 = 2;
const SETTINGS: u8 = 3;
const LOG: u8 = 4;

pub const CERT_SLOTS: u8 = 6;
const PARTS: u8 = 4;
const REGISTER_PAGES: u8 = 3;
const LOG_PAGES: u8 = 3;
const _: () = assert!(
    (CERT_SLOTS * PARTS + REGISTER_PAGES + LOG_PAGES + 1) as u32
        == pico2hsm_layout::geometry::CONSOLE_OBJECTS
);

fn id(kind: u8, index: u8) -> KeyId {
    KeyId((AppletId::Console as u32) << 16 | u32::from(kind) << 8 | u32::from(index))
}

#[inline(never)] // keeps the KeyObject off the callers' frames
fn put(ks: &mut dyn KeyStore, at: KeyId, parts: &[&[u8]]) -> Yes {
    let mut o = KeyObject::new(
        KeyType::Generic,
        at.0,
        AppletId::Console,
        AlgorithmId::AesGcm,
    );
    for p in parts {
        o.private_key
            .extend_from_slice(p)
            .map_err(|_| No::Say("too long to store"))?;
    }
    ks.save_key(&o).map_err(|_| No::Store)
}

/// Call `f` with the record's bytes, if there is one.
#[inline(never)]
fn get<R>(ks: &mut dyn KeyStore, at: KeyId, f: impl FnOnce(&[u8]) -> R) -> Result<Option<R>, No> {
    match ks.fetch_key(at) {
        Ok(Some(o)) => Ok(Some(f(&o.private_key))),
        Ok(None) => Ok(None),
        Err(_) => Err(No::Store),
    }
}

fn erase(ks: &mut dyn KeyStore, at: KeyId) -> Yes {
    if get(ks, at, |_| ())?.is_some() {
        ks.erase_key(at).map_err(|_| No::Store)?;
    }
    Ok(())
}

// ─── Certificates ────────────────────────────────────────────────────────────

/// Key number, length (2), start of the SHA-256 (8).
const HEAD: usize = 11;
const PART: usize = MAX_OBJECT_DATA_SIZE - HEAD;
const _: () = assert!(PART * PARTS as usize >= BUF);

type Head = [u8; HEAD];

fn head(key: u8, der: &[u8]) -> Head {
    let mut h = [0; HEAD];
    h[0] = key;
    h[1..3].copy_from_slice(&(der.len() as u16).to_be_bytes());
    h[3..].copy_from_slice(&Sha256::digest(der)[..8]);
    h
}

fn cert_head(ks: &mut dyn KeyStore, slot: u8) -> Result<Option<Head>, No> {
    let h = get(ks, id(CERT, slot * PARTS), |b| {
        b.get(..HEAD)?.try_into().ok()
    })?;
    Ok(h.flatten())
}

fn cert_slot(ks: &mut dyn KeyStore, key: u8) -> Result<Option<(u8, Head)>, No> {
    for slot in 0..CERT_SLOTS {
        if let Some(h) = cert_head(ks, slot)?.filter(|h| h[0] == key) {
            return Ok(Some((slot, h)));
        }
    }
    Ok(None)
}

/// The certificate of `key` into `out`.  `false`: none is stored.
pub fn load_cert(ks: &mut dyn KeyStore, key: u8, out: &mut Vec<u8, BUF>) -> Result<bool, No> {
    out.clear();
    let Some((slot, h)) = cert_slot(ks, key)? else {
        return Ok(false);
    };
    for part in 0..PARTS {
        let took = get(ks, id(CERT, slot * PARTS + part), |b| {
            b.get(..HEAD) == Some(&h[..]) && out.extend_from_slice(&b[HEAD..]).is_ok()
        })?;
        match took {
            Some(true) => {}
            _ => break, // no more, or a part of an older one
        }
    }
    if head(key, out) != h {
        out.clear();
        return Err(No::Say(
            "the stored certificate is damaged: import it again",
        ));
    }
    Ok(true)
}

/// Store `der` as the certificate of `key`, in place of any other.
pub fn save_cert(ks: &mut dyn KeyStore, key: u8, der: &[u8]) -> Yes {
    let old = cert_slot(ks, key)?.map(|(slot, _)| slot);
    let mut free = None;
    for slot in 0..CERT_SLOTS {
        if free.is_none() && cert_head(ks, slot)?.is_none() {
            free = Some(slot);
        }
    }
    // The old one stays until the new one is whole, if there is room.
    let slot = free.or(old).ok_or(No::Say(
        "no room for another certificate: delete one with DC",
    ))?;
    let h = head(key, der);
    // The first part makes it count, so it goes last.
    for part in (0..PARTS).rev() {
        let at = usize::from(part) * PART;
        if at < der.len() {
            let end = der.len().min(at + PART);
            put(ks, id(CERT, slot * PARTS + part), &[&h, &der[at..end]])?;
        } else {
            erase(ks, id(CERT, slot * PARTS + part))?;
        }
    }
    match old {
        Some(old) if old != slot => erase_cert(ks, old),
        _ => Ok(()),
    }
}

fn erase_cert(ks: &mut dyn KeyStore, slot: u8) -> Yes {
    (0..PARTS).try_for_each(|part| erase(ks, id(CERT, slot * PARTS + part)))
}

/// `false`: there was none.
pub fn delete_cert(ks: &mut dyn KeyStore, key: u8) -> Result<bool, No> {
    match cert_slot(ks, key)? {
        Some((slot, _)) => erase_cert(ks, slot).map(|()| true),
        None => Ok(false),
    }
}

// ─── The register ────────────────────────────────────────────────────────────

/// Which CA: the start of the SHA-256 of its public key's DER.
pub type KeyCode = [u8; 8];

/// Its end isn't known.
pub const NO_END: u32 = u32::MAX;

/// A certificate that a CA on this box has issued.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Issued {
    pub ca: KeyCode,
    pub serial: [u8; 16],
    pub end: u32,
    /// 0: not revoked.
    pub revoked: u32,
    pub reason: u8,
    /// The start of its name, filled up with zeros.
    pub name: [u8; 16],
}

const ENTRY: usize = 8 + 16 + 4 + 4 + 1 + 16;
const PER_PAGE: usize = MAX_OBJECT_DATA_SIZE / ENTRY;
pub const REGISTER_SIZE: usize = PER_PAGE * REGISTER_PAGES as usize;
/// A revoked certificate stays on the list for this long after its end
/// (RFC 5280 3.3 wants it on one more list).
const KEEP: u32 = 60 * 86_400;

impl Issued {
    fn write(&self) -> [u8; ENTRY] {
        let mut b = [0; ENTRY];
        b[..8].copy_from_slice(&self.ca);
        b[8..24].copy_from_slice(&self.serial);
        b[24..28].copy_from_slice(&self.end.to_be_bytes());
        b[28..32].copy_from_slice(&self.revoked.to_be_bytes());
        b[32] = self.reason;
        b[33..].copy_from_slice(&self.name);
        b
    }

    /// `None`: an empty place.
    fn read(b: &[u8]) -> Option<Self> {
        let n = |i: usize| u32::from_be_bytes([b[i], b[i + 1], b[i + 2], b[i + 3]]);
        let e = Issued {
            ca: b[..8].try_into().ok()?,
            serial: b[8..24].try_into().ok()?,
            end: n(24),
            revoked: n(28),
            reason: b[32],
            name: b[33..ENTRY].try_into().ok()?,
        };
        (e.serial != [0; 16]).then_some(e)
    }

    /// Nobody needs to know of it any more.
    pub fn over(&self, now: u64) -> bool {
        self.end != NO_END && u64::from(self.end.saturating_add(KEEP)) < now
    }
}

/// Call `f` for each entry until it says `false`.
pub fn each_issued(ks: &mut dyn KeyStore, mut f: impl FnMut(&Issued) -> bool) -> Yes {
    for page in 0..REGISTER_PAGES {
        let go_on = get(ks, id(REGISTER, page), |b| {
            b.chunks_exact(ENTRY)
                .filter_map(Issued::read)
                .all(|e| f(&e))
        })?;
        if go_on == Some(false) {
            break;
        }
    }
    Ok(())
}

/// Write `new` over the entry with its CA and serial number, or into a free
/// place.
pub fn record(ks: &mut dyn KeyStore, new: &Issued, now: u64) -> Yes {
    let mut free = None;
    let mut at = None;
    for page in 0..REGISTER_PAGES {
        let found = get(ks, id(REGISTER, page), |b| {
            let mut free = None;
            for (i, e) in b.chunks_exact(ENTRY).map(Issued::read).enumerate() {
                match e {
                    Some(e) if e.ca == new.ca && e.serial == new.serial => return (Some(i), free),
                    Some(e) if !e.over(now) => {}
                    _ => free = free.or(Some(i)),
                }
            }
            let end = b.len() / ENTRY;
            (None, free.or((end < PER_PAGE).then_some(end)))
        })?;
        let (same, open) = found.unwrap_or((None, Some(0)));
        if let Some(i) = same {
            at = Some((page, i));
            break;
        }
        free = free.or(open.map(|i| (page, i)));
    }
    let (page, i) = at
        .or(free)
        .ok_or(No::Say("the register of issued certificates is full"))?;
    let mut b: Vec<u8, MAX_OBJECT_DATA_SIZE> = Vec::new();
    get(ks, id(REGISTER, page), |old| b.extend_from_slice(old))?;
    if b.len() < (i + 1) * ENTRY {
        b.resize((i + 1) * ENTRY, 0).map_err(|_| No::Store)?;
    }
    b[i * ENTRY..(i + 1) * ENTRY].copy_from_slice(&new.write());
    put(ks, id(REGISTER, page), &[&b])
}

// ─── A CA's settings ─────────────────────────────────────────────────────────

pub const URL: usize = 100;
pub type Url = heapless::String<URL>;

/// What a CA on this box remembers from one certificate to the next.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Settings {
    pub ca: KeyCode,
    /// The number of its last revocation list.
    pub crl_number: u64,
    /// Where its revocation list and its certificate can be found.
    pub crl_url: Url,
    pub ca_url: Url,
}

const SETTING: usize = 8 + 8 + 2 * (1 + URL);
/// As many as there is room for certificates of.
const SETTINGS_KEPT: usize = CERT_SLOTS as usize;

fn read_setting(b: &[u8]) -> Settings {
    let text = |at: usize| {
        let n = usize::from(b[at]).min(URL);
        let t = core::str::from_utf8(&b[at + 1..at + 1 + n]).unwrap_or("");
        Url::try_from(t).unwrap_or_default()
    };
    let mut s = Settings {
        crl_url: text(16),
        ca_url: text(17 + URL),
        ..Default::default()
    };
    s.ca.copy_from_slice(&b[..8]);
    s.crl_number = b[8..16].iter().fold(0, |n, &x| n << 8 | u64::from(x));
    s
}

pub fn settings(ks: &mut dyn KeyStore, ca: &KeyCode) -> Result<Settings, No> {
    let found = get(ks, id(SETTINGS, 0), |b| {
        b.chunks_exact(SETTING)
            .find(|s| s[..8] == ca[..])
            .map(read_setting)
    })?;
    Ok(found.flatten().unwrap_or(Settings {
        ca: *ca,
        ..Default::default()
    }))
}

pub fn save_settings(ks: &mut dyn KeyStore, s: &Settings) -> Yes {
    let mut one = [0u8; SETTING];
    one[..8].copy_from_slice(&s.ca);
    one[8..16].copy_from_slice(&s.crl_number.to_be_bytes());
    for (at, t) in [(16, &s.crl_url), (17 + URL, &s.ca_url)] {
        one[at] = t.len() as u8;
        one[at + 1..at + 1 + t.len()].copy_from_slice(t.as_bytes());
    }
    // The newest first; the one not used for longest falls off the end.
    let mut b: Vec<u8, { SETTING * SETTINGS_KEPT }> = Vec::new();
    let _ = b.extend_from_slice(&one);
    get(ks, id(SETTINGS, 0), |old| {
        for o in old.chunks_exact(SETTING).filter(|o| o[..8] != s.ca[..]) {
            if b.extend_from_slice(o).is_err() {
                break;
            }
        }
    })?;
    put(ks, id(SETTINGS, 0), &[&b])
}

// ─── The log ─────────────────────────────────────────────────────────────────

/// One thing that the box did.  Never a PIN or a share.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Event {
    /// Seconds since 1970; 0: the clock wasn't set.
    pub time: u32,
    /// b'S' for the serial port, or the applet that the PC used ('H', 'P', 'G').
    pub port: u8,
    /// Two letters, or INS and P1.
    pub what: [u8; 2],
    /// 0: none.
    pub key: u8,
    /// 9000, or why not.
    pub result: u16,
    /// The start of a certificate's SHA-256, or zeros.
    pub print: [u8; 8],
}

const EVENT: usize = 18;
const PAGE_HEAD: usize = 5;
pub const PAGE_EVENTS: usize = 120;
const PAGE: usize = PAGE_HEAD + PAGE_EVENTS * EVENT;
const _: () = assert!(PAGE <= MAX_OBJECT_DATA_SIZE);

impl Event {
    fn write(&self, b: &mut [u8]) {
        b[..4].copy_from_slice(&self.time.to_be_bytes());
        b[4] = self.port;
        b[5..7].copy_from_slice(&self.what);
        b[7] = self.key;
        b[8..10].copy_from_slice(&self.result.to_be_bytes());
        b[10..18].copy_from_slice(&self.print);
    }
    fn read(b: &[u8]) -> Self {
        let mut print = [0; 8];
        print.copy_from_slice(&b[10..18]);
        Event {
            time: u32::from_be_bytes([b[0], b[1], b[2], b[3]]),
            port: b[4],
            what: [b[5], b[6]],
            key: b[7],
            result: u16::from_be_bytes([b[8], b[9]]),
            print,
        }
    }
}

/// The log, also in memory, so that it outlives a new set-up.  A ring of
/// pages: page number (4), events on it (1), events.
pub struct Log {
    pages: [[u8; PAGE]; LOG_PAGES as usize],
    read: bool,
    /// The store may have lost pages that are still here.
    rewrite: bool,
}

impl Log {
    pub const fn new() -> Self {
        Log {
            pages: [[0; PAGE]; LOG_PAGES as usize],
            read: false,
            rewrite: false,
        }
    }

    /// The store was wiped or changed under the log.
    pub fn store_changed(&mut self) {
        self.rewrite = true;
    }

    fn number(&self, i: usize) -> u32 {
        let p = &self.pages[i];
        u32::from_be_bytes([p[0], p[1], p[2], p[3]])
    }

    /// Pages from the newest to the oldest.
    fn order(&self) -> [usize; LOG_PAGES as usize] {
        let mut o = [0, 1, 2];
        o.sort_unstable_by_key(|&i| core::cmp::Reverse(self.number(i)));
        o
    }

    fn read(&mut self, ks: &mut dyn KeyStore) -> Yes {
        if self.read {
            return Ok(());
        }
        for i in 0..LOG_PAGES {
            let page = &mut self.pages[usize::from(i)];
            get(ks, id(LOG, i), |b| {
                if b.len() <= PAGE && b.len() >= PAGE_HEAD {
                    page[..b.len()].copy_from_slice(b);
                }
            })?;
            page[4] = page[4].min(PAGE_EVENTS as u8);
        }
        self.read = true;
        Ok(())
    }

    fn save(&self, ks: &mut dyn KeyStore, i: usize) -> Yes {
        let p = &self.pages[i];
        let used = PAGE_HEAD + usize::from(p[4]) * EVENT;
        put(ks, id(LOG, i as u8), &[&p[..used]])
    }

    pub fn append(&mut self, ks: &mut dyn KeyStore, e: &Event) -> Yes {
        self.read(ks)?;
        let mut i = self.order()[0];
        let before = self.pages[i][4];
        let was = self.number(i);
        if was == 0 || usize::from(before) == PAGE_EVENTS {
            i = if was == 0 { 0 } else { self.order()[2] };
            self.pages[i].fill(0);
            self.pages[i][..4].copy_from_slice(&(was + 1).to_be_bytes());
        }
        let n = usize::from(self.pages[i][4]);
        e.write(&mut self.pages[i][PAGE_HEAD + n * EVENT..][..EVENT]);
        self.pages[i][4] += 1;
        // If this fails the event stays here, and the next one that can be
        // written takes it along.
        if core::mem::replace(&mut self.rewrite, true) {
            for other in (0..LOG_PAGES as usize).filter(|&o| o != i) {
                if self.number(other) != 0 {
                    self.save(ks, other)?;
                }
            }
        }
        self.save(ks, i)?;
        self.rewrite = false;
        Ok(())
    }

    /// The newest `n` events, newest first.
    pub fn newest(
        &mut self,
        ks: &mut dyn KeyStore,
        n: usize,
        mut f: impl FnMut(&Event) -> Yes,
    ) -> Yes {
        self.read(ks)?;
        let mut left = n;
        for i in self.order() {
            let p = &self.pages[i];
            let used = usize::from(p[4]) * EVENT;
            for e in p[PAGE_HEAD..PAGE_HEAD + used].chunks_exact(EVENT).rev() {
                if left == 0 {
                    return Ok(());
                }
                left -= 1;
                f(&Event::read(e))?;
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::protocol::sc_hsm::policy_tests::BlobStore;
    extern crate std;

    fn objects(ks: &BlobStore) -> usize {
        ks.blobs.len()
    }

    #[test]
    fn certificates_come_back_whole_or_not_at_all() {
        let mut ks = BlobStore::new();
        let mut out = Vec::new();
        assert_eq!(load_cert(&mut ks, 1, &mut out), Ok(false));
        let der = |n: usize, x: u8| (0..n).map(|i| i as u8 ^ x).collect::<std::vec::Vec<_>>();
        for (key, n) in [
            (1, 10),
            (2, PART),
            (3, PART + 1),
            (4, 7600),
            (5, BUF),
            (6, 5000),
        ] {
            save_cert(&mut ks, key, &der(n, key)).unwrap();
        }
        assert!(matches!(save_cert(&mut ks, 7, &der(9, 7)), Err(No::Say(_))));
        for (key, n) in [
            (1, 10),
            (2, PART),
            (3, PART + 1),
            (4, 7600),
            (5, BUF),
            (6, 5000),
        ] {
            assert_eq!(load_cert(&mut ks, key, &mut out), Ok(true));
            assert_eq!(&out[..], der(n, key));
        }
        // In place of another, shorter, without a free place and with one.
        save_cert(&mut ks, 4, &der(20, 9)).unwrap();
        assert_eq!(load_cert(&mut ks, 4, &mut out), Ok(true));
        assert_eq!(&out[..], der(20, 9));
        assert_eq!(delete_cert(&mut ks, 5), Ok(true));
        assert_eq!(delete_cert(&mut ks, 5), Ok(false));
        save_cert(&mut ks, 4, &der(7000, 1)).unwrap();
        assert_eq!(load_cert(&mut ks, 4, &mut out), Ok(true));
        assert_eq!(&out[..], der(7000, 1));
        assert!(objects(&ks) <= (CERT_SLOTS * PARTS) as usize);
        // A part that is gone.
        let (slot, _) = cert_slot(&mut ks, 4).unwrap().unwrap();
        ks.erase_key(id(CERT, slot * PARTS + 1)).unwrap();
        assert!(matches!(load_cert(&mut ks, 4, &mut out), Err(No::Say(_))));
        assert!(out.is_empty());
    }

    fn issued(n: u16, end: u32) -> Issued {
        let mut serial = [1; 16];
        serial[14..].copy_from_slice(&n.to_be_bytes());
        Issued {
            ca: [7; 8],
            serial,
            end,
            revoked: 0,
            reason: 0,
            name: [b'x'; 16],
        }
    }

    #[test]
    fn the_register_fills_up_and_reuses_what_is_over() {
        let mut ks = BlobStore::new();
        for n in 0..REGISTER_SIZE as u16 {
            record(&mut ks, &issued(n, if n == 50 { 10 } else { 1000 }), 5).unwrap();
        }
        assert!(matches!(
            record(&mut ks, &issued(999, 9), 5),
            Err(No::Say(_))
        ));
        // The same one again: in its place.
        let revoked = Issued {
            revoked: 6,
            reason: 1,
            ..issued(3, 1000)
        };
        record(&mut ks, &revoked, 5).unwrap();
        // 50 is over.
        record(&mut ks, &issued(999, 9), u64::from(KEEP) + 11).unwrap();
        let mut all = std::vec::Vec::new();
        each_issued(&mut ks, |e| {
            all.push(*e);
            true
        })
        .unwrap();
        assert_eq!(all.len(), REGISTER_SIZE);
        assert_eq!(all[3], revoked);
        assert_eq!(all[50], issued(999, 9));
    }

    #[test]
    fn settings_of_the_last_cas_are_kept() {
        let mut ks = BlobStore::new();
        let one = |i: u8| Settings {
            ca: [i; 8],
            crl_number: u64::from(i) << 33,
            crl_url: Url::try_from("http://a/b").unwrap(),
            ca_url: Url::new(),
        };
        for i in 1..=7 {
            save_settings(&mut ks, &one(i)).unwrap();
        }
        assert_eq!(settings(&mut ks, &[7; 8]).unwrap(), one(7));
        assert_eq!(settings(&mut ks, &[2; 8]).unwrap(), one(2));
        assert_eq!(settings(&mut ks, &[1; 8]).unwrap().crl_number, 0);
    }

    #[test]
    fn the_log_turns_over_and_outlives_a_wipe() {
        let mut ks = BlobStore::new();
        let mut log = Log::new();
        let e = |n: u32| Event {
            time: n,
            port: b'S',
            what: *b"GK",
            key: 3,
            result: 0x9000,
            print: [9; 8],
        };
        for n in 1..=1000 {
            log.append(&mut ks, &e(n)).unwrap();
        }
        let read = |log: &mut Log, ks: &mut BlobStore| {
            let mut all = std::vec::Vec::new();
            log.newest(ks, usize::MAX, |e| {
                all.push(e.time);
                Ok(())
            })
            .unwrap();
            all
        };
        let all = read(&mut log, &mut ks);
        assert!(all.len() > 2 * PAGE_EVENTS);
        assert!(all.iter().zip((1..=1000).rev()).all(|(a, b)| *a == b));
        // After a restart.
        assert_eq!(read(&mut Log::new(), &mut ks), all);
        // A new set-up wipes the store.
        ks.wipe_all().unwrap();
        log.store_changed();
        log.append(&mut ks, &e(1001)).unwrap();
        assert_eq!(read(&mut Log::new(), &mut ks).len(), all.len() + 1);
        // A failed write isn't forgotten.
        ks.fail_saves = true;
        assert_eq!(log.append(&mut ks, &e(1002)), Err(No::Store));
        ks.fail_saves = false;
        log.append(&mut ks, &e(1003)).unwrap();
        assert_eq!(read(&mut Log::new(), &mut ks)[..3], [1003, 1002, 1001]);
    }
}
