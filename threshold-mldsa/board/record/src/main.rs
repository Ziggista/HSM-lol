//! Runs a whole group on this PC from fixed bytes, and writes down what the signer in place 1 took and gave at each
//! step, for the replay on an emulated board. Test keys only: every secret here follows from a fixed word.
use rime::{Form, KeyGen, Next, Options, Relay, Session, Signer, Suite};
use sha2::{Digest, Sha256};

/// Fixed bytes for a named place.
fn fixed<const N: usize>(name: &str, i: usize, n: usize) -> [u8; N] {
    let mut out = [0; N];
    for (m, part) in out.chunks_mut(32).enumerate() {
        part.copy_from_slice(&Sha256::digest(format!("board replay {name} {i} {n} {m}"))[..part.len()]);
    }
    out
}

fn main() {
    let a: Vec<String> = std::env::args().collect();
    let arg = |i: usize| a[i].parse::<usize>().unwrap();
    let (byte, t, n, attempts, dir) = (arg(1), arg(2), arg(3), arg(4), &a[5]);
    std::fs::create_dir_all(dir).unwrap();
    let mut record: Vec<Vec<u8>> = Vec::new();
    let seeds: Vec<[u8; 32]> = (0..n).map(|i| fixed("seed", i, 0)).collect();
    let keys: Vec<_> = seeds.iter().map(|s| rime::identity_key(s).unwrap()).collect();
    let options = Options { bound: true, wanted: false, attempts: attempts as u16 };
    let d = rime::describe_with(Suite::of(byte as u8 % 32).unwrap(), options, t as u8, b"board", &keys);
    let mut number = 0;
    let (data, signers) = 'run: loop {
        number += 1;
        record.clear();
        record.push(d.clone());
        record.push(fixed::<32>("run", 0, number).to_vec());
        let mut relay = Relay::new(&d).unwrap();
        let (mut runs, mut messages): (Vec<_>, Vec<_>) =
            (0..n).map(|i| KeyGen::start(&seeds[i], &d, &fixed("run", i, number)).unwrap()).unzip();
        record.push(messages[0].clone());
        for _ in 0..4 {
            let replies = relay.round(&messages).unwrap();
            messages.clear();
            for (i, run) in std::mem::take(&mut runs).into_iter().enumerate() {
                match run.reply(&replies[i]) {
                    Ok(Next::Round(run, m)) => {
                        runs.push(*run);
                        messages.push(m);
                    }
                    Ok(Next::Certified(m)) => messages.push(m),
                    // The key check refuses about one run in a hundred.
                    Err(rime::Abort::KeyCheck) => continue 'run,
                    Err(e) => panic!("{e:?}"),
                }
            }
            record.push(replies[0].clone());
            record.push(messages[0].clone());
        }
        let data = relay.finish(&messages).unwrap();
        break (data.clone(), seeds.iter().map(|s| Signer::recover(s, &d, &data).unwrap()).collect::<Vec<_>>());
    };
    record.push(data.clone());
    let g = rime::group(&d, &data).unwrap();
    let set = (1u16 << t) - 1;
    let base = record.len();
    for session in 0.. {
        record.truncate(base);
        record.push(fixed::<48>("offer", 0, session).to_vec());
        record.push(fixed::<48>("commit", 0, session).to_vec());
        let (mut offers, mut handles) = (Vec::new(), Vec::new());
        for (i, s) in signers[..t].iter().enumerate() {
            let (o, h) = s.offer(&fixed("offer", i, session));
            offers.push(o);
            handles.push(h);
        }
        let salts: Vec<_> = (0..t).map(|i| fixed("salt", i, session)).collect();
        let (mut s, requests) = Session::begin(&g, set, &handles, &salts).unwrap();
        let (mut states, mut values) = (Vec::new(), Vec::new());
        for (i, o) in offers.into_iter().enumerate() {
            let (c, _, v) = signers[i].commit(o, &requests[i], &fixed("commit", i, session)).unwrap();
            states.push(c);
            values.push(v);
        }
        record.push(requests[0].clone());
        record.push(values[0].clone());
        s.committed(&g, &values).unwrap();
        let requests = s.reveal(b"", b"a message for the board").unwrap();
        let (mut revealed, mut values) = (Vec::new(), Vec::new());
        for (i, c) in states.into_iter().enumerate() {
            let q = signers[i].read_reveal(c, &requests[i]).unwrap();
            let (r, v) = signers[i].reveal(q, g.gid(), set, b"", b"a message for the board").unwrap();
            revealed.push(r);
            values.push(v);
        }
        record.push(requests[0].clone());
        record.push(values[0].clone());
        let Ok(requests) = s.revealed(&g, &values) else { continue };
        record.push(requests[0].clone());
        let signature = if g.row().form() == Form::Masked {
            let values: Vec<_> =
                revealed.into_iter().enumerate().map(|(i, r)| signers[i].sign(r, &requests[i]).unwrap()).collect();
            record.push(values[0].clone());
            s.signed(&g, &values).unwrap()
        } else {
            let (flagged, values): (Vec<_>, Vec<_>) =
                revealed.into_iter().enumerate().map(|(i, r)| signers[i].flag(r, &requests[i]).unwrap()).unzip();
            record.push(values[0].clone());
            let Some(requests) = s.flagged(&g, &values).unwrap() else { continue };
            let values: Vec<_> = flagged
                .into_iter()
                .enumerate()
                .map(|(i, f)| signers[i].respond_to(f, &requests[i]).unwrap())
                .collect();
            record.push(requests[0].clone());
            record.push(values[0].clone());
            s.responded(&g, &values).unwrap()
        };
        if signature.is_some() {
            break;
        }
    }
    let mut out = Vec::new();
    for x in &record {
        out.extend((x.len() as u32).to_le_bytes());
        out.extend(x);
    }
    std::fs::write(format!("{dir}/record.dat"), out).unwrap();
    std::fs::write(format!("{dir}/seed.dat"), seeds[0]).unwrap();
    let title = format!("{t} of {n}, suite {byte}, {} attempts", g.row().attempts());
    std::fs::write(format!("{dir}/title.txt"), title).unwrap();
}
