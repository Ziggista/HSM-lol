//! The boxes' signing sessions against Rime's own library: each value that a box gives equals the library's for the same
//! key and random bytes, and the library makes an ordinary signature of them.
mod common;
use common::{Fixed, Group, fixed, group, row};
use pico2hsm_threshold::hash::hk;
use pico2hsm_threshold::params::{PART, RESPONSE};
use pico2hsm_threshold::sets::members;
use rime::Session;
use threshold_host::local::Local;
use threshold_host::talk::Talk;

const MESSAGE: &[u8] = b"a message for the boxes";

/// One session of the signer set s, from first random bytes numbered by `session`. None if no attempt held.
fn run(x: &Group, s: u16, session: usize) -> Option<Vec<u8>> {
    recorded(x, s, session, &mut Vec::new())
}
/// The same. It also writes down each request to the first signer and its reply.
fn recorded(x: &Group, s: u16, session: usize, tape: &mut Vec<Vec<u8>>) -> Option<Vec<u8>> {
    let (t, attempts) = (usize::from(s.count_ones() as u16), x.g.row().attempts());
    let parties: Vec<usize> = members(s).map(|i| usize::from(i) - 1).collect();
    let drawn = 3 * session;
    let mut boxes: Vec<_> = parties
        .iter()
        .map(|&i| {
            Local::sign(
                &x.shares[i],
                Fixed {
                    i,
                    drawn,
                    signers: s,
                    message: MESSAGE.to_vec(),
                },
            )
        })
        .collect();

    let handles: Vec<_> = boxes.iter_mut().map(|b| b.ask(&[]).unwrap()).collect();
    let (mut offers, mut expected) = (Vec::new(), Vec::new());
    for &i in &parties {
        let (o, h) = x.signers[i].offer(&fixed("random", i, drawn));
        offers.push(o);
        expected.push(h);
    }
    assert_eq!(handles, expected);
    tape.extend([vec![], handles[0].clone()]);

    let salts: Vec<_> = parties.iter().map(|&i| fixed("salt", i, session)).collect();
    let (mut c, requests) = Session::begin(&x.g, s, &handles, &salts).unwrap();
    let (mut states, mut values) = (Vec::new(), Vec::new());
    for (m, o) in offers.into_iter().enumerate() {
        let i = parties[m];
        values.push(boxes[m].ask(&requests[m]).unwrap());
        let mut hedged = requests[m].clone();
        let hedge: [u8; 32] = fixed::<64>("random", i, drawn + 1)[..32]
            .try_into()
            .unwrap();
        let salt: [u8; 32] = hk(b"hedge")
            .part(&x.seeds[i])
            .part(&requests[m][64..96])
            .part(&hedge)
            .public();
        hedged[64..96].copy_from_slice(&salt);
        let fresh = fixed::<64>("random", i, drawn + 2)[..48]
            .try_into()
            .unwrap();
        let (state, _, value) = x.signers[i].commit(o, &hedged, &fresh).unwrap();
        assert!(
            values[m] == value,
            "the commitments of box {} differ",
            i + 1
        );
        states.push(state);
    }
    c.committed(&x.g, &values).unwrap();
    tape.extend([requests[0].clone(), values[0].clone()]);

    let requests = c.reveal(b"", MESSAGE).unwrap();
    values.clear();
    let (head, sums) = (66 + 64 * t, PART * attempts);
    let sum = requests[0][head..head + sums].to_vec();
    let mut revealed = Vec::new();
    for (m, state) in states.into_iter().enumerate() {
        let i = parties[m];
        let r = &requests[m];
        let len = (MESSAGE.len() as u32).to_le_bytes();
        let request = [&r[..head], &[0], &len, MESSAGE, &sum].concat();
        values.push(boxes[m].ask(&request).unwrap());
        if m == 0 {
            tape.extend([request, values[0].clone()]);
        }
        let q = x.signers[i].read_reveal(state, r).unwrap();
        let (state, value) = x.signers[i].reveal(q, x.g.gid(), s, b"", MESSAGE).unwrap();
        assert!(
            values[m] == value,
            "the reveal values of box {} differ",
            i + 1
        );
        revealed.push(state);
    }

    let requests = c.revealed(&x.g, &values).ok()?;
    values.clear();
    for (m, state) in revealed.into_iter().enumerate() {
        let request = [&requests[m][..], &x.public, &sum].concat();
        let reply = boxes[m].ask(&request).unwrap();
        if m == 0 {
            tape.extend([request, reply.clone()]);
        }
        let (responses, bits) = reply.split_at(reply.len() - attempts.div_ceil(8));
        assert_eq!(responses.len() % RESPONSE, 0);
        values.push([bits, responses].concat());
        let value = x.signers[parties[m]].sign(state, &requests[m]).unwrap();
        assert!(
            values[m] == value,
            "the responses of box {} differ",
            parties[m] + 1
        );
    }
    c.signed(&x.g, &values).unwrap()
}

/// Sessions of one signer set until one gives a signature, which Rime's library and its ML-DSA code then verify.
fn sign(x: &Group, s: u16) -> usize {
    for session in 0..40 {
        if let Some(signature) = run(x, s, session) {
            assert!(mldsa::verify(
                mldsa::Set::MlDsa87,
                x.g.public_key(),
                b"",
                MESSAGE,
                &signature
            ));
            return session + 1;
        }
    }
    panic!("no signature in 40 sessions");
}

#[test]
fn two_of_three_gives_the_bytes_of_the_library() {
    let x = group(2, 3);
    for s in [0b011, 0b110, 0b101] {
        sign(&x, s);
    }
}
#[test]
fn three_of_five_gives_the_bytes_of_the_library() {
    let x = group(3, 5);
    for s in [0b00111, 0b11010, 0b11100] {
        sign(&x, s);
    }
}
#[test]
fn the_other_sizes_give_the_bytes_of_the_library() {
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
            scope.spawn(move || sign(&group(t, n), (1 << t) - 1));
        }
    });
}
#[test]
fn the_tables_are_those_of_the_rows() {
    for row in &pico2hsm_threshold::ROWS {
        assert!(
            threshold_host::tables::of(row) == row.tables,
            "{} of {}",
            row.t,
            row.n
        );
    }
    assert_eq!(row(3, 5).attempts, 35);
}

/// Writes a session of the first box for `threshold/board`, which runs it on an emulated chip.
#[test]
#[ignore = "run.sh of threshold/board calls it"]
fn record() {
    let arg = |name: &str| std::env::var(name).unwrap();
    let (t, n) = (
        arg("T").parse::<usize>().unwrap(),
        arg("N").parse::<usize>().unwrap(),
    );
    let x = group(t, n);
    let (mut tape, mut session) = (Vec::new(), 0);
    while recorded(&x, (1 << t) - 1, session, &mut tape).is_none() {
        tape.clear();
        session += 1;
    }
    let mut out = x.shares[0].encode().to_vec();
    (0..3).for_each(|m| out.extend(fixed::<64>("random", 0, 3 * session + m)));
    for part in tape {
        out.extend((part.len() as u32).to_le_bytes());
        out.extend(part);
    }
    std::fs::write(arg("OUT"), out).unwrap();
}
