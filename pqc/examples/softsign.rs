//! Stands in for the device when testing host tools: the same ML-DSA code,
//! on the host.  `softsign <seed hex> pub`, or `softsign <seed hex> sign`
//! / `mu` with the message or µ on stdin.  Raw bytes on stdout.
use pico2hsm_pqc::mldsa::*;
use std::io::{Read, Write};

fn main() {
    let a: Vec<String> = std::env::args().collect();
    let seed: Vec<u8> = (0..32)
        .map(|i| u8::from_str_radix(&a[1][2 * i..2 * i + 2], 16).unwrap())
        .collect();
    let seed: [u8; 32] = seed.try_into().unwrap();
    let mut out = std::io::stdout();
    if a[2] == "pub" {
        let mut pk = [0; PK_LEN];
        public_key(&seed, &mut pk).unwrap();
        return out.write_all(&pk).unwrap();
    }
    let mut m = Vec::new();
    std::io::stdin().read_to_end(&mut m).unwrap();
    let mut sig = [0; SIG_LEN];
    let mu: [u8; MU_LEN];
    let msg = if a[2] == "mu" {
        mu = m[..].try_into().unwrap();
        Message::ExternalMu(&mu)
    } else {
        Message::Pure { msg: &m, ctx: b"" }
    };
    sign(&seed, msg, &[0; 32], &mut sig).unwrap();
    out.write_all(&sig).unwrap();
}
