//! HMAC_DRBG with SHA-256 (SP 800-90A Rev. 1, 10.1.2) and the two health
//! tests of SP 800-90B (4.4) for the noise source that seeds it.  No
//! hardware access: `rng` feeds it.

use hmac::{Hmac, Mac};
use pico2hsm_core::error::CryptoError;
use sha2::Sha256;
use zeroize::{Zeroize, ZeroizeOnDrop};

/// Entropy input of one instantiation, nonce included.  The generator needs
/// 384 bits; this asks the noise source for 768, so that half a bit of
/// entropy per output bit is enough.
pub const SEED_LEN: usize = 96;
/// Most bytes one request may ask for (SP 800-90A, table 2: 2^19 bits).
pub const MAX_REQUEST: usize = 1 << 16;

#[derive(Zeroize, ZeroizeOnDrop)]
pub struct HmacDrbg {
    k: [u8; 32],
    v: [u8; 32],
}

fn hmac<'a>(key: &[u8; 32], parts: impl IntoIterator<Item = &'a [u8]>) -> [u8; 32] {
    let mut m =
        <Hmac<Sha256> as Mac>::new_from_slice(key).unwrap_or_else(|_| unreachable!("any length"));
    for p in parts {
        m.update(p);
    }
    m.finalize().into_bytes().into()
}

impl HmacDrbg {
    /// Instantiate; `seed` is entropy input, nonce and personalization
    /// string, in that order.
    pub fn new(seed: &[&[u8]]) -> Self {
        let mut d = HmacDrbg {
            k: [0; 32],
            v: [1; 32],
        };
        d.update(seed);
        d
    }

    /// Reseed; `seed` is entropy input and additional input.
    pub fn reseed(&mut self, seed: &[&[u8]]) {
        self.update(seed);
    }

    fn update(&mut self, data: &[&[u8]]) {
        let empty = data.iter().all(|p| p.is_empty());
        for round in 0..=u8::from(!empty) {
            let parts = [&self.v[..], &[round][..]];
            self.k = hmac(&self.k, parts.into_iter().chain(data.iter().copied()));
            self.v = hmac(&self.k, [&self.v[..]]);
        }
    }

    /// Fill `out`.  The caller reseeds often enough (the limit is 2^48
    /// requests).
    pub fn generate(&mut self, out: &mut [u8], additional: &[u8]) -> Result<(), CryptoError> {
        if out.len() > MAX_REQUEST {
            return Err(CryptoError::RngFailure);
        }
        if !additional.is_empty() {
            self.update(&[additional]);
        }
        for chunk in out.chunks_mut(32) {
            self.v = hmac(&self.k, [&self.v[..]]);
            chunk.copy_from_slice(&self.v[..chunk.len()]);
        }
        self.update(&[additional]);
        Ok(())
    }
}

/// What one seed has served, and when it takes a new one.
pub struct Served {
    requests: u32,
    bytes: usize,
}

impl Served {
    const REQUESTS: u32 = 1_000;
    /// 2^17 bits, the limit of an RBG2 construction (SP 800-90C).
    pub const BYTES: usize = 1 << 14;

    pub const fn new() -> Self {
        Served {
            requests: 0,
            bytes: 0,
        }
    }
    pub fn room_for(&self, bytes: usize) -> bool {
        self.requests < Self::REQUESTS && self.bytes + bytes <= Self::BYTES
    }
    pub fn add(&mut self, bytes: usize) {
        self.requests += 1;
        self.bytes += bytes;
    }
}

/// Continuous health tests on the bytes of the noise source.  They assume
/// 4 bits of entropy per byte and a false alarm rate of 2^-30: a healthy
/// source practically never fails, a stuck or strongly biased one does.
/// A failure is permanent until reset.
pub struct HealthTests {
    last: Option<u8>,
    repeats: u16,
    first: u8,
    seen: u16,
    same: u16,
    failed: bool,
}

/// Repetition count: 1 + 30 / 4.
const REPEAT_CUTOFF: u16 = 9;
/// Adaptive proportion: window and critical value of a binomial(512, 1/16).
const WINDOW: u16 = 512;
const PROPORTION_CUTOFF: u16 = 71;
/// Bytes tested before the source is used for the first time (4.3).
pub const STARTUP_BYTES: usize = 1032;

impl HealthTests {
    pub const fn new() -> Self {
        HealthTests {
            last: None,
            repeats: 0,
            first: 0,
            seen: 0,
            same: 0,
            failed: false,
        }
    }

    /// Test `bytes`; an error from the first failure on.
    pub fn check(&mut self, bytes: &[u8]) -> Result<(), CryptoError> {
        for &b in bytes {
            if self.last == Some(b) {
                self.repeats += 1;
            } else {
                self.last = Some(b);
                self.repeats = 1;
            }
            if self.seen == 0 {
                self.first = b;
                self.same = 0;
            }
            self.same += u16::from(b == self.first);
            self.seen = (self.seen + 1) % WINDOW;
            if self.repeats >= REPEAT_CUTOFF || self.same >= PROPORTION_CUTOFF {
                self.failed = true;
            }
        }
        if self.failed {
            Err(CryptoError::RngFailure)
        } else {
            Ok(())
        }
    }
}

impl Default for HealthTests {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    extern crate std;
    use std::vec::Vec;

    fn hex(s: &str) -> Vec<u8> {
        (0..s.len() / 2)
            .map(|i| u8::from_str_radix(&s[2 * i..2 * i + 2], 16).unwrap())
            .collect()
    }

    /// NIST ACVP hmacDRBG-1.0, SHA2-256, with and without prediction
    /// resistance.  One line per test: entropy, nonce, personalization,
    /// then per step `g`/`r`, additional input, entropy; the output last.
    #[test]
    fn acvp_vectors() {
        let mut n = 0;
        for line in include_str!("../../tests/vectors/acvp_hmac_drbg_sha256.txt").lines() {
            let f: Vec<&str> = line.split(' ').collect();
            let mut d = HmacDrbg::new(&[&hex(f[0]), &hex(f[1]), &hex(f[2])]);
            let want = hex(f[f.len() - 1]);
            let mut out = std::vec![0; want.len()];
            for step in f[3..f.len() - 1].chunks(3) {
                let (add, ent) = (hex(step[1]), hex(step[2]));
                match (step[0], ent.is_empty()) {
                    ("r", _) => d.reseed(&[&ent, &add]),
                    (_, true) => d.generate(&mut out, &add).unwrap(),
                    (_, false) => {
                        d.reseed(&[&ent, &add]);
                        d.generate(&mut out, &[]).unwrap();
                    }
                }
            }
            assert_eq!(out, want);
            n += 1;
        }
        assert_eq!(n, 30);
    }

    /// However the bytes are asked for, no seed serves more than 2^17 bits.
    #[test]
    fn a_seed_is_changed_in_time() {
        for (size, requests) in [(1, 1_000), (16, 1_000), (17, 963), (1_000, 16), (16_384, 1)] {
            let mut s = Served::new();
            let n = (0..2_000).take_while(|_| {
                let room = s.room_for(size);
                s.add(size);
                room
            });
            assert_eq!(n.count(), requests, "{size}");
        }
    }

    #[test]
    fn health_tests_pass_good_noise_and_catch_bad() {
        let mut d = HmacDrbg::new(&[b"noise"]);
        let mut good = std::vec![0u8; 60_000];
        for _ in 0..50 {
            d.generate(&mut good, &[]).unwrap();
            assert!(HealthTests::new().check(&good).is_ok());
        }
        // Stuck.
        assert!(HealthTests::new().check(&[0x5A; 9]).is_err());
        assert!(HealthTests::new().check(&[0x5A; 8]).is_ok());
        // One value a quarter of the time.
        let mut biased = good.clone();
        for b in biased.iter_mut().step_by(4) {
            *b = 0;
        }
        assert!(HealthTests::new().check(&biased).is_err());
        // Failure sticks.
        let mut h = HealthTests::new();
        assert!(h.check(&[1; 20]).is_err());
        assert!(h.check(&good[..100]).is_err());
    }
}
