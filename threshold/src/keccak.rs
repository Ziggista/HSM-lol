//! The Keccak sponge: SHAKE (FIPS 202) and KMACXOF256 (SP 800-185). Time depends on lengths alone.
//!
//! From the `mldsa` crate of crypto-notes (MIT or CC0-1.0), cut down to what a signer calls.
use zeroize::Zeroize;

const RC: [u64; 24] = [
    0x0000000000000001,
    0x0000000000008082,
    0x800000000000808a,
    0x8000000080008000,
    0x000000000000808b,
    0x0000000080000001,
    0x8000000080008081,
    0x8000000000008009,
    0x000000000000008a,
    0x0000000000000088,
    0x0000000080008009,
    0x000000008000000a,
    0x000000008000808b,
    0x800000000000008b,
    0x8000000000008089,
    0x8000000000008003,
    0x8000000000008002,
    0x8000000000000080,
    0x000000000000800a,
    0x800000008000000a,
    0x8000000080008081,
    0x8000000000008080,
    0x0000000080000001,
    0x8000000080008008,
];
const RHO: [u32; 25] = [
    0, 1, 62, 28, 27, 36, 44, 6, 55, 20, 3, 10, 43, 25, 39, 41, 45, 15, 21, 8, 18, 2, 61, 56, 14,
];

#[inline(always)]
fn row(a: &[u64; 25], d: &[u64; 5], y: usize, out: &mut [u64; 25]) {
    let mut b = [0u64; 5];
    for x in 0..5 {
        let from = (x + 3 * y) % 5;
        b[x] = (a[from + 5 * x] ^ d[from]).rotate_left(RHO[from + 5 * x]);
    }
    for x in 0..5 {
        out[x + 5 * y] = b[x] ^ (!b[(x + 1) % 5] & b[(x + 2) % 5]);
    }
}

/// One round, from a into out.
#[inline(always)]
fn round(a: &[u64; 25], rc: u64, out: &mut [u64; 25]) {
    let mut c = [0u64; 5];
    for x in 0..5 {
        c[x] = a[x] ^ a[x + 5] ^ a[x + 10] ^ a[x + 15] ^ a[x + 20];
    }
    let mut d = [0u64; 5];
    for x in 0..5 {
        d[x] = c[(x + 4) % 5] ^ c[(x + 1) % 5].rotate_left(1);
    }
    row(a, &d, 0, out);
    row(a, &d, 1, out);
    row(a, &d, 2, out);
    row(a, &d, 3, out);
    row(a, &d, 4, out);
    out[0] ^= rc;
}

#[inline(never)]
fn permute(a: &mut [u64; 25]) {
    let mut e = [0u64; 25];
    for i in 0..12 {
        round(a, RC[2 * i], &mut e);
        round(&e, RC[2 * i + 1], a);
    }
    e.zeroize();
}

/// A sponge that takes input. `finish` turns it into a [Stream] of output.
#[derive(Clone)]
pub struct Xof {
    state: [u64; 25],
    rate: usize,
    suffix: u8,
    pos: usize,
}

/// A sponge that gives output.
pub struct Stream {
    state: [u64; 25],
    rate: usize,
    pos: usize,
}

impl Drop for Xof {
    fn drop(&mut self) {
        self.state.zeroize();
    }
}
impl Drop for Stream {
    fn drop(&mut self) {
        self.state.zeroize();
    }
}

impl Xof {
    fn new(rate: usize, suffix: u8) -> Self {
        Self {
            state: [0; 25],
            rate,
            suffix,
            pos: 0,
        }
    }
    pub fn shake128() -> Self {
        Self::new(168, 0x1f)
    }
    pub fn shake256() -> Self {
        Self::new(136, 0x1f)
    }
    /// KMACXOF256 up to its message.
    pub fn kmac256(key: &[u8; 32], custom: &[u8]) -> Self {
        let mut x = Self::new(136, 0x04);
        x.absorb(&[1, 136]);
        x.string(b"KMAC");
        x.string(custom);
        x.fill();
        x.absorb(&[1, 136]);
        x.string(key);
        x.fill();
        x
    }
    pub fn finish_kmac(mut self) -> Stream {
        self.absorb(&[0, 1]);
        self.finish()
    }
    /// encode_string, for a string of fewer than 8,192 bytes.
    fn string(&mut self, s: &[u8]) {
        let bits = 8 * s.len() as u16;
        if bits < 256 {
            self.absorb(&[1, bits as u8]);
        } else {
            self.absorb(&[2, (bits >> 8) as u8, bits as u8]);
        }
        self.absorb(s);
    }
    fn fill(&mut self) {
        if self.pos != 0 {
            permute(&mut self.state);
            self.pos = 0;
        }
    }
    fn xor(&mut self, at: usize, byte: u8) {
        self.state[at / 8] ^= u64::from(byte) << (8 * (at % 8));
    }
    pub fn absorb(&mut self, mut data: &[u8]) {
        while !data.is_empty() {
            if self.pos.is_multiple_of(8) && data.len() >= 8 {
                let mut lane = [0; 8];
                lane.copy_from_slice(&data[..8]);
                self.state[self.pos / 8] ^= u64::from_le_bytes(lane);
                self.pos += 8;
                data = &data[8..];
            } else {
                self.xor(self.pos, data[0]);
                self.pos += 1;
                data = &data[1..];
            }
            if self.pos == self.rate {
                permute(&mut self.state);
                self.pos = 0;
            }
        }
    }
    pub fn finish(mut self) -> Stream {
        self.xor(self.pos, self.suffix);
        self.xor(self.rate - 1, 0x80);
        permute(&mut self.state);
        Stream {
            state: self.state,
            rate: self.rate,
            pos: 0,
        }
    }
    /// The first N bytes of the output.
    pub fn digest<const N: usize>(self) -> [u8; N] {
        let mut out = [0; N];
        self.finish().squeeze(&mut out);
        out
    }
}

impl Stream {
    /// Fills out with the next bytes.
    pub fn squeeze(&mut self, out: &mut [u8]) {
        let mut at = 0;
        while at < out.len() {
            if self.pos == self.rate {
                permute(&mut self.state);
                self.pos = 0;
            }
            if self.pos.is_multiple_of(8) && out.len() - at >= 8 {
                out[at..at + 8].copy_from_slice(&self.state[self.pos / 8].to_le_bytes());
                at += 8;
                self.pos += 8;
            } else {
                out[at] = (self.state[self.pos / 8] >> (8 * (self.pos % 8))) as u8;
                at += 1;
                self.pos += 1;
            }
        }
    }
}
