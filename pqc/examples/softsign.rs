//! Stands in for the device when testing host tools: the same ML-DSA and
//! ML-KEM code, on the host.
//!
//! ```text
//! softsign ml-dsa-87 <seed hex> pub | sign | mu       (message or µ on stdin)
//! softsign ml-kem-1024 <seed hex> pub | decapsulate   (ciphertext on stdin)
//! ```
//!
//! Raw bytes on stdout.
use pico2hsm_pqc::{mldsa, mlkem};
use std::io::{Read, Write};

fn main() {
    let a: Vec<String> = std::env::args().collect();
    let [_, name, seed, op] = &a[..] else {
        panic!("softsign SET SEED OPERATION");
    };
    let seed: Vec<u8> = (0..seed.len() / 2)
        .map(|i| u8::from_str_radix(&seed[2 * i..2 * i + 2], 16).unwrap())
        .collect();
    let mut input = Vec::new();
    if op != "pub" {
        std::io::stdin().read_to_end(&mut input).unwrap();
    }
    let mut sets = mldsa::Set::ALL.into_iter();
    let out = match sets.find(|s| s.name().eq_ignore_ascii_case(name)) {
        Some(set) => dsa(set, &seed[..].try_into().unwrap(), op, &input),
        None => {
            let mut sets = mlkem::Set::ALL.into_iter();
            let set = sets.find(|s| s.name().eq_ignore_ascii_case(name)).unwrap();
            kem(set, &seed[..].try_into().unwrap(), op, &input)
        }
    };
    std::io::stdout().write_all(&out).unwrap();
}

fn dsa(set: mldsa::Set, seed: &[u8; mldsa::SEED_LEN], op: &str, input: &[u8]) -> Vec<u8> {
    if op == "pub" {
        let mut pk = vec![0; set.pk_len()];
        mldsa::public_key(set, seed, &mut pk).unwrap();
        return pk;
    }
    let msg = match op {
        "sign" => mldsa::Message::Pure {
            msg: input,
            ctx: b"",
        },
        "mu" => mldsa::Message::ExternalMu(input.try_into().unwrap()),
        _ => panic!("{op}?"),
    };
    let mut sig = vec![0; set.sig_len()];
    mldsa::sign(set, seed, msg, &[0; 32], &mut sig).unwrap();
    sig
}

fn kem(set: mlkem::Set, seed: &[u8; mlkem::SEED_LEN], op: &str, input: &[u8]) -> Vec<u8> {
    match op {
        "pub" => {
            let mut ek = vec![0; set.ek_len()];
            mlkem::public_key(set, seed, &mut ek).unwrap();
            ek
        }
        "decapsulate" => mlkem::decapsulate(set, seed, input).unwrap().to_vec(),
        _ => panic!("{op}?"),
    }
}
