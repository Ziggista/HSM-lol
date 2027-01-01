//! What a box does with a PC that changes, drops or repeats something, and with a person who says no. Each test plays a
//! good session to one box again with one change. The box draws the same random bytes, so nothing else differs.
mod common;
use common::{Fixed, Group, fixed, group};
use pico2hsm_threshold::params::{PART, SIGNATURE};
use pico2hsm_threshold::{CHUNK, Parties, Share, Show, Status};
use rime::Session;
use std::sync::{Arc, Mutex};
use threshold_host::local::{Local, Person};
use threshold_host::make::make;
use threshold_host::talk::Talk;

/// Plays the requests to a box. It gives the replies so far, and why the box ended the session, if it did.
fn play(mut b: Local, requests: &[Vec<u8>]) -> (Vec<Vec<u8>>, Option<String>) {
    let mut replies = Vec::new();
    for request in requests {
        let (mut reply, mut pieces) = (Vec::new(), request.chunks(CHUNK));
        let mut piece = pieces.next().unwrap_or(&[]);
        loop {
            match b.exchange(piece) {
                Ok((Status::More, out)) => {
                    reply.extend(out);
                    piece = &[];
                    continue;
                }
                Ok((_, out)) => reply.extend(out),
                Err(e) => {
                    replies.push(reply);
                    return (replies, Some(e));
                }
            }
            match pieces.next() {
                Some(next) => piece = next,
                None => break,
            }
        }
        replies.push(reply);
    }
    (replies, None)
}
/// The requests with one bit changed at a place of step m.
fn flipped(requests: &[Vec<u8>], m: usize, at: usize) -> Vec<Vec<u8>> {
    let mut x = requests.to_vec();
    x[m][at] ^= 1 << (at % 8);
    x
}
/// Places in a request: the first bytes, the last, and some between.
fn places(len: usize, count: usize) -> impl Iterator<Item = usize> {
    (0..count)
        .map(move |m| m * (len - 1) / (count - 1))
        .chain([1, 2, 3, 4, 32, 64, 65, 66, 96, 97, 130])
        .filter(move |&a| a < len)
}
/// Runs f on each item, on the cores of this machine.
fn all<T: Send + Sync>(items: &[T], f: impl Fn(&T) + Sync) {
    let next = std::sync::atomic::AtomicUsize::new(0);
    std::thread::scope(|scope| {
        for _ in 0..std::thread::available_parallelism().map_or(4, usize::from) {
            scope.spawn(|| {
                while let Some(x) =
                    items.get(next.fetch_add(1, std::sync::atomic::Ordering::Relaxed))
                {
                    f(x);
                }
            });
        }
    });
}

const MESSAGE: &[u8] = b"a certificate to sign";
/// The requests to the first box in a session of the first boxes whose signature comes out, and which session it was.
fn session(x: &Group) -> (Vec<Vec<u8>>, usize) {
    let t = usize::from(x.g.row().threshold());
    let s: Parties = (1 << t) - 1;
    for session in 0..40 {
        let drawn = 3 * session;
        let person = |i| Fixed {
            i,
            drawn,
            signers: s,
            message: MESSAGE.to_vec(),
        };
        let mut boxes: Vec<_> = (0..t)
            .map(|i| Local::sign(&x.shares[i], person(i)))
            .collect();
        let mut ask = |r: &[Vec<u8>]| -> Vec<Vec<u8>> {
            boxes
                .iter_mut()
                .zip(r)
                .map(|(b, r)| b.ask(r).unwrap())
                .collect()
        };
        let handles = ask(&vec![vec![]; t]);
        let salts: Vec<_> = (0..t).map(|i| fixed("salt", i, session)).collect();
        let (mut c, second) = Session::begin(&x.g, s, &handles, &salts).unwrap();
        c.committed(&x.g, &ask(&second)).unwrap();
        let (head, sums) = (66 + 64 * t, PART * x.g.row().attempts());
        let reveal = c.reveal(b"", MESSAGE).unwrap();
        let sum = reveal[0][head..head + sums].to_vec();
        let len = (MESSAGE.len() as u32).to_le_bytes();
        let third: Vec<_> = reveal
            .iter()
            .map(|r| [&r[..head], &[0], &len, MESSAGE, &sum].concat())
            .collect();
        let Ok(last) = c.revealed(&x.g, &ask(&third)) else {
            continue;
        };
        let fourth = [&last[0][..], &x.public, &sum].concat();
        return (
            vec![vec![], second[0].clone(), third[0].clone(), fourth],
            session,
        );
    }
    panic!("no session");
}

#[test]
fn a_changed_bit_in_signing_gets_no_response() {
    let x = group(2, 3);
    let (requests, session) = session(&x);
    let person = |i| Fixed {
        i,
        drawn: 3 * session,
        signers: 0b11,
        message: MESSAGE.to_vec(),
    };
    let (good, end) = play(Local::sign(&x.shares[0], person(0)), &requests);
    assert!(end.is_none() && good[3].len() > 5000);

    let mut changes: Vec<(usize, usize)> = Vec::new();
    for (m, count) in [(1, 20), (2, 60), (3, 60)] {
        changes.extend(places(requests[m].len(), count).map(|at| (m, at)));
    }
    all(&changes, |&(m, at)| {
        let (replies, end) = play(
            Local::sign(&x.shares[0], person(0)),
            &flipped(&requests, m, at),
        );
        assert!(end.is_some(), "step {} took a change at {at}", m + 1);
        assert!(
            replies.get(3).is_none_or(Vec::is_empty),
            "step {} gave a response after a change at {at}",
            m + 1
        );
    });

    // A sum with the same change in both steps. The box can't see it, but the other box's tag shows it.
    let (head, tail) = (requests[2].len() - 5000, requests[3].len() - 5000);
    let mut both = flipped(&requests, 2, head);
    both[3][tail] ^= 1 << (head % 8);
    let (replies, end) = play(Local::sign(&x.shares[0], person(0)), &both);
    assert!(end.is_some() && replies[3].is_empty());
}

#[test]
fn signing_refuses_a_no_another_box_and_another_order() {
    let x = group(2, 3);
    let (requests, session) = session(&x);
    let person = |i, message: &[u8]| Fixed {
        i,
        drawn: 3 * session,
        signers: 0b11,
        message: message.to_vec(),
    };
    // The person refuses: the seed of step 3 stays in the box.
    let (replies, end) = play(
        Local::sign(&x.shares[0], person(0, b"another message")),
        &requests,
    );
    assert!(end.unwrap().contains("Refused") && replies.len() == 3 && replies[2].is_empty());
    // A box that is no signer, and a signer that gets the other's requests.
    for i in [1, 2] {
        let (replies, end) = play(Local::sign(&x.shares[i], person(i, MESSAGE)), &requests);
        assert!(
            end.is_some() && replies.len() == 2 && replies[1].is_empty(),
            "box {}",
            i + 1
        );
    }
    // A step left out, and one that comes twice.
    for order in [
        &[0, 2, 3][..],
        &[0, 1, 3],
        &[0, 1, 1, 2, 3],
        &[0, 1, 2, 2, 3],
    ] {
        let changed: Vec<_> = order.iter().map(|&m| requests[m].clone()).collect();
        let (replies, end) = play(Local::sign(&x.shares[0], person(0, MESSAGE)), &changed);
        assert!(end.is_some(), "{order:?}");
        // No reply but that of step 2 is as long as one response.
        assert!(replies.iter().filter(|r| r.len() >= 5152).count() <= 1);
    }
    // A share whose key was never finished.
    let mut share = x.shares[0].clone();
    share.confirmed = false;
    let (_, end) = play(Local::sign(&share, person(0, MESSAGE)), &requests);
    assert!(end.unwrap().contains("Refused"));
}

/// An owner who may refuse, with the shares that the box stored.
#[derive(Clone)]
struct Owner {
    i: usize,
    run: usize,
    drawn: usize,
    agrees: bool,
    full: bool,
    stored: Arc<Mutex<Vec<Share>>>,
}
impl Owner {
    fn new(i: usize, run: usize) -> Self {
        Self {
            i,
            run,
            drawn: 0,
            agrees: true,
            full: false,
            stored: Arc::default(),
        }
    }
}
impl Person for Owner {
    fn random(&mut self, out: &mut [u8]) {
        out.copy_from_slice(
            &fixed::<64>("owner", self.i, 100 * self.run + self.drawn)[..out.len()],
        );
        self.drawn += 1;
    }
    fn approve(&mut self, _: Show) -> bool {
        self.agrees
    }
    fn store(&mut self, share: Share) -> bool {
        self.stored.lock().unwrap().push(share);
        !self.full
    }
}
/// Keeps the requests to a box. A request ends where the box has replied.
struct Kept(Local, Arc<Mutex<Vec<Vec<u8>>>>);
impl Talk for Kept {
    fn exchange(&mut self, piece: &[u8]) -> Result<(Status, Vec<u8>), String> {
        self.0.exchange(piece)
    }
    fn ask(&mut self, request: &[u8]) -> Result<Vec<u8>, String> {
        self.1.lock().unwrap().push(request.to_vec());
        self.0.ask(request)
    }
}
/// The requests of a good run to box i of 2 of 3, and its number.
fn keygen(i: usize) -> (Vec<Vec<u8>>, usize) {
    for run in 0..20 {
        let kept: Vec<Arc<Mutex<Vec<Vec<u8>>>>> = (0..3).map(|_| Arc::default()).collect();
        let mut boxes: Vec<Box<dyn Talk + Send>> = Vec::new();
        for (i, kept) in kept.iter().enumerate() {
            boxes.push(Box::new(Kept(
                Local::keygen(Owner::new(i, run)),
                kept.clone(),
            )));
        }
        if make(&mut boxes, 2, b"test", |_| {}).is_ok() {
            return (kept[i].lock().unwrap().clone(), run);
        }
    }
    panic!("no key in 20 runs");
}

#[test]
fn a_changed_bit_in_key_making_gives_no_usable_key() {
    for i in [0, 2] {
        let (requests, run) = keygen(i);
        let owner = Owner::new(i, run);
        let (_, end) = play(Local::keygen(owner.clone()), &requests);
        assert!(end.is_none());
        let stored = owner.stored.lock().unwrap();
        assert!(!stored[0].confirmed && stored[1].confirmed);

        let mut changes: Vec<(usize, usize)> = Vec::new();
        for (m, r) in requests.iter().enumerate().skip(1) {
            changes.extend(places(r.len(), 25).map(|at| (m, at)));
        }
        all(&changes, |&(m, at)| {
            let owner = Owner::new(i, run);
            let (_, end) = play(Local::keygen(owner.clone()), &flipped(&requests, m, at));
            assert!(end.is_some(), "step {} took a change at {at}", m + 1);
            let stored = owner.stored.lock().unwrap();
            assert!(
                stored.iter().all(|s| !s.confirmed),
                "step {} at {at}",
                m + 1
            );
            assert!(
                m == 6 || stored.is_empty(),
                "step {} stored a share after a change at {at}",
                m + 1
            );
        });
    }
}

#[test]
fn key_making_refuses_a_no_and_another_box() {
    let (requests, run) = keygen(0);
    let mut owner = Owner::new(0, run);
    owner.agrees = false;
    let (replies, end) = play(Local::keygen(owner.clone()), &requests);
    assert!(end.unwrap().contains("Refused") && replies.len() == 2 && replies[1].is_empty());
    // A box that the group does not name.
    let (replies, end) = play(Local::keygen(Owner::new(7, run)), &requests);
    assert!(end.unwrap().contains("Refused") && replies[1].is_empty());
    assert!(owner.stored.lock().unwrap().is_empty());
    // A box that can't store its share doesn't sign the name of the key.
    let mut owner = Owner::new(0, run);
    owner.full = true;
    let (replies, end) = play(Local::keygen(owner), &requests);
    assert!(end.is_some() && replies.len() == 6 && replies[5].len() < 2 * SIGNATURE);
}
