//! Making a key on the boxes against Rime's own library: each message equals the library's for the same random bytes, and
//! the shares that the boxes store sign.
mod common;
use common::{Owner, fixed, joined, made, record_of};
use pico2hsm_threshold::params::SIGNATURE;
use pico2hsm_threshold::{CODE, Key};
use rime::{KeyGen, Next, Signer};
use threshold_host::local::Local;
use threshold_host::sign::session;
use threshold_host::talk::Talk;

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
        let mut expected = common::share(t, n, o.i + 1, &seed, &key.description, &data);
        // But for the keys of the pairs, which follow from the pieces.
        expected.pairs_from_pieces();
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
