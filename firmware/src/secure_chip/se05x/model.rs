//! A model of the SE052F, from the I2C wires up, for host tests: T=1,
//! SCP03, sessions, access rules and attempt counts, as far as the driver
//! uses them.
//!
//! Made from NXP's sources, not from a chip, so it shows that the driver
//! does what those say.  NXP's own nano package has run against it over a
//! pipe: see `serve`.

use super::scp03::{block, derive, Keys};
use super::*;
use aes::cipher::block_padding::Iso7816;
use aes::cipher::{BlockDecryptMut, BlockEncryptMut, KeyIvInit};
use aes::Aes128;
use cmac::{Cmac, Mac};
extern crate std;
use std::collections::{BTreeMap, VecDeque};
use std::vec::Vec;

enum Value {
    User { pin: Vec<u8>, max: u16, failed: u16 },
    File(Vec<u8>),
    Counter(u64, usize),
}

struct Object {
    value: Value,
    rules: Option<Vec<(u32, u32)>>,
}

struct Scp {
    enc: [u8; 16],
    mac: [u8; 16],
    rmac: [u8; 16],
    /// New keys come under the one the channel was opened with.
    dek: [u8; 16],
    chain: [u8; 16],
    counter: u32,
    challenges: [u8; 16],
    open: bool,
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub(crate) enum Fault {
    /// Damage the next frame out / in, or lose the next frame in.
    BadCrcOut,
    BadCrcIn,
    LostIn,
    /// Ask for more time before the next answer.
    Wait,
    /// Flip a bit inside the answer, with a good CRC.
    Tamper,
    /// Lose power before / after the command that is `n` commands away.
    CutBefore(u32),
    CutAfter(u32),
}

pub(crate) struct Model {
    pub keys: Keys,
    objects: BTreeMap<u32, Object>,
    /// Bytes left; what an object takes is a guess.
    pub free: u32,
    // From here on lost at reset.
    scp: Option<Scp>,
    in_key_domain: bool,
    sessions: Vec<([u8; 8], u32, bool)>,
    seq_in: u8,
    seq_out: u8,
    out: Vec<u8>,
    last: Vec<u8>,
    rest: VecDeque<u8>,
    waiting: Option<Vec<u8>>,
    pub fault: Option<Fault>,
    pub dead: bool,
    pub absent: bool,
    /// EXTERNAL AUTHENTICATEs that failed: 60 would lock a real chip.
    pub failed_auth: u32,
    pub commands: u32,
    random: u64,
}

fn crc(d: &[u8]) -> [u8; 2] {
    t1::crc(d)
}

fn cmac(key: &[u8; 16], parts: &[&[u8]]) -> [u8; 16] {
    let mut m = <Cmac<Aes128> as Mac>::new(key.into());
    parts.iter().for_each(|p| m.update(p));
    m.finalize().into_bytes().into()
}

fn tlv(tag: u8, v: &[u8]) -> Vec<u8> {
    let mut o = std::vec![tag];
    match v.len() {
        n @ 0..=127 => o.push(n as u8),
        n @ 128..=255 => o.extend([0x81, n as u8]),
        n => o.extend([0x82, (n >> 8) as u8, n as u8]),
    }
    o.extend(v);
    o
}

type Sw = u16;
const OBJECT: u32 = 60;
const NOT_MET: Sw = 0x6985;
const DENIED: Sw = 0x6986;

impl Model {
    pub fn new() -> Self {
        Model {
            keys: FACTORY_KEYS,
            objects: BTreeMap::new(),
            free: 100_000,
            scp: None,
            in_key_domain: false,
            sessions: Vec::new(),
            seq_in: 0,
            seq_out: 0,
            out: Vec::new(),
            last: Vec::new(),
            rest: VecDeque::new(),
            waiting: None,
            fault: None,
            dead: false,
            absent: false,
            failed_auth: 0,
            commands: 0,
            random: 1,
        }
    }

    pub fn power_cycle(&mut self) {
        self.scp = None;
        self.sessions.clear();
        self.seq_in = 0;
        self.seq_out = 0;
        self.out.clear();
        self.last.clear();
        self.rest.clear();
        self.waiting = None;
        self.dead = false;
    }

    pub fn ids(&self) -> Vec<u32> {
        self.objects.keys().copied().collect()
    }

    fn rand(&mut self, n: usize) -> Vec<u8> {
        (0..n)
            .map(|_| {
                self.random = self.random.wrapping_mul(0x5851_F42D_4C95_7F2D) + 1;
                (self.random >> 33) as u8
            })
            .collect()
    }

    fn frame(&mut self, pcb: u8, inf: &[u8]) {
        let mut f = std::vec![0xA5, pcb, inf.len() as u8];
        f.extend(inf);
        let c = crc(&f);
        f.extend(c);
        self.last = f.clone();
        if self.fault == Some(Fault::BadCrcOut) {
            self.fault = None;
            let n = f.len();
            f[n - 1] ^= 1;
        }
        self.rest = f.into();
    }

    /// The next piece of the answer.
    fn answer(&mut self) {
        let n = self.out.len().min(254);
        let part: Vec<u8> = self.out.drain(..n).collect();
        let more = if self.out.is_empty() { 0 } else { 0x20 };
        let pcb = self.seq_out << 6 | more;
        self.seq_out ^= 1;
        self.frame(pcb, &part);
    }

    pub fn write(&mut self, f: &[u8]) -> Result<(), NoAnswer> {
        if self.dead || self.absent {
            return Err(NoAnswer);
        }
        assert!(f.len() >= 5 && f[0] == 0x5A && f.len() == 5 + f[2] as usize);
        self.rest.clear();
        let n = f.len() - 2;
        assert_eq!(crc(&f[..n]), f[n..], "the host's CRC");
        let (pcb, inf) = (f[1], &f[3..n]);
        match self.fault {
            Some(Fault::LostIn) => {
                self.fault = None;
                return Ok(());
            }
            Some(Fault::BadCrcIn) => {
                self.fault = None;
                self.frame(0x80 | self.seq_in << 4 | 1, &[]);
                return Ok(());
            }
            _ => {}
        }
        match pcb {
            0xCF => {
                self.power_cycle();
                self.frame(0xEF, &[0; 20]);
            }
            0xE3 => {
                self.out = self.waiting.take().expect("asked for time");
                self.answer();
            }
            // Session end, chip reset, resync, ATR.
            0xC0 | 0xC5 | 0xC6 | 0xC7 => self.frame(pcb | 0x20, &[]),
            p if p & 0x80 == 0 => {
                assert_eq!(p & 0x20, 0, "commands come in one frame");
                if p >> 6 != self.seq_in {
                    // A repeat of what we have already.
                    self.rest = self.last.clone().into();
                    return Ok(());
                }
                self.seq_in ^= 1;
                self.commands += 1;
                if self.cut(Fault::CutBefore(0)) {
                    return Ok(());
                }
                let mut a = self.apdu(inf);
                if self.cut(Fault::CutAfter(0)) {
                    return Ok(());
                }
                if self.fault == Some(Fault::Tamper) && a.len() > 2 {
                    self.fault = None;
                    a[0] ^= 1;
                }
                if self.fault == Some(Fault::Wait) {
                    self.fault = None;
                    self.waiting = Some(a);
                    self.frame(0xC3, &[1]);
                } else {
                    self.out = a;
                    self.answer();
                }
            }
            // R: the number of the block it wants.
            p => {
                let n = p >> 4 & 1;
                if n == self.seq_out && !self.out.is_empty() {
                    self.answer();
                } else if n != self.seq_out && !self.last.is_empty() {
                    self.rest = self.last.clone().into();
                } else {
                    // We never got the command.
                    self.frame(0x80 | self.seq_in << 4 | 2, &[]);
                }
            }
        }
        Ok(())
    }

    fn cut(&mut self, which: Fault) -> bool {
        let n = match (which, &mut self.fault) {
            (Fault::CutBefore(_), Some(Fault::CutBefore(n))) => n,
            (Fault::CutAfter(_), Some(Fault::CutAfter(n))) => n,
            _ => return false,
        };
        if *n > 0 {
            *n -= 1;
            return false;
        }
        self.fault = None;
        self.power_cycle();
        self.dead = true;
        true
    }

    pub fn read(&mut self, d: &mut [u8]) -> Result<(), NoAnswer> {
        if self.dead || self.absent || self.rest.is_empty() {
            return Err(NoAnswer);
        }
        d.iter_mut()
            .for_each(|b| *b = self.rest.pop_front().unwrap_or(0xFF));
        Ok(())
    }

    /// One command as it comes over the link.
    fn apdu(&mut self, c: &[u8]) -> Vec<u8> {
        let sw = |s: Sw| s.to_be_bytes().to_vec();
        match c[..2] {
            [0x00, 0xA4] => {
                self.scp = None;
                self.sessions.clear();
                let aid = &c[5..5 + c[4] as usize];
                self.in_key_domain = aid == KEY_DOMAIN;
                if !self.in_key_domain && aid != APPLET {
                    return sw(0x6A82);
                }
                std::vec![7, 2, 22, 0x26, 0xF2, 1, 0, 0x90, 0]
            }
            [0x80, 0x50] => {
                assert_eq!(c[2..5], [0x0B, 0, 8]);
                let card = self.rand(8);
                let mut ch = [0u8; 16];
                ch[..8].copy_from_slice(&c[5..13]);
                ch[8..].copy_from_slice(&card);
                let s = Scp {
                    enc: derive(&self.keys.enc, 4, 128, &ch),
                    mac: derive(&self.keys.mac, 6, 128, &ch),
                    rmac: derive(&self.keys.mac, 7, 128, &ch),
                    dek: self.keys.dek,
                    chain: [0; 16],
                    counter: 1,
                    challenges: ch,
                    open: false,
                };
                let mut a = std::vec![0; 13];
                a.extend(&card);
                a.extend(&derive(&s.mac, 0, 64, &ch)[..8]);
                a.extend([0x90, 0]);
                self.scp = Some(s);
                a
            }
            [0x84, 0x82] => {
                let Some(s) = self.scp.as_mut() else {
                    return sw(NOT_MET);
                };
                s.chain = cmac(&s.mac, &[&[0; 16], &c[..13]]);
                let host = derive(&s.mac, 1, 64, &s.challenges);
                if c[2..5] != [0x33, 0, 16] || c[5..13] != host[..8] || c[13..] != s.chain[..8] {
                    self.failed_auth += 1;
                    self.scp = None;
                    return sw(0x6300);
                }
                s.open = true;
                sw(0x9000)
            }
            _ if self.scp.as_ref().is_some_and(|s| s.open) => self.protected(c),
            _ => sw(0x6982),
        }
    }

    fn protected(&mut self, c: &[u8]) -> Vec<u8> {
        let s = self.scp.as_mut().unwrap();
        // Short or extended length.
        let (head, end) = if c[4] == 0 && c.len() > 7 {
            (7, 7 + u16::from_be_bytes([c[5], c[6]]) as usize)
        } else {
            (5, 5 + c[4] as usize)
        };
        let body = end - 8;
        assert_eq!(c[0] & 4, 4);
        s.chain = cmac(&s.mac, &[&s.chain, &c[..body]]);
        assert_eq!(c[body..end], s.chain[..8], "the host's MAC");
        let mut iv = [0u8; 16];
        iv[12..].copy_from_slice(&s.counter.to_be_bytes());
        let mut data = c[head..body].to_vec();
        if !data.is_empty() {
            let n = cbc::Decryptor::<Aes128>::new(&s.enc.into(), &block(&s.enc, &iv).into())
                .decrypt_padded_mut::<Iso7816>(&mut data)
                .expect("the host's padding")
                .len();
            data.truncate(n);
        }
        iv[0] = 0x80;
        let (enc, rmac, chain) = (s.enc, s.rmac, s.chain);
        s.counter += 1;
        let r = if self.in_key_domain {
            self.put_key(&c[1..4], &data)
        } else {
            self.applet([c[1], c[2], c[3]], &data, None)
        };
        let clear = match r {
            Ok(v) => v,
            Err(sw) => return sw.to_be_bytes().to_vec(),
        };
        let mut a = Vec::new();
        if !clear.is_empty() {
            let n = clear.len();
            a = clear;
            a.resize((n / 16 + 1) * 16, 0);
            let len = a.len();
            cbc::Encryptor::<Aes128>::new(&enc.into(), &block(&enc, &iv).into())
                .encrypt_padded_mut::<Iso7816>(&mut a, n)
                .unwrap();
            assert_eq!(len, a.len());
        }
        let m = cmac(&rmac, &[&chain, &a, &[0x90, 0]]);
        a.extend(&m[..8]);
        a.extend([0x90, 0]);
        a
    }

    fn put_key(&mut self, head: &[u8], d: &[u8]) -> Result<Vec<u8>, Sw> {
        if head != [0xD8, 0x0B, 0x81] || d.len() != 70 || d[0] != 0x0B {
            return Err(0x6A80);
        }
        let dek = self.scp.as_ref().unwrap().dek;
        let mut new = [[0u8; 16]; 3];
        let mut a = std::vec![0x0B];
        for (k, p) in new.iter_mut().zip(d[1..].chunks(23)) {
            use aes::cipher::{BlockDecrypt, KeyInit};
            if p[..3] != [0x88, 17, 16] || p[19] != 3 {
                return Err(0x6A80);
            }
            let mut b = aes::Block::clone_from_slice(&p[3..19]);
            Aes128::new(&dek.into()).decrypt_block(&mut b);
            *k = b.into();
            if block(k, &[1; 16])[..3] != p[20..] {
                return Err(0x6A80);
            }
            a.extend(&p[20..]);
        }
        self.keys = Keys {
            enc: new[0],
            mac: new[1],
            dek: new[2],
        };
        Ok(a)
    }

    fn may(&self, id: u32, who: Option<u32>, what: u32) -> bool {
        let who = who.unwrap_or(0);
        self.objects[&id]
            .rules
            .as_ref()
            .is_none_or(|r| r.iter().any(|(w, h)| *w == who && h & what != 0))
    }

    fn applet(&mut self, head: [u8; 3], d: &[u8], who: Option<u32>) -> Result<Vec<u8>, Sw> {
        let get = |t| find(d, t);
        let num = |t| get(t).map(|v| v.iter().fold(0u64, |n, b| n << 8 | u64::from(*b)));
        let id = num(TAG_1).unwrap_or(0) as u32;
        let found = |m: &Self, what| match m.objects.contains_key(&id) {
            false => Err(NOT_MET),
            true if !m.may(id, who, what) => Err(DENIED),
            true => Ok(()),
        };
        match head {
            [0x04, 0, 0x49] => {
                let r = self.rand(id as usize);
                Ok(tlv(TAG_1, &r))
            }
            [0x04, 0, 0x22] if id == 1 => Ok(tlv(TAG_1, &self.free.to_be_bytes())),
            [0x04, 0, 0x20] => Ok(tlv(TAG_1, &[7, 2, 22, 0x26, 0xF2, 1, 0])),
            [0x04, 0, 0x27] => Ok(tlv(TAG_1, &[2 - u8::from(self.objects.contains_key(&id))])),
            [0x02, 0, 0x25] => {
                assert_eq!(get(TAG_1).unwrap().len(), 2);
                let rest: Vec<u32> = self.ids().split_off(id as usize);
                // Few at a time, so that the paging is used.
                let n = rest.len().min(100);
                let ids: Vec<u8> = rest[..n].iter().flat_map(|i| i.to_be_bytes()).collect();
                let mut a = tlv(TAG_1, &[1 + u8::from(rest.len() > n)]);
                a.extend(tlv(TAG_2, &ids));
                Ok(a)
            }
            [0x02, 0, 0x3B] => {
                found(self, MAY_READ)?;
                let Value::User { max, failed, .. } = &self.objects[&id].value else {
                    return Err(NOT_MET);
                };
                let mut v = id.to_be_bytes().to_vec();
                v.extend([0x0C, 1]);
                v.extend(failed.to_be_bytes());
                v.extend([0; 4]);
                v.extend(max.to_be_bytes());
                v.extend([0; 11]);
                Ok(tlv(TAG_2, &v))
            }
            [0x02, 0, 0] => {
                found(self, MAY_READ)?;
                Ok(tlv(
                    TAG_1,
                    &match &self.objects[&id].value {
                        Value::File(v) => {
                            let at = num(TAG_2).unwrap_or(0) as usize;
                            let n = num(TAG_3).map_or(v.len() - at, |n| n as usize);
                            v[at..at + n].to_vec()
                        }
                        Value::Counter(n, len) => n.to_be_bytes()[8 - len..].to_vec(),
                        Value::User { .. } => return Err(NOT_MET),
                    },
                ))
            }
            [0x04, 0, 0x28] => {
                found(self, MAY_DELETE)?;
                self.objects.remove(&id);
                self.free += OBJECT;
                Ok(Vec::new())
            }
            [0x01 | 0x41, kind, 0] => self.create(head[0], kind, id, d, who),
            [0x04, 0, 0x1B] => {
                let Some(Object {
                    value: Value::User { max, failed, .. },
                    ..
                }) = self.objects.get(&id)
                else {
                    return Err(NOT_MET);
                };
                if self.sessions.len() == 2 || (*max > 0 && failed >= max) {
                    return Err(NOT_MET);
                }
                let s: [u8; 8] = self.rand(8).try_into().unwrap();
                self.sessions.push((s, id, false));
                Ok(tlv(TAG_1, &s))
            }
            [0x05, 0, 0] => {
                let s = get(TAG_SESSION).unwrap();
                let i = self
                    .sessions
                    .iter()
                    .position(|x| x.0 == *s)
                    .ok_or(NOT_MET)?;
                let c = get(TAG_1).unwrap().to_vec();
                assert!(c.len() == 4 || c.len() == 5 + c[4] as usize);
                self.in_session(i, [c[1], c[2], c[3]], c.get(5..).unwrap_or(&[]))
            }
            _ => Err(0x6D00),
        }
    }

    fn in_session(&mut self, i: usize, head: [u8; 3], d: &[u8]) -> Result<Vec<u8>, Sw> {
        let (_, user, open) = self.sessions[i];
        match (head, open) {
            ([0x04, 0, 0x2C], false) => {
                let Some(Object {
                    value: Value::User { pin, max, failed },
                    ..
                }) = self.objects.get_mut(&user)
                else {
                    return Err(NOT_MET);
                };
                if *max > 0 && *failed >= *max {
                    return Err(NOT_MET);
                }
                *failed += 1;
                if find(d, TAG_1) != Some(&pin[..]) {
                    return Err(NOT_MET);
                }
                *failed = 0;
                self.sessions[i].2 = true;
                Ok(Vec::new())
            }
            (_, false) => Err(NOT_MET),
            ([0x04, 0, 0x1C], true) => {
                self.sessions.remove(i);
                Ok(Vec::new())
            }
            // SetPlatformSCPRequest, for NXP's example.
            ([0x04, 0, 0x52], true) if user == 0x7FFF_0207 => Ok(Vec::new()),
            (h, true) => self.applet(h, d, Some(user)),
        }
    }

    fn create(
        &mut self,
        ins: u8,
        kind: u8,
        id: u32,
        d: &[u8],
        who: Option<u32>,
    ) -> Result<Vec<u8>, Sw> {
        let num = |t| find(d, t).map(|v| v.iter().fold(0u64, |n, b| n << 8 | u64::from(*b)));
        let rules = find(d, TAG_POLICY).map(|p| {
            p.chunks(9)
                .map(|r| {
                    assert_eq!(r[0], 8);
                    let w = |i: usize| u32::from_be_bytes(r[i..i + 4].try_into().unwrap());
                    (w(1), w(5))
                })
                .collect::<Vec<_>>()
        });
        assert!(ins == 0x01 || kind == P1_USER_ID);
        if self.objects.contains_key(&id) {
            if !self.may(id, who, MAY_WRITE) || rules.is_some() {
                return Err(DENIED);
            }
            match &mut self.objects.get_mut(&id).unwrap().value {
                Value::Counter(n, _) if kind == P1_COUNTER => {
                    let to = num(TAG_3).unwrap_or(*n + 1);
                    if to < *n {
                        return Err(NOT_MET);
                    }
                    *n = to;
                }
                Value::File(v) if kind == P1_BINARY => {
                    let at = num(TAG_2).unwrap_or(0) as usize;
                    let data = find(d, TAG_4).unwrap();
                    v[at..at + data.len()].copy_from_slice(data);
                }
                _ => return Err(NOT_MET),
            }
            return Ok(Vec::new());
        }
        let value = match kind {
            P1_USER_ID if ins == 0x41 => {
                let pin = find(d, TAG_2).unwrap().to_vec();
                if !(4..=16).contains(&pin.len()) {
                    return Err(0x6A80);
                }
                Value::User {
                    pin,
                    max: num(TAG_ATTEMPTS).unwrap_or(0) as u16,
                    failed: 0,
                }
            }
            P1_BINARY => {
                let mut v = std::vec![0; num(TAG_3).unwrap() as usize];
                if let Some(data) = find(d, TAG_4) {
                    v[..data.len()].copy_from_slice(data);
                }
                Value::File(v)
            }
            P1_COUNTER => Value::Counter(0, num(TAG_2).unwrap() as usize),
            _ => return Err(0x6A80),
        };
        self.free = self.free.checked_sub(OBJECT).ok_or(0x6A84u16)?;
        self.objects.insert(id, Object { value, rules });
        Ok(Vec::new())
    }
}

impl Bus for Model {
    fn write(&mut self, data: &[u8]) -> Result<(), NoAnswer> {
        Model::write(self, data)
    }
    fn read(&mut self, data: &mut [u8]) -> Result<(), NoAnswer> {
        Model::read(self, data)
    }
    fn sleep_ms(&mut self, _: u32) {}
    fn reset(&mut self) {
        self.power_cycle();
    }
}

const OWN: Keys = Keys {
    enc: [1; 16],
    mac: [2; 16],
    dek: [3; 16],
};
const P: [u8; 16] = [1; 16];
const Q: [u8; 16] = [2; 16];
const USER: Gate = Gate::User;

fn chip() -> Se05x<Model> {
    Se05x::new(Model::new(), OWN, true)
}

/// The power of the whole board goes.
fn restart(c: &mut Se05x<Model>) {
    c.bus.power_cycle();
    c.link = None;
}

#[test]
fn a_chip_that_restarts_by_itself_costs_one_call() {
    let mut c = chip();
    c.seal(USER, &P, 3, &[7; 32]).unwrap();
    c.bus.power_cycle();
    assert_eq!(c.open(USER, &P).unwrap_err(), ChipError::Link);
    assert_eq!(*c.open(USER, &P).unwrap(), [7; 32]);
}

#[test]
fn keeps_the_contract() {
    let mut c = chip();
    contract::check(&mut c, restart);
    c.take_over().unwrap();
    assert_eq!(c.bus.failed_auth, 0);
    // The same from the board's own keys, on objects left from before.
    c.erase(Gate::SecurityOfficer).unwrap();
    contract::check(&mut c, restart);
}

#[test]
fn takes_a_new_chip_over_and_leaves_a_foreign_one_alone() {
    let mut c = chip();
    assert_eq!(c.probe(), Ok(KeySet::Factory));
    c.take_over().unwrap();
    assert!(c.bus.keys == OWN);
    assert_eq!(c.probe(), Ok(KeySet::Board));
    c.take_over().unwrap();
    // The power goes just before or after the change.
    for (fault, set) in [
        (Fault::CutBefore(6), KeySet::Factory),
        (Fault::CutAfter(6), KeySet::Board),
    ] {
        let mut c = chip();
        c.bus.fault = Some(fault);
        assert_eq!(c.take_over(), Err(ChipError::Link));
        assert_eq!(c.bus.fault, None);
        assert_eq!(c.probe(), Ok(set));
        c.take_over().unwrap();
        assert_eq!(c.probe(), Ok(KeySet::Board));
    }

    let mut other = Se05x::new(
        c.bus,
        Keys {
            mac: [9; 16],
            ..OWN
        },
        true,
    );
    for _ in 0..3 {
        assert_eq!(other.probe(), Err(ChipError::Link));
    }
    // It was asked once, and never sent a wrong cryptogram.
    assert_eq!(other.bus.failed_auth, 0);
    let n = other.bus.commands;
    assert_eq!(other.probe(), Err(ChipError::Link));
    assert_eq!(other.bus.commands, n);
}

#[test]
fn no_chip_is_no_chip() {
    let mut c = chip();
    c.bus.absent = true;
    assert_eq!(c.probe(), Err(ChipError::Link));
}

/// With the link keys but not the PIN: the attempt limit still holds.
#[test]
fn the_link_keys_do_not_open_a_seal() {
    let mut c = chip();
    c.seal(USER, &P, 3, &[7; 32]).unwrap();
    let user = pair(USER, 0);
    let secret = user | SECRET;
    let mut sw = |cmd| c.send(cmd).unwrap().sw;
    assert_eq!(sw(Cmd::applet(READ, 0, 0).id(TAG_1, secret)), DENIED);
    // The UserID can't be deleted, nor made again, nor overwritten.
    assert_eq!(
        sw(Cmd::applet(MANAGE, 0, P2_DELETE).id(TAG_1, user)),
        DENIED
    );
    for policy in [false, true] {
        let mut cmd = Cmd::applet(WRITE | AUTH_OBJECT, P1_USER_ID, 0);
        if policy {
            cmd = cmd.policy(&[(0, MAY_READ)]);
        }
        assert_eq!(sw(cmd.id(TAG_1, user).tlv(TAG_2, &Q)), DENIED);
    }
    assert_eq!(*c.open(USER, &P).unwrap(), [7; 32]);
}

#[test]
fn a_new_seal_leaves_one_secret_and_a_power_cut_leaves_one_that_opens() {
    let mut c = chip();
    for i in 0..5 {
        c.seal(USER, &[i; 16], 3, &[i; 32]).unwrap();
        let secrets = c.bus.ids().iter().filter(|i| *i & SECRET != 0).count();
        assert_eq!(secrets, 1);
    }
    for cut in 0..14 {
        for fault in [Fault::CutBefore(cut), Fault::CutAfter(cut)] {
            let mut c = chip();
            c.seal(USER, &P, 3, &[7; 32]).unwrap();
            c.bus.fault = Some(fault);
            let done = c.seal(USER, &Q, 3, &[8; 32]);
            if c.bus.fault.is_none() {
                assert_eq!(done, Err(ChipError::Link));
            } else {
                done.unwrap();
                c.bus.fault = None;
            }
            restart(&mut c);
            let new = c.open(USER, &Q);
            if done.is_ok() {
                assert_eq!(*new.unwrap(), [8; 32]);
                continue;
            }
            match new {
                Ok(s) => assert_eq!(*s, [8; 32]),
                Err(ChipError::Wrong(2)) => assert_eq!(*c.open(USER, &P).unwrap(), [7; 32]),
                Err(e) => panic!("{fault:?}: {e:?}"),
            }
            // And it can be sealed again.
            c.seal(USER, &Q, 3, &[9; 32]).unwrap();
            assert_eq!(*c.open(USER, &Q).unwrap(), [9; 32]);
        }
    }
}

/// A chip with no room left keeps what it has.
#[test]
fn a_full_chip_refuses_a_new_pin_and_keeps_the_old_one() {
    let mut c = chip();
    c.seal(USER, &P, 3, &[7; 32]).unwrap();
    assert_eq!(c.room().unwrap().unwrap().used, 1);
    for free in [0, OBJECT] {
        c.bus.free = free;
        assert_eq!(c.seal(USER, &Q, 3, &[8; 32]), Err(ChipError::Refused));
        restart(&mut c);
        assert_eq!(*c.open(USER, &P).unwrap(), [7; 32]);
    }
}

/// A power cut never gives a free attempt, and never looks like a wrong PIN.
#[test]
fn a_cut_during_open_costs_at_most_an_attempt() {
    for cut in 0..8 {
        let mut c = chip();
        c.seal(USER, &P, 3, &[7; 32]).unwrap();
        c.bus.fault = Some(Fault::CutAfter(cut));
        match c.open(USER, &Q) {
            Err(ChipError::Link) => assert!(c.bus.fault.is_none()),
            Err(ChipError::Wrong(2)) => {}
            r => panic!("{cut}: {r:?}"),
        }
        c.bus.fault = None;
        assert_eq!(*c.open(USER, &P).unwrap(), [7; 32]);
    }
}

#[test]
fn a_noisy_line_changes_nothing_and_a_forged_answer_is_refused() {
    let mut c = chip();
    c.seal(USER, &P, 3, &[7; 32]).unwrap();
    for f in [
        Fault::BadCrcOut,
        Fault::BadCrcIn,
        Fault::LostIn,
        Fault::Wait,
    ] {
        let n = c.bus.commands;
        c.bus.fault = Some(f);
        let mut out = [0u8; 200];
        c.random(&mut out).unwrap();
        assert_eq!(c.bus.fault, None);
        assert_eq!(c.bus.commands, n + 2, "{f:?}: no command ran twice");
        assert_ne!(out[150..], [0; 50]);
    }
    c.bus.fault = Some(Fault::Tamper);
    assert_eq!(c.random(&mut [0; 8]), Err(ChipError::Link));
    // The next call opens a new link.
    c.random(&mut [0; 8]).unwrap();
}

#[test]
fn a_long_list_comes_in_pages_and_many_frames() {
    let mut c = chip();
    for i in 0..230 {
        c.bus.objects.insert(
            i,
            Object {
                value: Value::File(Vec::new()),
                rules: None,
            },
        );
    }
    c.seal(USER, &P, 3, &[7; 32]).unwrap();
    c.seal(Gate::SecurityOfficer, &P, 3, &[6; 32]).unwrap();
    assert_eq!(*c.open(USER, &P).unwrap(), [7; 32]);
}

/// Serve the model to another program over stdin and stdout, for NXP's own
/// host code (`tools/se05x-check`):  `W len bytes` and `R len`, answered by
/// one byte (0: acknowledged) and, for a read, the data.
#[test]
#[ignore = "waits for another program"]
fn serve() {
    use std::io::{Read, Write};
    let path = std::env::var("SE05X_SOCKET").unwrap();
    let _ = std::fs::remove_file(&path);
    let l = std::os::unix::net::UnixListener::bind(&path).unwrap();
    let mut m = Model::new();
    // One connection for each run; the objects stay.  For ever, unless told.
    let runs = std::env::var("SE05X_RUNS").map_or(u32::MAX, |n| n.parse().unwrap());
    for _ in 0..runs {
        let (mut s, _) = l.accept().unwrap();
        m.power_cycle();
        let mut h = [0u8; 3];
        while s.read_exact(&mut h).is_ok() {
            let mut b = std::vec![0u8; u16::from_be_bytes([h[1], h[2]]) as usize];
            let mut a = Vec::new();
            if h[0] == b'Z' {
                // The reset pin.
                m.power_cycle();
                a.push(0);
            } else if h[0] == b'W' {
                s.read_exact(&mut b).unwrap();
                a.push(u8::from(m.write(&b).is_err()));
            } else {
                a.push(u8::from(m.read(&mut b).is_err()));
                a.extend(b);
            }
            s.write_all(&a).unwrap();
        }
        assert_eq!(m.failed_auth, 0);
    }
}

/// The firmware's commands, down to the frames on the bus.
#[cfg(all(feature = "secure-chip", feature = "mldsa"))]
#[test]
fn a_device_lives_with_it() {
    use std::boxed::Box;
    vault::install(Box::leak(Box::new(chip())), Zeroizing::new([3; 32]));
    vault_tests::life();
    // INITIALIZE gave the chip the board's own keys.
    let s = vault::status(true);
    assert_eq!(s[..3], [Mode::Protected as u8, 1, 1]);
    // The PINs that `life` has set: 4 of the user's, 3 of the officer's.
    assert_eq!(s[3..5], [0, 7]);
    // The current two secrets are there as well.
    assert_eq!(s[5..], (100_000 - 9 * OBJECT).to_be_bytes());
}

/// Zeroise, down to the frames on the bus.
#[cfg(all(feature = "secure-chip", feature = "mldsa"))]
#[test]
fn a_wipe_deletes_the_sealed_secrets() {
    use std::boxed::Box;
    vault::install(Box::leak(Box::new(chip())), Zeroizing::new([3; 32]));
    let free = || vault::status(true)[5..].to_vec();
    let empty = free();
    for gate in [Gate::User, Gate::SecurityOfficer] {
        assert!(vault::seal(gate, b"648219", 3, &Secret::new([5; 32])).is_ok());
    }
    assert_ne!(free(), empty);
    assert_eq!(vault::wipe(), Ok(()));
    let r = vault::check_pin(Gate::User, b"648219", &vault::new_salt(true), &[0; 32]);
    assert!(matches!(r, vault::Check::NoAnswer), "nothing to open");
}
