//! Making a key on the boxes against Rime's own library: each message equals the library's for the same random bytes, and
//! the shares that the boxes store sign.
mod common;
use common::{fixed, record_of};
use pico2hsm_threshold::params::SIGNATURE;
use pico2hsm_threshold::{CODE, Key, Share, Show, Status, message_code};
use rime::{KeyGen, Next, Signer};
use std::sync::{Arc, Mutex};
use threshold_host::local::{Local, Person};
use threshold_host::make::{Made, make};
use threshold_host::sign::session;
use threshold_host::talk::Talk;

#[derive(Clone, Default)]
struct Owner {
    i: usize,
    run: usize,
    drawn: usize,
    store: Arc<Mutex<Vec<Share>>>,
    codes: Arc<Mutex<Vec<[u8; CODE]>>>,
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
        if show.signers.is_some() {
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

type Tape = Arc<Mutex<Vec<(bool, Vec<u8>)>>>;
/// Writes down what goes to a box (true) and what comes back.
struct Taped(Local, Tape);
impl Talk for Taped {
    fn exchange(&mut self, piece: &[u8]) -> Result<(Status, Vec<u8>), String> {
        self.1.lock().unwrap().push((true, piece.to_vec()));
        let (status, out) = self.0.exchange(piece)?;
        self.1.lock().unwrap().push((false, out.clone()));
        Ok((status, out))
    }
}
/// The requests and the replies, each in one piece.
fn joined(tape: &Tape) -> Vec<(bool, Vec<u8>)> {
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
fn made(t: usize, n: usize) -> (Made, Vec<Owner>, Vec<Tape>) {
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

/// Compares each message of each box with what the library says to the same replies.
fn compare(t: usize, n: usize) {
    let (key, owners, tapes) = made(t, n);
    let g = key.group().unwrap();
    let codes: Vec<_> = owners.iter().map(|o| o.codes.lock().unwrap()[0]).collect();
    assert!(codes.iter().all(|c| *c == g.description_id()[..CODE]));
    let data = record_of(&key.confirmed);
    for (o, tape) in owners.iter().zip(&tapes) {
        let seed: Key = fixed::<64>("owner", o.i, 100 * o.run)[..32]
            .try_into()
            .unwrap();
        let fresh = fixed::<64>("owner", o.i, 100 * o.run + 1)[..32]
            .try_into()
            .unwrap();
        let ack = fixed::<64>("owner", o.i, 100 * o.run + 2)[..32]
            .try_into()
            .unwrap();
        let tape = joined(tape);
        let said: Vec<_> = tape.iter().filter(|(to, _)| !to).map(|(_, x)| x).collect();
        assert_eq!(*said[0], rime::identity_key(&seed).unwrap());
        let (mut run, message) = KeyGen::start(&seed, &key.description, &fresh).unwrap();
        assert!(*said[1] == message, "round 1 of box {}", o.i + 1);
        // The library's replies, from the messages of all boxes.
        let all: Vec<Vec<Vec<u8>>> = tapes
            .iter()
            .map(|t| {
                joined(t)
                    .into_iter()
                    .filter(|(to, _)| !to)
                    .map(|(_, x)| x)
                    .collect()
            })
            .collect();
        let mut relay = rime::Relay::new(&key.description).unwrap();
        for round in 1..5 {
            let messages: Vec<_> = all.iter().map(|m| m[round].clone()).collect();
            let replies = relay.round(&messages).unwrap();
            match run.reply(&replies[o.i]).unwrap() {
                Next::Round(next, m) => {
                    assert!(
                        *said[round + 1] == m,
                        "round {} of box {}",
                        round + 1,
                        o.i + 1
                    );
                    run = *next;
                }
                Next::Certified(m) => {
                    let (box_, name) = said[5].split_at(said[5].len() - SIGNATURE);
                    assert!(box_ == m, "the encrypted box of box {}", o.i + 1);
                    let signer = Signer::recover(&seed, &key.description, &data).unwrap();
                    assert!(name == signer.acknowledge(&ack).unwrap());
                    break;
                }
            }
        }
        // The stored share is the one that the library recovers.
        let store = o.store.lock().unwrap();
        let expected = common::share(t, n, o.i + 1, &seed, &key.description, &data);
        assert!(!store[0].confirmed && store[1].confirmed && store.len() == 2);
        assert!(
            store[1].encode()[..] == expected.encode()[..],
            "the share of box {}",
            o.i + 1
        );
    }
    // The first t boxes sign.
    let s = (1 << t) - 1;
    for try_ in 0..40 {
        let mut boxes: Vec<Box<dyn Talk + Send>> = Vec::new();
        for o in &owners[..t] {
            let share = o.store.lock().unwrap()[1].clone();
            boxes.push(Box::new(Local::sign(
                &share,
                Owner {
                    run: 50 + try_,
                    ..o.clone()
                },
            )));
        }
        let salts: Vec<_> = (0..t).map(|i| fixed("salt", i, try_)).collect();
        if session(&mut boxes, &g, &key.public(), s, &salts, b"", b"hello")
            .unwrap()
            .is_some()
        {
            return;
        }
    }
    panic!("no signature in 40 sessions");
}

#[test]
fn two_of_three_makes_the_key_of_the_library() {
    compare(2, 3);
}
#[test]
fn three_of_five_makes_the_key_of_the_library() {
    compare(3, 5);
}
#[test]
fn the_other_sizes_make_the_key_of_the_library() {
    std::thread::scope(|scope| {
        for (t, n) in [
            (2, 2),
            (3, 3),
            (2, 4),
            (3, 4),
            (4, 4),
            (2, 5),
            (4, 5),
            (5, 5),
        ] {
            scope.spawn(move || compare(t, n));
        }
    });
}

/// Writes the making of a key at one box, the first unless BOX says another, for `threshold/board`.
#[test]
#[ignore = "run.sh of threshold/board calls it"]
fn record() {
    let arg = |name: &str| std::env::var(name).unwrap();
    let (t, n) = (arg("T").parse().unwrap(), arg("N").parse().unwrap());
    let (_, owners, tapes) = made(t, n);
    let box_: usize = std::env::var("BOX").map_or(1, |b| b.parse().unwrap());
    let o = &owners[box_ - 1];
    let mut out = vec![0; pico2hsm_threshold::SHARE];
    (0..3).for_each(|m| out.extend(fixed::<64>("owner", o.i, 100 * o.run + m)));
    for (_, x) in joined(&tapes[box_ - 1]) {
        out.extend((x.len() as u32).to_le_bytes());
        out.extend(x);
    }
    // The last request has no reply.
    out.extend([0; 4]);
    std::fs::write(arg("OUT"), out).unwrap();
}
