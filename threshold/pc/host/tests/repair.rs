//! A new box in the place of a lost one: against Rime's own library, in signatures, and with a PC or a box that cheats.
mod common;
use common::{Owner, fixed, made};
use pico2hsm_threshold::hash::hk;
use pico2hsm_threshold::params::{KEM, SIGNATURE};
use pico2hsm_threshold::{Job, Key, Parties, Party, Share, Show, sets};
use rime::{KeyGen, Next, Options, Relay, Signer, Suite};
use std::sync::{Arc, Mutex};
use threshold_host::local::{Local, Person};
use threshold_host::make::Made;
use threshold_host::repair::repair;
use threshold_host::sign::session;
use threshold_host::talk::Talk;

/// A person who writes down what the screen shows, and approves or not.
#[derive(Clone, Default)]
struct Watcher {
    drawn: usize,
    refuses: bool,
    shown: Arc<Mutex<Vec<Show>>>,
    store: Arc<Mutex<Vec<Share>>>,
}
impl Person for Watcher {
    fn random(&mut self, out: &mut [u8]) {
        out.copy_from_slice(&fixed::<64>("new box", self.drawn, 0)[..out.len()]);
        self.drawn += 1;
    }
    fn approve(&mut self, show: Show) -> bool {
        self.shown.lock().unwrap().push(show);
        !self.refuses
    }
    fn store(&mut self, share: Share) -> bool {
        self.store.lock().unwrap().push(share);
        true
    }
}
fn stored(owners: &[Owner]) -> Vec<Share> {
    let last = |o: &Owner| o.store.lock().unwrap().last().unwrap().clone();
    owners.iter().map(last).collect()
}
/// Puts a new box in the place of p with these helpers. It gives the new box's share, if it stored one.
fn replace(
    key: &Made,
    shares: &[Share],
    p: Party,
    helpers: &[usize],
    w: &Watcher,
) -> Result<Share, String> {
    let mut boxes: Vec<Box<dyn Talk + Send>> = vec![Box::new(Local::restore(w.clone()))];
    for &i in helpers {
        boxes.push(Box::new(Local::help(&shares[i - 1], w.clone())));
    }
    let mut code = None;
    let done = repair(&mut boxes, key, p, |c| code = Some(*c));
    let shown = w.shown.lock().unwrap();
    assert!(
        shown
            .iter()
            .all(|s| Some(s.code) == code && s.job == Job::Replace(p))
    );
    let store = w.store.lock().unwrap();
    assert_eq!(store.len(), usize::from(done.is_ok()));
    done.map(|()| store[0].clone())
}
/// Whether the boxes of these shares sign within 40 sessions.
fn sign(key: &Made, shares: &[Share]) -> bool {
    let g = key.group().unwrap();
    let s = shares.iter().fold(0 as Parties, |s, x| s | 1 << (x.i - 1));
    (0..40).any(|try_| {
        let mut boxes: Vec<Box<dyn Talk + Send>> = Vec::new();
        for x in shares {
            let person = Owner {
                i: usize::from(x.i) - 1,
                run: 50 + try_,
                ..Owner::default()
            };
            boxes.push(Box::new(Local::sign(x, person)));
        }
        let salts: Vec<_> = (0..shares.len()).map(|i| fixed("salt", i, try_)).collect();
        session(&mut boxes, &g, &key.public(), s, &salts, b"", b"hello")
            .unwrap()
            .is_some()
    })
}

/// Replaces each box once, and signs with it. The lowest or the highest t of the others help.
fn replaces(t: usize, n: usize) {
    let (key, owners, _) = made(t, n);
    let shares = stored(&owners);
    for p in 1..=n {
        let mut helpers: Vec<_> = (1..=n).filter(|&i| i != p).collect();
        if p % 2 == 0 {
            helpers.truncate(t);
        } else {
            helpers.drain(..n - 1 - t);
        }
        let new = replace(&key, &shares, p as Party, &helpers, &Watcher::default()).unwrap();
        // It has all that the lost box had, but for its own two secrets.
        let old = &shares[p - 1];
        assert!(new.seed != old.seed && new.own != old.own);
        let mut same = new.clone();
        (same.seed, same.own) = (old.seed, old.own);
        assert!(
            same.encode()[..] == old.encode()[..],
            "box {p} of {t} of {n}"
        );

        let mut signers: Vec<_> = helpers[..t - 1]
            .iter()
            .map(|&i| shares[i - 1].clone())
            .collect();
        signers.push(new);
        signers.sort_by_key(|x| x.i);
        assert!(sign(&key, &signers), "box {p} of {t} of {n}");
    }
}
#[test]
fn a_new_box_of_two_of_three_signs() {
    replaces(2, 3);
}
#[test]
fn a_new_box_of_three_of_five_signs() {
    replaces(3, 5);
}
#[test]
fn a_new_box_of_the_other_sizes_signs() {
    std::thread::scope(|scope| {
        for (t, n) in [(2, 4), (3, 4), (2, 5), (4, 5)] {
            scope.spawn(move || replaces(t, n));
        }
    });
}

#[test]
fn two_lost_boxes_come_back_one_after_the_other() {
    let (key, owners, _) = made(3, 5);
    let mut shares = stored(&owners);
    shares[3] = replace(&key, &shares, 4, &[1, 2, 3], &Watcher::default()).unwrap();
    // The new box 4 helps the new box 5. They never met the old ones.
    let w = Watcher {
        drawn: 1,
        ..Watcher::default()
    };
    shares[4] = replace(&key, &shares, 5, &[1, 2, 4], &w).unwrap();
    assert!(sign(
        &key,
        &[shares[0].clone(), shares[3].clone(), shares[4].clone()]
    ));
}

/// A key of the library whose suite has repair, with the boxes' shares and the confirmed data.
fn seeded(t: usize, n: usize) -> (Vec<u8>, Vec<u8>, Vec<Signer>, Vec<Share>) {
    let seeds: Vec<Key> = (0..n).map(|i| fixed("seed", i, 0)).collect();
    let keys: Vec<_> = seeds
        .iter()
        .map(|s| rime::identity_key(s).unwrap())
        .collect();
    let options = Options {
        bound: true,
        wanted: false,
        attempts: 0,
    };
    let d = rime::describe_with(Suite::Seeded87, options, t as u8, b"test", &keys);
    let data = (0..20)
        .find_map(|run| {
            let mut relay = Relay::new(&d).unwrap();
            let (mut runs, mut said): (Vec<_>, Vec<_>) = (0..n)
                .map(|i| KeyGen::start(&seeds[i], &d, &fixed("run", i, run)).unwrap())
                .unzip();
            for _ in 0..4 {
                let replies = relay.round(&said).unwrap();
                said.clear();
                for (run, reply) in std::mem::take(&mut runs).into_iter().zip(replies) {
                    match run.reply(&reply) {
                        Ok(Next::Round(run, m)) => {
                            runs.push(*run);
                            said.push(m);
                        }
                        Ok(Next::Certified(m)) => said.push(m),
                        Err(rime::Abort::KeyCheck) => return None,
                        Err(e) => panic!("{e:?}"),
                    }
                }
            }
            Some(relay.finish(&said).unwrap())
        })
        .unwrap();
    let signers: Vec<_> = seeds
        .iter()
        .map(|s| Signer::recover(s, &d, &data).unwrap())
        .collect();
    let acks: Vec<_> = signers
        .iter()
        .map(|s| s.acknowledge(&[7; 32]).unwrap())
        .collect();
    // The boxes are the end of the data: the seeds of the pieces, a mac and a signature each.
    let len = 32 * sets::held(t as u16, n as u16, 1).count();
    let each = len + 64 + SIGNATURE;
    let some = &made(2, 3).1[0].store.lock().unwrap()[1].clone();
    let shares = (0..n)
        .map(|i| {
            let b = &data[data.len() - (n - i) * each..][..len + 64];
            let mut x = vec![0; len];
            hk(b"box")
                .part(&seeds[i])
                .part(&b[len..])
                .stream()
                .squeeze(&mut x);
            x.iter_mut().zip(b).for_each(|(x, b)| *x ^= b);
            let mut share = some.clone();
            (share.t, share.n, share.i) = (t as u16, n as u16, i as u16 + 1);
            (share.seed, share.gid) = (seeds[i], *signers[i].group().gid());
            share.pieces.as_flattened_mut()[..len].copy_from_slice(&x);
            share
        })
        .collect();
    let confirmed = rime::confirm(&d, &data, &acks).unwrap();
    (d, confirmed, signers, shares)
}
#[test]
fn a_parcel_is_that_of_the_library() {
    for (t, n) in [(2, 3), (3, 5), (4, 5)] {
        let (d, confirmed, signers, shares) = seeded(t, n);
        for p in 1..=n as Party {
            let (gid, ek) = rime::repair_key(&[9; 32], &d, &confirmed, p).unwrap();
            for (signer, share) in signers.iter().zip(&shares).filter(|(_, x)| x.i != p) {
                let request = [&p.to_le_bytes()[..], &ek].concat();
                let parcel = Local::help(share, Watcher::default())
                    .ask(&request)
                    .unwrap();
                assert!(parcel == signer.repair_parcel(&gid, p, &ek).unwrap());
            }
        }
    }
}

/// What goes to the new box p and to helper i of a key, and the parcels of the helpers.
struct Good {
    start: Vec<u8>,
    last: Vec<u8>,
    help: Vec<u8>,
}
fn good(key: &Made, shares: &[Share], p: Party, helpers: &[usize]) -> Good {
    let (view, public) = key.record();
    let listed: [u8; 64] = hk(b"public").part(public).public();
    let start = [&key.description, &p.to_le_bytes()[..], view, &listed].concat();
    let ek = Local::restore(Watcher::default()).ask(&start).unwrap();
    let help = [&p.to_le_bytes()[..], &ek].concat();
    let mut last = vec![helpers.len() as u8];
    for &i in helpers {
        last.extend(
            Local::help(&shares[i - 1], Watcher::default())
                .ask(&help)
                .unwrap(),
        );
    }
    last.extend(public);
    Good { start, last, help }
}
/// Plays the PC to a new box, and says whether it stored a share and why it stopped.
fn restore(w: &Watcher, start: &[u8], last: &[u8]) -> (bool, Option<String>) {
    let mut b = Local::restore(w.clone());
    let end = b
        .ask(start)
        .and_then(|_| b.ask(&[1]))
        .and_then(|_| b.ask(last))
        .err();
    (!w.store.lock().unwrap().is_empty(), end)
}

#[test]
fn a_changed_bit_gets_no_share_into_a_new_box() {
    let (key, owners, _) = made(2, 3);
    let shares = stored(&owners);
    let x = good(&key, &shares, 2, &[1, 3]);
    assert!(restore(&Watcher::default(), &x.start, &x.last).0);
    let places = |len: usize| {
        (0..40)
            .map(move |m| m * (len - 1) / 39)
            .chain([1, 2, 3, 5, 64, 1571, 1572])
    };
    let mut changes: Vec<_> = places(x.start.len()).map(|at| (0, at)).collect();
    changes.extend(places(x.last.len()).map(|at| (1, at)));
    std::thread::scope(|scope| {
        for part in changes.chunks(changes.len().div_ceil(4)) {
            let x = &x;
            scope.spawn(move || {
                for &(m, at) in part {
                    let mut asked = [x.start.clone(), x.last.clone()];
                    asked[m][at] ^= 1 << (at % 8);
                    let w = Watcher::default();
                    let (stored, _) = restore(&w, &asked[0], &asked[1]);
                    assert!(!stored, "a change at {at} of request {m}");
                }
            });
        }
    });
}

#[test]
fn a_helper_shows_the_key_that_it_helps() {
    let (key, owners, _) = made(3, 5);
    let shares = stored(&owners);
    let x = good(&key, &shares, 4, &[1]);
    let code = |request: &[u8]| {
        let w = Watcher::default();
        let end = Local::help(&shares[0], w.clone()).ask(request);
        let shown = w.shown.lock().unwrap().first().map(|s| s.code);
        assert_eq!(end.is_ok(), shown.is_some());
        shown
    };
    let good = code(&x.help).unwrap();
    // Any other ML-KEM key or place has another code, or is refused before the person sees one.
    for at in (0..KEM).step_by(97).chain([KEM - 1]) {
        let mut other = x.help.clone();
        other[2 + at] ^= 1;
        assert_ne!(code(&other), Some(good), "a change at {at}");
    }
    let place = |p: u16| code(&[&p.to_le_bytes()[..], &x.help[2..]].concat());
    assert!(
        [2, 3, 5]
            .map(place)
            .iter()
            .all(|c| c.is_some_and(|c| c != good))
    );
    assert!([0, 1, 6, 260].map(place).iter().all(Option::is_none));
}

#[test]
fn no_parcel_without_a_press_or_a_finished_key() {
    let (key, owners, _) = made(2, 3);
    let shares = stored(&owners);
    let x = good(&key, &shares, 2, &[1, 3]);
    let no = Watcher {
        refuses: true,
        ..Watcher::default()
    };
    let refused = |r: Result<_, String>| r.is_err_and(|e| e == "Refused");
    assert!(refused(Local::help(&shares[0], no.clone()).ask(&x.help)));
    assert_eq!(
        restore(&no, &x.start, &x.last),
        (false, Some("Refused".into()))
    );
    let mut early = shares[0].clone();
    early.confirmed = false;
    assert!(refused(
        Local::help(&early, Watcher::default()).ask(&x.help)
    ));
}

#[test]
fn parcels_that_miss_a_piece_or_differ_are_refused() {
    let (key, owners, _) = made(3, 5);
    let mut shares = stored(&owners);
    let fails = |helpers: &[usize], shares: &[Share], why: &str| {
        let x = good(&key, shares, 4, helpers);
        let end = restore(&Watcher::default(), &x.start, &x.last);
        assert_eq!(end, (false, Some(why.into())), "{helpers:?}");
    };
    fails(&[1, 2], &shares, "Refused");
    fails(&[1, 1, 2], &shares, "Refused");
    fails(&[], &shares, "Refused");
    // Helper 1 sends a false seed: once another has sent the right one, and once as the only one with this piece.
    shares[0].pieces[0][0] ^= 1;
    fails(&[1, 2, 3], &shares, "Nobody");
    fails(&[1, 2, 3, 5], &shares, "Nobody");
}

#[test]
fn a_key_that_takes_all_its_boxes_has_no_repair() {
    let (key, owners, _) = made(2, 2);
    let shares = stored(&owners);
    let (view, _) = key.record();
    let start = [&key.description, &[2, 0][..], view, &[0; 64]].concat();
    assert_eq!(
        restore(&Watcher::default(), &start, &[]).1,
        Some("Refused".into())
    );
    let x = made(2, 3);
    let help = good(&x.0, &stored(&x.1), 2, &[1]).help;
    let end = Local::help(&shares[0], Watcher::default()).ask(&help);
    assert_eq!(end, Err("Refused".into()));
}
