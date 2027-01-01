//! What a box keeps of a key, and the integer share that follows from it.
use crate::hash::{h, F, PIECE, TAG};
use crate::params::{Row, K, L, MOST_HELD, MOST_PARTIES};
use crate::ring::Poly;
use crate::sets::{has, held, Parties, Party};
use crate::simd::four;
use crate::{Abort, Digest, Key};
use core::hint::black_box;
use zeroize::{Zeroize, ZeroizeOnDrop, Zeroizing};

/// One party's share of a key. It is small, because the pieces of the key follow from their seeds.
#[derive(Clone, Zeroize, ZeroizeOnDrop)]
pub struct Share {
    /// The threshold, the number of parties, and this party's number from 1.
    pub t: u16,
    pub n: u16,
    pub i: Party,
    /// Whether all boxes have stored their shares. Until then the key signs nothing.
    pub confirmed: bool,
    /// The party's seed, which its identity key follows from, and which hedges its random bytes.
    pub seed: Key,
    /// The names of the key and of the run that made it.
    pub gid: Digest,
    pub sid: Digest,
    /// The seed of the matrix A, and the hash of the public key with which a message hash starts.
    pub rho: [u8; 32],
    pub tr: Digest,
    /// The hash of the public key and t0, which the PC sends in each session.
    pub public: Digest,
    /// The party's own key of F.
    pub own: Key,
    /// The key of F that it shares with each party, by number. Its own place is empty. See [Share::pairs_from_pieces].
    pub pairs: [Key; MOST_PARTIES],
    /// The seeds of the pieces that it holds, in the order of [crate::sets::held].
    pub pieces: [Key; MOST_HELD],
}

/// A vector of l + k polynomials with coefficients of 16 bits.
pub(crate) type Short = [[i16; 256]; L + K];

/// The bytes of a stored share.
pub const SHARE: usize = 5 + 32 + 64 + 64 + 32 + 64 + 64 + 32 + 32 * MOST_PARTIES + 32 * MOST_HELD;
/// The first byte of a stored share, which names its layout.
const LAYOUT: u8 = 1;

impl Share {
    /// Gives f each field after the first five bytes, in order.
    fn fields(&mut self, mut f: impl FnMut(&mut [u8])) {
        let Self {
            seed,
            gid,
            sid,
            rho,
            tr,
            public,
            own,
            pairs,
            pieces,
            ..
        } = self;
        f(seed);
        f(gid);
        f(sid);
        f(rho);
        f(tr);
        f(public);
        f(own);
        pairs.iter_mut().chain(pieces).for_each(|x| f(x));
    }
    pub(crate) const fn empty() -> Self {
        Self {
            t: 0,
            n: 0,
            i: 0,
            confirmed: false,
            seed: [0; 32],
            gid: [0; 64],
            sid: [0; 64],
            rho: [0; 32],
            tr: [0; 64],
            public: [0; 64],
            own: [0; 32],
            pairs: [[0; 32]; MOST_PARTIES],
            pieces: [[0; 32]; MOST_HELD],
        }
    }
    /// The share as the box stores it. All of it but the numbers and names is secret.
    pub fn encode(&self) -> Zeroizing<[u8; SHARE]> {
        let mut out = Zeroizing::new([0; SHARE]);
        out[..5].copy_from_slice(&[
            LAYOUT,
            self.t as u8,
            self.n as u8,
            self.i as u8,
            self.confirmed.into(),
        ]);
        let mut at = 5;
        self.clone().fields(|x| {
            out[at..at + x.len()].copy_from_slice(x);
            at += x.len();
        });
        out
    }
    pub fn decode(b: &[u8]) -> Result<Self, Abort> {
        if b.len() != SHARE || b[0] != LAYOUT || b[4] > 1 {
            return Err(Abort::Malformed);
        }
        let mut s = Self::empty();
        (s.t, s.n, s.i) = (b[1].into(), b[2].into(), b[3].into());
        s.confirmed = b[4] == 1;
        let mut at = 5;
        s.fields(|x| {
            x.copy_from_slice(&b[at..at + x.len()]);
            at += x.len();
        });
        s.row()?;
        Ok(s)
    }
    pub(crate) fn row(&self) -> Result<&'static Row, Abort> {
        Row::find(self.t, self.n)
            .filter(|_| self.i >= 1 && self.i <= self.n)
            .ok_or(Abort::Malformed)
    }
    /// Sets the key of each pair to a hash of the seeds of the pieces that both hold, as the suites of Rime with "keys
    /// from seeds" do, so that a box in the place of a lost one gets the same keys. Any t - 1 other boxes miss one of
    /// these seeds. If all boxes sign, no two share a piece, and the keys stay as they are.
    pub fn pairs_from_pieces(&mut self) {
        if self.t == self.n {
            return;
        }
        for j in (1..=self.n).filter(|&j| j != self.i) {
            let mut x = h(b"pair")
                .part(&self.sid)
                .word(1 << (self.i - 1) | 1 << (j - 1));
            for (c, seed) in held(self.t, self.n, self.i).zip(&self.pieces) {
                if !has(c, j) {
                    x = x.part(seed);
                }
            }
            self.pairs[usize::from(j) - 1] = *x.secret();
        }
    }
    pub(crate) fn pair(&self, j: Party) -> &Key {
        &self.pairs[usize::from(j) - 1]
    }
    /// The tag and the gate that one party gives another on a session, under their key.
    pub(crate) fn pass(&self, from: Party, to: Party, ssid: &Digest) -> Zeroizing<[u8; 80]> {
        let mut out = Zeroizing::new([0; 80]);
        let other = if from == self.i { to } else { from };
        F::new(self.pair(other), TAG, ssid).block(u32::from(from), &mut out[..]);
        out
    }
    /// The integer share for a signer set: the sum of the pieces with their weights, with the second part times 4,
    /// which makes the norm of a share nearly round.
    pub(crate) fn scaled(&self, s: Parties, out: &mut Short) -> Result<(), Abort> {
        let row = self.row()?;
        *out = [[0; 256]; L + K];
        for (c, seed) in held(self.t, self.n, self.i).zip(&self.pieces) {
            if !add_piece(row.weight(self.i, s, c), seed, &self.sid, c, out) {
                return Err(Abort::Nobody);
            }
        }
        Ok(())
    }
}

/// Adds a weight times the scaled piece of c, whose law is that of a secret key of FIPS 204. It gives false if a draw
/// fails, which has a negligible chance.
pub(crate) fn add_piece(
    weight: i32,
    seed: &Key,
    sid: &Digest,
    c: Parties,
    out: &mut Short,
) -> bool {
    let key: Zeroizing<Key> = h(b"piece/key").part(seed).part(sid).word(c).secret();
    let label = h(b"piece").part(sid).word(c).part(&[0]).public();
    let mut f = F::new(&key, PIECE, &label);
    let mut good = true;
    let mut p = Zeroizing::new([0; 256]);
    for (l, out) in out.iter_mut().enumerate() {
        good &= bounded(&mut f, 4 * l as u32, &mut p);
        let weight = if l < L { weight } else { 4 * weight };
        for (o, x) in out.iter_mut().zip(p.iter()) {
            *o = o.wrapping_add((weight * x) as i16);
        }
    }
    black_box(good)
}

/// All ones if a < b, else zero, for a and b below 2^31.
fn below(a: i32, b: i32) -> i32 {
    black_box(a.wrapping_sub(b) >> 31)
}
/// A polynomial with uniform coefficients in -2..2 from four blocks of F, by CoeffFromHalfByte of FIPS 204 on each
/// half-byte in order, and whether 256 values were kept. No branch or address follows a half-byte.
fn bounded(f: &mut F, first: u32, out: &mut Poly) -> bool {
    let (mut kept, mut count) = (Zeroizing::new([0u8; 256]), 0i32);
    let mut block = Zeroizing::new([0u8; 136]);
    for m in 0..4 {
        f.block(first + m, &mut block[..]);
        for &byte in block.iter() {
            for v in [byte & 15, byte >> 4] {
                let keep = below(i32::from(v), 15);
                let value = v & (keep & below(count, 256)) as u8;
                let here = four(count as u8);
                // Four places at a time: a place matches where its number less the count is zero in each bit.
                for (j, k) in kept.chunks_exact_mut(4).enumerate() {
                    let at = 4 * j as u32;
                    let differ = (at * 0x0101_0101 + 0x0302_0100) ^ here;
                    // The top bit of each byte of `zero` says whether the byte of `differ` is zero.
                    let zero = !(((differ & 0x7f7f_7f7f) + 0x7f7f_7f7f) | differ) & 0x8080_8080;
                    let mask = black_box(zero >> 7).wrapping_mul(u32::from(value));
                    let old = u32::from_le_bytes([k[0], k[1], k[2], k[3]]);
                    k.copy_from_slice(&(old | mask).to_le_bytes());
                }
                count = count.wrapping_sub(keep);
            }
        }
    }
    for (o, &v) in out.iter_mut().zip(kept.iter()) {
        let v = i32::from(v);
        *o = 2 - (v - (5 & !below(v, 5)) - (5 & !below(v, 10)));
    }
    below(count, 256) == 0
}
