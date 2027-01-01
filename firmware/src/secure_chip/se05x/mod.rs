//! The SE052F backend (NXP SE05x, applet 7.2).
//!
//! Written from NXP's Apache-2.0 "Plug & Trust" nano package and full
//! package and from AN12543's object rules.  **Not yet run on a chip**: the
//! tests use a model (`model.rs`) that NXP's own host code also accepts.
//!
//! How a gate is kept on the chip:
//!
//! - A **UserID object** holds the PIN key and the attempt limit.  The chip
//!   counts an attempt before it compares.  Nobody can read, overwrite or
//!   delete it.
//! - A **binary object** holds the secret.  Only a session opened with that
//!   UserID can read it; anyone may delete it.
//!
//! Access rules name the UserID by number, so a UserID that could be
//! deleted could be made again with a PIN key of an attacker's choice, and
//! the secret read.  That is why every [`seal`](SecureChip::seal) takes a
//! **new pair of numbers** and leaves the old UserID behind, a few dozen
//! bytes that guard nothing.  The pair with the highest number whose secret
//! exists is the current one, and the old secret goes last, so a power cut
//! leaves either the old seal or the new one.
//!
//! The counter object has no delete rule either.
//!
//! What the chip can't stop: someone with the board's link keys can delete
//! the secrets and use up the attempts.  They can't read a secret.

mod scp03;
mod state;
mod t1;

#[cfg(test)]
pub(crate) mod model;

pub use scp03::Keys;

use super::*;
use rand_core::RngCore;
use scp03::Channel;
use t1::T1;

/// 7-bit I2C address.
pub const I2C_ADDRESS: u8 = 0x48;

/// NXP's published first keys of the SE052F2 (OEF B501, "Plug & Trust"
/// `ex_sss_tp_scp03_keys.h`).  Good for nothing but finding a new chip.
const FACTORY_KEYS: Keys = Keys {
    enc: *b"\x3A\xE4\x41\xC7\x47\xE3\x2E\xBC\x16\xB3\xBB\x2D\x84\x3C\x6D\xD8",
    mac: *b"\x6C\x18\xF3\xD0\x8F\xEE\x1C\xB9\x6A\x3C\x8D\xE5\xD3\x53\x8A\xAA",
    dek: *b"\xB0\xE6\xA5\x69\x7D\xBD\x92\x92\x43\xA4\x82\xCF\x9E\x4D\x65\x22",
};

/// This board's link keys and its part of every PIN key, all from the
/// storage master key, and so from the fuses.
pub fn board_secrets(smk: &[u8; 32]) -> (Keys, Zeroizing<[u8; 32]>) {
    let mut k = Zeroizing::new([0u8; 80]);
    hkdf::Hkdf::<sha2::Sha256>::new(Some(b"pico2hsm-secure-chip"), smk)
        .expand(b"SE05x link keys, PIN secret", &mut k[..])
        .expect("80 bytes are not too many");
    let mut keys = Keys::default();
    keys.enc.copy_from_slice(&k[..16]);
    keys.mac.copy_from_slice(&k[16..32]);
    keys.dek.copy_from_slice(&k[32..48]);
    let mut pin = Zeroizing::new([0u8; 32]);
    pin.copy_from_slice(&k[48..]);
    (keys, pin)
}

/// No frame, or a bad one.
#[derive(Debug)]
pub struct NoAnswer;

/// The wires to the chip.  An error means that the chip did not
/// acknowledge, which it does whenever it has nothing to say.
pub trait Bus {
    fn write(&mut self, data: &[u8]) -> Result<(), NoAnswer>;
    fn read(&mut self, data: &mut [u8]) -> Result<(), NoAnswer>;
    fn sleep_ms(&mut self, ms: u32);
    /// Pull the reset pin low for at least 40 us, then let go of it.
    /// **Never drive it high.**
    fn reset(&mut self);
}

const APPLET: &[u8] = b"\xA0\x00\x00\x03\x96\x54\x53\x00\x00\x00\x01\x03\x00\x00\x00\x00";
/// The security domain that holds the link keys.
const KEY_DOMAIN: &[u8] = b"\xD2\x76\x00\x00\x85\x30\x4A\x43\x4F\x90\x03";
const KEY_VERSION: u8 = 0x0B;

const WRITE: u8 = 0x01;
const READ: u8 = 0x02;
const MANAGE: u8 = 0x04;
const IN_SESSION: u8 = 0x05;
/// The object is one to log in with.
const AUTH_OBJECT: u8 = 0x40;

const P1_BINARY: u8 = 0x06;
const P1_USER_ID: u8 = 0x07;
const P1_COUNTER: u8 = 0x08;
const P2_CREATE_SESSION: u8 = 0x1B;
const P2_CLOSE_SESSION: u8 = 0x1C;
const P2_MEMORY: u8 = 0x22;
const P2_LIST: u8 = 0x25;
const P2_EXISTS: u8 = 0x27;
const P2_DELETE: u8 = 0x28;
const P2_VERIFY_USER_ID: u8 = 0x2C;
const P2_ATTRIBUTES: u8 = 0x3B;
const P2_RANDOM: u8 = 0x49;

const TAG_SESSION: u8 = 0x10;
const TAG_POLICY: u8 = 0x11;
const TAG_ATTEMPTS: u8 = 0x12;
const TAG_1: u8 = 0x41;
const TAG_2: u8 = 0x42;
const TAG_3: u8 = 0x43;
const TAG_4: u8 = 0x44;

const MAY_READ: u32 = 0x0020_0000;
const MAY_WRITE: u32 = 0x0010_0000;
const MAY_DELETE: u32 = 0x0004_0000;
/// "Authentication object 0": whoever is in no session.
const NO_SESSION: u32 = 0;

/// This firmware's objects, in the range that is the user's:
/// `50 48 | 1 + gate | what | number`.
const OBJECTS: u32 = 0x5048_0000;
const COUNTER: u32 = OBJECTS;
const NUMBERS: u32 = 0x7FFF;

/// The gate's UserIDs, and with `SECRET` added its secrets.
const fn pair(gate: Gate, number: u32) -> u32 {
    OBJECTS + ((1 + gate as u32) << 16) + number
}
const SECRET: u32 = 0x8000;

/// Room for a command or an answer.  A list of objects is the longest.
const BUF: usize = 1024;
type Buf = Zeroizing<[u8; BUF]>;

/// A command's data, being put together after room for its header.
struct Cmd {
    buf: Buf,
    len: usize,
}

impl Cmd {
    fn new(cla: u8, ins: u8, p1: u8, p2: u8) -> Self {
        let mut buf = Zeroizing::new([0u8; BUF]);
        buf[..4].copy_from_slice(&[cla, ins, p1, p2]);
        Cmd { buf, len: 0 }
    }

    fn applet(ins: u8, p1: u8, p2: u8) -> Self {
        Self::new(0x80, ins, p1, p2)
    }

    /// Every caller's data is far below the 127 bytes of a short length.
    fn bytes(mut self, data: &[u8]) -> Self {
        let at = 5 + self.len;
        self.buf[at..at + data.len()].copy_from_slice(data);
        self.len += data.len();
        self
    }

    fn tlv(self, tag: u8, value: &[u8]) -> Self {
        debug_assert!(value.len() < 0x80);
        self.bytes(&[tag, value.len() as u8]).bytes(value)
    }

    fn id(self, tag: u8, id: u32) -> Self {
        self.tlv(tag, &id.to_be_bytes())
    }

    fn policy(self, rules: &[(u32, u32)]) -> Self {
        let mut c = self.bytes(&[TAG_POLICY, 9 * rules.len() as u8]);
        for (who, what) in rules {
            c = c
                .bytes(&[8])
                .bytes(&who.to_be_bytes())
                .bytes(&what.to_be_bytes());
        }
        c
    }

    /// This command, to be run in `session`.
    fn within(mut self, session: &[u8; 8]) -> Self {
        self.buf[4] = self.len as u8;
        let end = if self.len == 0 { 4 } else { 5 + self.len };
        Cmd::applet(IN_SESSION, 0, 0)
            .tlv(TAG_SESSION, session)
            .tlv(TAG_1, &self.buf[..end])
    }
}

/// The value of the first TLV with `tag`.
fn find(mut data: &[u8], tag: u8) -> Option<&[u8]> {
    loop {
        let (&t, rest) = data.split_first()?;
        let (&l, rest) = rest.split_first()?;
        let (len, rest) = match l {
            0..=0x7F => (usize::from(l), rest),
            0x81 => (usize::from(*rest.first()?), &rest[1..]),
            0x82 => (
                usize::from(u16::from_be_bytes([*rest.first()?, *rest.get(1)?])),
                &rest[2..],
            ),
            _ => return None,
        };
        let (value, rest) = rest.split_at_checked(len)?;
        if t == tag {
            return Some(value);
        }
        data = rest;
    }
}

/// Numbers in use for one gate.
#[derive(Default)]
struct Numbers {
    /// Highest UserID.
    user: Option<u32>,
    /// Lowest and highest secret.
    first: Option<u32>,
    last: Option<u32>,
}

struct Link {
    t1: T1,
    channel: Channel,
}

/// Which keys the chip answered to.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum KeySet {
    /// This board's own.
    Board,
    /// The published ones: a chip that nobody has set up.
    Factory,
}

pub struct Se05x<B: Bus> {
    bus: B,
    keys: Keys,
    /// Whether [`SecureChip::make_ours`] may put `keys` on the chip.
    may_take_over: bool,
    link: Option<Link>,
    key_set: Option<KeySet>,
    /// It answered to neither key set.  Not tried again before the next
    /// start, because the chip may count tries.
    foreign: bool,
}

/// What a command brought back.
struct Answer {
    buf: Buf,
    len: usize,
    sw: u16,
}

impl Answer {
    fn ok(self) -> Result<Self, ChipError> {
        if self.sw == 0x9000 {
            Ok(self)
        } else {
            Err(ChipError::Refused)
        }
    }

    fn find(&self, tag: u8) -> Result<&[u8], ChipError> {
        find(&self.buf[..self.len], tag).ok_or(ChipError::Link)
    }
}

impl<B: Bus> Se05x<B> {
    /// `keys` are this board's own link keys.  A build whose keys aren't
    /// secret must not put them on a chip: `may_take_over` is `false`.
    /// Nothing is sent yet.
    pub fn new(bus: B, keys: Keys, may_take_over: bool) -> Self {
        Self {
            bus,
            keys,
            may_take_over,
            link: None,
            key_set: None,
            foreign: false,
        }
    }

    #[cfg(test)]
    pub(crate) fn bus_mut(&mut self) -> &mut B {
        &mut self.bus
    }

    /// Whether a chip that knows this board answers, and to which keys.
    pub fn probe(&mut self) -> Result<KeySet, ChipError> {
        self.connect()?;
        self.key_set.ok_or(ChipError::Link)
    }

    fn connect(&mut self) -> Result<(), ChipError> {
        if self.link.is_some() {
            return Ok(());
        }
        // Only the reset pin is sure to end what the chip was at, be it
        // before a failure or before the main chip restarted.
        self.bus.reset();
        self.bus.sleep_ms(10);
        self.link = Some(self.link_to(APPLET)?);
        Ok(())
    }

    /// Select `aid` and open an encrypted channel to it.
    fn link_to(&mut self, aid: &[u8]) -> Result<Link, ChipError> {
        if self.foreign {
            return Err(ChipError::Link);
        }
        let bus = &mut self.bus;
        let mut t1 = T1::open(bus).map_err(|_| ChipError::Link)?;
        let mut buf = [0u8; 64];
        let mut plain = |tx: &[u8]| -> Result<([u8; 64], usize), ChipError> {
            let n = t1
                .transceive(bus, tx, &mut buf)
                .map_err(|_| ChipError::Link)?;
            match n.checked_sub(2) {
                Some(n) if buf[n..n + 2] == [0x90, 0] => Ok((buf, n)),
                _ => Err(ChipError::Link),
            }
        };
        let mut select = [0u8; 22];
        let n = 5 + aid.len();
        select[..5].copy_from_slice(&[0, 0xA4, 4, 0, aid.len() as u8]);
        select[5..n].copy_from_slice(aid);
        plain(&select[..n + 1])?;

        let mut host = [0u8; 8];
        crate::protocol::sc_hsm::FwRng.fill_bytes(&mut host);
        let mut update = [0x80, 0x50, KEY_VERSION, 0, 8, 0, 0, 0, 0, 0, 0, 0, 0];
        update[5..].copy_from_slice(&host);
        let (answer, n) = plain(&update)?;
        // One question, checked against both key sets: nothing is sent to
        // a chip whose keys don't fit.
        for (set, keys) in [
            (KeySet::Board, &self.keys),
            (KeySet::Factory, &FACTORY_KEYS),
        ] {
            if let Some((channel, auth)) = Channel::answer(keys, &host, &answer[..n]) {
                plain(&auth)?;
                self.key_set = Some(set);
                return Ok(Link { t1, channel });
            }
        }
        self.foreign = true;
        Err(ChipError::Link)
    }

    /// Send a command over the channel.  An error closes the link; a status
    /// word other than 9000 is not one, and is not authenticated.
    fn send(&mut self, cmd: Cmd) -> Result<Answer, ChipError> {
        self.connect()?;
        // Out of `self` until the answer is in, so any way out closes it.
        let mut link = self.link.take().ok_or(ChipError::Link)?;
        let a = Self::exchange(&mut self.bus, &mut link, cmd)?;
        self.link = Some(link);
        Ok(a)
    }

    fn exchange(bus: &mut B, link: &mut Link, cmd: Cmd) -> Result<Answer, ChipError> {
        let Cmd { mut buf, len } = cmd;
        let n = link
            .channel
            .wrap(&mut buf[..], len)
            .ok_or(ChipError::Link)?;
        let mut rx = Zeroizing::new([0u8; BUF]);
        let n = link
            .t1
            .transceive(bus, &buf[..n], &mut rx[..])
            .map_err(|_| ChipError::Link)?;
        let (len, sw) = link
            .channel
            .unwrap(&mut rx[..n])
            .map_err(|_| ChipError::Link)?;
        // 6982: the chip doesn't know this channel, so it has restarted.
        // 66A6: a million commands in 34 days, and only a reset ends that.
        if matches!(sw, 0x6982 | 0x66A6) {
            return Err(ChipError::Link);
        }
        Ok(Answer { buf: rx, len, sw })
    }

    /// Give the chip this board's own link keys in place of the published
    /// ones.  Does nothing if it has them.
    ///
    /// **Final in practice**: from then on only this board can talk to the
    /// chip.  A power cut leaves one key set or the other, and
    /// [`probe`](Self::probe) finds out which.
    pub fn take_over(&mut self) -> Result<(), ChipError> {
        if self.probe()? == KeySet::Board {
            return Ok(());
        }
        self.link = None;
        let mut link = self.link_to(KEY_DOMAIN)?;
        let mut cmd = Cmd::applet(0xD8, KEY_VERSION, 0x81).bytes(&[KEY_VERSION]);
        let mut checks = [KEY_VERSION; 10];
        for (key, check) in [&self.keys.enc, &self.keys.mac, &self.keys.dek]
            .into_iter()
            .zip(checks[1..].chunks_mut(3))
        {
            check.copy_from_slice(&scp03::block(key, &[1; 16])[..3]);
            cmd = cmd
                .bytes(&[0x88, 17, 16])
                .bytes(&scp03::block(&FACTORY_KEYS.dek, key))
                .bytes(&[3])
                .bytes(check);
        }
        let a = Self::exchange(&mut self.bus, &mut link, cmd)?.ok()?;
        if a.buf[..a.len] != checks {
            return Err(ChipError::Link);
        }
        match self.probe()? {
            KeySet::Board => Ok(()),
            KeySet::Factory => Err(ChipError::Refused),
        }
    }

    fn numbers(&mut self, gate: Gate) -> Result<Numbers, ChipError> {
        let mut found = Numbers::default();
        let mut seen = 0u16;
        loop {
            let a = self
                .send(
                    Cmd::applet(READ, 0, P2_LIST)
                        .tlv(TAG_1, &seen.to_be_bytes())
                        .tlv(TAG_2, &[0xFF]),
                )?
                .ok()?;
            let ids = a.find(TAG_2)?;
            for id in ids.chunks_exact(4) {
                let id = u32::from_be_bytes([id[0], id[1], id[2], id[3]]);
                let Some(n) = id.checked_sub(pair(gate, 0)).filter(|n| *n <= 0xFFFF) else {
                    continue;
                };
                let secret = n & SECRET != 0;
                let n = Some(n & NUMBERS);
                if !secret {
                    found.user = found.user.max(n);
                    continue;
                }
                found.last = found.last.max(n);
                if found.first.is_none() || n < found.first {
                    found.first = n;
                }
            }
            // 01: that was all; 02: there is more.
            if ids.is_empty() || a.find(TAG_1)? != [2] {
                return Ok(found);
            }
            seen = seen
                .checked_add((ids.len() / 4) as u16)
                .ok_or(ChipError::Link)?;
        }
    }

    fn exists(&mut self, id: u32) -> Result<bool, ChipError> {
        let a = self
            .send(Cmd::applet(MANAGE, 0, P2_EXISTS).id(TAG_1, id))?
            .ok()?;
        match a.find(TAG_1)? {
            [1] => Ok(true),
            [2] => Ok(false),
            _ => Err(ChipError::Link),
        }
    }

    /// Delete the gate's secrets with a number below `end`, lowest first:
    /// a power cut must not bring an older one back in force.
    fn delete_below(&mut self, gate: Gate, end: u32) -> Result<(), ChipError> {
        while let Some(n) = self.numbers(gate)?.first.filter(|n| *n < end) {
            let id = pair(gate, n) | SECRET;
            self.send(Cmd::applet(MANAGE, 0, P2_DELETE).id(TAG_1, id))?
                .ok()?;
        }
        Ok(())
    }

    /// Attempts left on a UserID, from the chip's own authenticated answer.
    fn attempts_left(&mut self, user: u32) -> Result<u8, ChipError> {
        let a = self
            .send(Cmd::applet(READ, 0, P2_ATTRIBUTES).id(TAG_1, user))?
            .ok()?;
        // Middleware and AN12543 disagree on this tag: 42 or 43.
        let v = a.find(TAG_2).or_else(|_| a.find(TAG_3))?;
        // Identifier (4), type, "is for logging in", failed attempts (2),
        // owner (4), attempts allowed (2).
        if v.len() < 14 || v[..4] != user.to_be_bytes() {
            return Err(ChipError::Link);
        }
        let failed = u16::from_be_bytes([v[6], v[7]]);
        let max = u16::from_be_bytes([v[12], v[13]]);
        // 0 would mean that the chip doesn't count.
        if max == 0 {
            return Err(ChipError::Refused);
        }
        Ok(max.saturating_sub(failed).min(255) as u8)
    }

    fn read_counter(&mut self) -> Result<u32, ChipError> {
        let a = self
            .send(Cmd::applet(READ, 0, 0).id(TAG_1, COUNTER))?
            .ok()?;
        a.find(TAG_1)?
            .try_into()
            .map(u32::from_be_bytes)
            .map_err(|_| ChipError::Link)
    }
}

impl<B: Bus> SecureChip for Se05x<B> {
    fn kind(&self) -> Kind {
        Kind::Se052f
    }

    fn is_ours(&self) -> bool {
        self.key_set == Some(KeySet::Board)
    }

    fn make_ours(&mut self) -> Result<(), ChipError> {
        if self.may_take_over {
            self.take_over()
        } else {
            Ok(())
        }
    }

    fn room(&mut self) -> Result<Option<Room>, ChipError> {
        let mut used = 0;
        for gate in [Gate::User, Gate::SecurityOfficer] {
            // Numbers are never used twice, so the highest tells how many.
            used += self.numbers(gate)?.user.map_or(0, |n| n + 1) as u16;
        }
        const PERSISTENT: u8 = 1;
        let a = self
            .send(Cmd::applet(MANAGE, 0, P2_MEMORY).tlv(TAG_1, &[PERSISTENT]))?
            .ok()?;
        // Four bytes on the SE052F, two on its relatives.
        let free = match a.find(TAG_1)? {
            v @ ([_, _] | [_, _, _, _]) => v.iter().fold(0, |n, b| n << 8 | u32::from(*b)),
            _ => return Err(ChipError::Link),
        };
        Ok(Some(Room { used, free }))
    }

    fn random(&mut self, out: &mut [u8]) -> Result<(), ChipError> {
        for part in out.chunks_mut(128) {
            let n = part.len() as u16;
            let a = self
                .send(Cmd::applet(MANAGE, 0, P2_RANDOM).tlv(TAG_1, &n.to_be_bytes()))?
                .ok()?;
            let r = a.find(TAG_1)?;
            if r.len() != part.len() {
                return Err(ChipError::Link);
            }
            part.copy_from_slice(r);
        }
        Ok(())
    }

    fn seal(
        &mut self,
        gate: Gate,
        pin: &[u8; PIN_KEY_LEN],
        attempts: u8,
        secret: &[u8; 32],
    ) -> Result<(), ChipError> {
        if attempts == 0 {
            return Err(ChipError::Refused);
        }
        let old = self.numbers(gate)?;
        let n = old.user.max(old.last).map_or(0, |n| n + 1);
        if n > NUMBERS {
            return Err(ChipError::Refused);
        }
        let user = pair(gate, n);
        self.send(
            Cmd::applet(WRITE | AUTH_OBJECT, P1_USER_ID, 0)
                .policy(&[(NO_SESSION, MAY_READ)])
                .tlv(TAG_ATTEMPTS, &u16::from(attempts).to_be_bytes())
                .id(TAG_1, user)
                .tlv(TAG_2, pin),
        )?
        .ok()?;
        self.send(
            Cmd::applet(WRITE, P1_BINARY, 0)
                .policy(&[(user, MAY_READ), (NO_SESSION, MAY_DELETE)])
                .id(TAG_1, user | SECRET)
                .tlv(TAG_2, &[0, 0])
                .tlv(TAG_3, &[0, 32])
                .tlv(TAG_4, secret),
        )?
        .ok()?;
        // The new seal is in force.  All older secrets go, also one that a
        // power cut left here before.
        self.delete_below(gate, n)
    }

    fn open(&mut self, gate: Gate, pin: &[u8; PIN_KEY_LEN]) -> Result<Secret, ChipError> {
        let n = self.numbers(gate)?.last.ok_or(ChipError::Empty)?;
        let user = pair(gate, n);
        if self.attempts_left(user)? == 0 {
            return Err(ChipError::Blocked);
        }
        let a = self
            .send(Cmd::applet(MANAGE, 0, P2_CREATE_SESSION).id(TAG_1, user))?
            .ok()?;
        let session: [u8; 8] = a.find(TAG_1)?.try_into().map_err(|_| ChipError::Link)?;
        let verify = Cmd::applet(MANAGE, 0, P2_VERIFY_USER_ID).tlv(TAG_1, pin);
        if self.send(verify.within(&session))?.sw != 0x9000 {
            // A session that failed can't be closed, only dropped with the
            // link.  The bare status word says nothing for sure; the count,
            // read over a new link, does.
            self.link = None;
            return Err(match self.attempts_left(user)? {
                0 => ChipError::Blocked,
                left => ChipError::Wrong(left),
            });
        }
        let read = Cmd::applet(READ, 0, 0).id(TAG_1, user | SECRET);
        let a = self.send(read.within(&session))?.ok()?;
        let mut secret = Zeroizing::new([0u8; 32]);
        let v = a.find(TAG_1)?;
        if v.len() != secret.len() {
            return Err(ChipError::Link);
        }
        secret.copy_from_slice(v);
        // The secret is here: a session that won't close costs only the link.
        let close = Cmd::applet(MANAGE, 0, P2_CLOSE_SESSION).within(&session);
        if !matches!(self.send(close), Ok(Answer { sw: 0x9000, .. })) {
            self.link = None;
        }
        Ok(secret)
    }

    fn erase(&mut self, gate: Gate) -> Result<(), ChipError> {
        self.delete_below(gate, NUMBERS + 1)
    }

    fn counter(&mut self) -> Result<u32, ChipError> {
        if self.exists(COUNTER)? {
            self.read_counter()
        } else {
            Ok(0)
        }
    }

    fn raise_counter(&mut self, to: u32) -> Result<(), ChipError> {
        if !self.exists(COUNTER)? {
            self.send(
                Cmd::applet(WRITE, P1_COUNTER, 0)
                    .policy(&[(NO_SESSION, MAY_READ | MAY_WRITE)])
                    .id(TAG_1, COUNTER)
                    .tlv(TAG_2, &[0, 4]),
            )?
            .ok()?;
        }
        let now = self.read_counter()?;
        if to <= now {
            return if to == now {
                Ok(())
            } else {
                Err(ChipError::Refused)
            };
        }
        self.send(
            Cmd::applet(WRITE, P1_COUNTER, 0)
                .id(TAG_1, COUNTER)
                .tlv(TAG_3, &to.to_be_bytes()),
        )?
        .ok()?;
        if self.read_counter()? == to {
            Ok(())
        } else {
            Err(ChipError::Link)
        }
    }

    fn state(&mut self) -> Result<State, ChipError> {
        self.newest_state()
    }
    fn commit_state(&mut self, next: &State) -> Result<(), ChipError> {
        self.make_newest(next)
    }
    fn forget_old_key(&mut self) -> Result<(), ChipError> {
        self.overwrite_old_key()
    }
    fn forget_store_keys(&mut self) -> Result<(), ChipError> {
        self.overwrite_all_keys()
    }
    fn check_version(&mut self, mine: u32) -> Result<(), ChipError> {
        self.witness_version(mine)
    }
}
