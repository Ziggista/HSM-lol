//! Groups made by Rime's own library from fixed bytes, as the answers to compare with.
#![allow(dead_code)]
use pico2hsm_threshold::hash::hk;
use pico2hsm_threshold::params::{IDENTITY, IMAGE, KEM, Row, SIGNATURE};
use pico2hsm_threshold::{CODE, Job, Key, Parties, Share, Show, Status, message_code, sets};
use rime::{KeyGen, Next, Options, Relay, Signer, Suite};
use std::sync::{Arc, Mutex};
use threshold_host::local::{Local, Person};
use threshold_host::make::{Made, make};
use threshold_host::talk::Talk;

/// Fixed bytes for a named place. Test keys alone may come from it.
pub fn fixed<const N: usize>(name: &str, i: usize, n: usize) -> [u8; N] {
    hk(b"fixed")
        .part(name.as_bytes())
        .word(i as u16)
        .word(n as u16)
        .public()
}

pub struct Group {
    pub description: Vec<u8>,
    pub data: Vec<u8>,
    pub seeds: Vec<Key>,
    pub signers: Vec<Signer>,
    pub shares: Vec<Share>,
    pub g: rime::Group,
    /// The public key and t0.
    pub public: Vec<u8>,
}

pub fn description(t: usize, seeds: &[Key]) -> Vec<u8> {
    let keys: Vec<_> = seeds
        .iter()
        .map(|s| rime::identity_key(s).unwrap())
        .collect();
    let options = Options {
        bound: true,
        wanted: false,
        attempts: 0,
    };
    rime::describe_with(Suite::Masked87, options, t as u8, b"test", &keys)
}

/// Runs the library's key generation until the key check passes.
pub fn group(t: usize, n: usize) -> Group {
    let seeds: Vec<Key> = (0..n).map(|i| fixed("seed", i, 0)).collect();
    let d = description(t, &seeds);
    let data = (0..).find_map(|run| keygen(&seeds, &d, run)).unwrap();
    let signers = seeds
        .iter()
        .map(|s| Signer::recover(s, &d, &data).unwrap())
        .collect();
    let shares = (1..=n)
        .map(|i| share(t, n, i, &seeds[i - 1], &d, &data))
        .collect();
    let public = public(t, n, &d, &data);
    Group {
        g: rime::group(&d, &data).unwrap(),
        description: d,
        data,
        seeds,
        signers,
        shares,
        public,
    }
}
fn keygen(seeds: &[Key], d: &[u8], run: usize) -> Option<Vec<u8>> {
    let mut relay = Relay::new(d).unwrap();
    let (mut runs, mut messages): (Vec<_>, Vec<_>) = seeds
        .iter()
        .enumerate()
        .map(|(i, s)| KeyGen::start(s, d, &fixed("run", i, run)).unwrap())
        .unzip();
    for _ in 0..4 {
        let replies = relay.round(&messages).unwrap();
        messages.clear();
        for (run, reply) in std::mem::take(&mut runs).into_iter().zip(replies) {
            match run.reply(&reply) {
                Ok(Next::Round(run, m)) => {
                    runs.push(*run);
                    messages.push(m);
                }
                Ok(Next::Certified(m)) => messages.push(m),
                Err(rime::Abort::KeyCheck) => return None,
                Err(e) => panic!("{e:?}"),
            }
        }
    }
    Some(relay.finish(&messages).unwrap())
}

/// The places of the parts of the recovery data: the view, the public data, and the boxes.
fn parts(t: usize, n: usize, d: &[u8]) -> (usize, usize, usize) {
    let view = 4 + d.len();
    let ids = 64 * n * (n + 1) / 2;
    let images = IMAGE * sets::pieces(t as u16, n as u16).count();
    (view, view + 64, view + 64 + 96 + ids + images)
}
fn public(t: usize, n: usize, d: &[u8], data: &[u8]) -> Vec<u8> {
    let (_, at, end) = parts(t, n, d);
    let images = end - IMAGE * sets::pieces(t as u16, n as u16).count();
    threshold_host::public::key_and_t0(&data[at..at + 32], &data[images..end])
}
/// Opens a party's box of the library, and gives what it holds as a share.
pub fn share(t: usize, n: usize, i: usize, seed: &Key, d: &[u8], data: &[u8]) -> Share {
    let (view, at, boxes) = parts(t, n, d);
    let pid = *rime::group(d, data).unwrap().description_id();
    let hashed: [u8; 64] = hk(b"public").part(&data[at..boxes]).public();
    let gid = hk(b"group")
        .part(&pid)
        .part(&data[view..view + 64])
        .part(&hashed)
        .public();
    assert_eq!(&gid, rime::group(d, data).unwrap().gid());
    let held = sets::held(t as u16, n as u16, i as u16).count();
    let len = 32 * (n + held);
    let b = &data[boxes + (i - 1) * (len + 64 + SIGNATURE)..][..len + 64];
    let mut secret = vec![0; len];
    hk(b"box")
        .part(seed)
        .part(&b[len..])
        .stream()
        .squeeze(&mut secret);
    secret.iter_mut().zip(b).for_each(|(s, b)| *s ^= b);
    let key = |m: usize| <Key>::try_from(&secret[32 * m..32 * m + 32]).unwrap();
    let own: [u8; 64] = pico2hsm_threshold::hash::h(b"root/key")
        .part(&key(0))
        .public();
    let mut pairs = [[0; 32]; 5];
    (1..n).for_each(|a| pairs[if a < i { a } else { a + 1 } - 1] = key(a));
    let mut pieces = [[0; 32]; 6];
    (0..held).for_each(|m| pieces[m] = key(n + m));
    let public = public(t, n, d, data);
    Share {
        t: t as u16,
        n: n as u16,
        i: i as u16,
        confirmed: true,
        seed: *seed,
        gid,
        sid: data[at + 32..at + 96].try_into().unwrap(),
        rho: data[at..at + 32].try_into().unwrap(),
        tr: pico2hsm_threshold::shake256(&public[..IDENTITY]),
        public: pico2hsm_threshold::shake256(&public),
        own: own[..32].try_into().unwrap(),
        pairs,
        pieces,
    }
}

/// A person who approves one message, and a random source that gives fixed bytes.
pub struct Fixed {
    pub i: usize,
    pub drawn: usize,
    pub signers: Parties,
    pub message: Vec<u8>,
}
impl Person for Fixed {
    fn random(&mut self, out: &mut [u8]) {
        out.copy_from_slice(&fixed::<64>("random", self.i, self.drawn)[..out.len()]);
        self.drawn += 1;
    }
    fn approve(&mut self, show: Show) -> bool {
        show.job == Job::Sign(self.signers) && show.code == message_code(b"", &self.message)
    }
}
const _: usize = KEM;
pub fn row(t: usize, n: usize) -> &'static Row {
    Row::find(t as u16, n as u16).unwrap()
}
/// The recovery data inside confirmed data.
pub fn record_of(confirmed: &[u8]) -> Vec<u8> {
    let len = u32::from_le_bytes(confirmed[11..15].try_into().unwrap()) as usize;
    confirmed[15..15 + len].to_vec()
}

/// A box of a made key, with what it stored and showed.
#[derive(Clone, Default)]
pub struct Owner {
    pub i: usize,
    pub run: usize,
    pub drawn: usize,
    pub store: Arc<Mutex<Vec<Share>>>,
    pub codes: Arc<Mutex<Vec<[u8; CODE]>>>,
}
impl Person for Owner {
    fn random(&mut self, out: &mut [u8]) {
        out.copy_from_slice(
            &fixed::<64>("owner", self.i, 100 * self.run + self.drawn)[..out.len()],
        );
        self.drawn += 1;
    }
    fn approve(&mut self, show: Show) -> bool {
        assert_eq!(usize::from(show.party), self.i + 1);
        if show.job != Job::Make {
            return show.code == message_code(b"", b"hello");
        }
        self.codes.lock().unwrap().push(show.code);
        true
    }
    fn store(&mut self, share: Share) -> bool {
        self.store.lock().unwrap().push(share);
        true
    }
}

pub type Tape = Arc<Mutex<Vec<(bool, Vec<u8>)>>>;
/// Writes down what goes to a box (true) and what comes back.
pub struct Taped(pub Local, pub Tape);
impl Talk for Taped {
    fn exchange(&mut self, piece: &[u8]) -> Result<(Status, Vec<u8>), String> {
        self.1.lock().unwrap().push((true, piece.to_vec()));
        let (status, out) = self.0.exchange(piece)?;
        self.1.lock().unwrap().push((false, out.clone()));
        Ok((status, out))
    }
}
/// The requests and the replies, each in one piece.
pub fn joined(tape: &Tape) -> Vec<(bool, Vec<u8>)> {
    let mut out: Vec<(bool, Vec<u8>)> = vec![(true, vec![])];
    for (to, x) in tape.lock().unwrap().iter().filter(|(_, x)| !x.is_empty()) {
        match out.last_mut() {
            Some((last, all)) if last == to => all.extend(x),
            _ => out.push((*to, x.clone())),
        }
    }
    out
}

/// A key of these boxes, with their shares and tapes, from the first run that passes the key check.
pub fn made(t: usize, n: usize) -> (Made, Vec<Owner>, Vec<Tape>) {
    for run in 0..20 {
        let owners: Vec<_> = (0..n)
            .map(|i| Owner {
                i,
                run,
                ..Owner::default()
            })
            .collect();
        let tapes: Vec<Tape> = (0..n).map(|_| Tape::default()).collect();
        let mut boxes: Vec<Box<dyn Talk + Send>> = Vec::new();
        for (o, tape) in owners.iter().zip(&tapes) {
            boxes.push(Box::new(Taped(Local::keygen(o.clone()), tape.clone())));
        }
        match make(&mut boxes, t, b"lab", |_| {}) {
            Ok(key) => return (key, owners, tapes),
            Err(e) => assert!(e.contains("KeyCheck"), "{e}"),
        }
    }
    panic!("no key in 20 runs");
}
