//! Steering: a public choice of an offset of the summed commitment W, and of the bucket of up to three of its
//! coefficients, so that the signature needs few hints. All inputs are public. Every signer and the PC reach the same
//! choice, and a signer keeps only the commitment hash of it.
//!
//! From `rime` of crypto-notes (MIT or CC0-1.0), in fixed memory and with four bytes of a row at a time.
use crate::keccak::Xof;
use crate::params::{FILTER, K, Q, TAU};
use crate::ring::{entry, sample_in_ball, start, Poly, Turns};
use crate::simd::{add, add_sat, four, load, squares, sub_sat, sum};
use crate::{take, Digest};

/// A row (-a, a, -a), so that a product with a power of X is a slice.
type Turned<T> = [T; 768];
type Bytes = [u8; 256];

/// The tables of one key and the working memory of one attempt: 52 KB.
pub struct Steer<'a> {
    /// The phases of A's first and second column, and the coarse phase of the first.
    first: &'a mut [[u16; 256]; K],
    second: &'a mut [[u16; 256]; K],
    coarse: &'a mut [Turned<u8>; K],
    /// t0 in units of q / 2^19.
    low: &'a mut [[i16; 256]; K],
    bases: &'a mut [[Bytes; K]; 8],
    floors: &'a mut [u16; 4096],
    w: &'a mut [[u16; 256]; K],
    w1: &'a mut [Bytes; K],
    off: &'a mut [[i16; 256]; K],
}

const Q64: u64 = Q as u64;
/// x / q in 16 bits, for x in 0..q-1.
fn phase(x: i32) -> u16 {
    (((x as u64) << 16) + Q64 / 2).wrapping_div(Q64) as u16
}
/// The position of a phase inside its bucket, in 8 bits.
fn co(v: u16) -> u8 {
    (v.wrapping_add(8) >> 4) as u8
}
/// x 2^19 / q, rounded, for a signed x.
fn fine(x: i32) -> i16 {
    ((((i64::from(x) + i64::from(Q)) as u64 * (1 << 19) + Q64 / 2) / Q64) as i64 - (1 << 19)) as i16
}
/// Coefficient i of a row times X^e, for e in 0..511.
#[inline(always)]
fn turned(a: &[u16; 256], e: usize, i: usize) -> u16 {
    // The top bits of 512 + i - e tell how often the row wrapped round, and each time changes the sign.
    let at = 512 + i - e;
    if at & 256 == 0 {
        a[at & 255]
    } else {
        a[at & 255].wrapping_neg()
    }
}
/// The lesser of u and max(top - u, 0), in each byte.
#[inline(always)]
fn tent(u: u32, top: u32) -> u32 {
    // u less what it exceeds the other by: no byte borrows from the next.
    u - sub_sat(u, sub_sat(top, u))
}

/// What the scores of a row's offsets take from the hidden error.
#[derive(Clone, Copy)]
pub struct Reach {
    coarse: u8,
    fine: u16,
}
fn isqrt(x: u64) -> u64 {
    let mut r = 0;
    for bit in (0..32).rev() {
        let t: u64 = r + (1 << bit);
        if t * t <= x {
            r = t;
        }
    }
    r
}
impl Reach {
    pub fn new(hidden: u32) -> Self {
        let hidden = u64::from(hidden);
        let total = isqrt(hidden * hidden + TAU as u64 * (1 << 26) / 12);
        Self {
            coarse: ((total * 24 / 10 * 4096 + Q64 / 2) / Q64) as u8,
            fine: (hidden * 24 / 10 * (1 << 19) / Q64) as u16,
        }
    }
}

impl<'a> Steer<'a> {
    /// The tables for the seed of A. `low` must then give each row of t0.
    pub fn new(space: &'a mut [u64], rho: &[u8; 32]) -> Self {
        let (first, space) = take(space);
        let (second, space) = take(space);
        let (coarse, space) = take(space);
        let (low, space) = take(space);
        let (bases, space) = take(space);
        let (floors, space) = take(space);
        let (w, space) = take(space);
        let (w1, space) = take(space);
        let (off, _) = take(space);
        let x = Self {
            first,
            second,
            coarse,
            low,
            bases,
            floors,
            w,
            w1,
            off,
        };
        let mut p = [0; 256];
        for l in 0..K {
            for (s, column) in [&mut *x.first, &mut *x.second].into_iter().enumerate() {
                entry(rho, l, s, &mut p);
                for (c, &v) in column[l].iter_mut().zip(&p) {
                    *c = phase(v);
                }
            }
            for (i, &v) in x.first[l].iter().enumerate() {
                let minus = co(v.wrapping_neg());
                (x.coarse[l][i], x.coarse[l][256 + i], x.coarse[l][512 + i]) =
                    (minus, co(v), minus);
            }
        }
        x
    }
    /// Takes row l of t0.
    pub fn low(&mut self, l: usize, t0: &Poly) {
        for (o, &x) in self.low[l].iter_mut().zip(t0) {
            *o = fine(x);
        }
    }
    /// Takes row l of W, in 0..q-1.
    pub fn row(&mut self, l: usize, w: &Poly) {
        for (o, &x) in self.w[l].iter_mut().zip(w) {
            *o = phase(x);
        }
    }

    /// The coarse place of W plus the second column times X^e, turned by half and lifted by cut.
    fn lay_bases(&mut self, cut: u8) {
        for (e, base) in self.bases.iter_mut().enumerate() {
            for l in 0..K {
                for (i, (o, &w)) in base[l].iter_mut().zip(&self.w[l]).enumerate() {
                    *o =
                        (co(w.wrapping_add(turned(&self.second[l], e, i))) ^ 128).wrapping_add(cut);
                }
            }
        }
    }
    /// For two bases and one turn of the column: at most the sums of the tents over all rows.
    #[inline(never)]
    fn tents(
        a: &[Bytes; K],
        b: &[Bytes; K],
        column: &[Turned<u8>; K],
        at: usize,
        top: u32,
    ) -> (u32, u32) {
        let (mut x, mut y) = (0, 0);
        for lane in 0..8 {
            let (mut sa, mut sb) = (0, 0);
            for l in 0..K {
                let turned = &column[l][at..at + 256];
                let rows = a[l]
                    .chunks_exact(32)
                    .zip(b[l].chunks_exact(32))
                    .zip(turned.chunks_exact(32));
                for ((a, b), c) in rows {
                    let c = load(&c[4 * lane..]);
                    sa = add_sat(sa, tent(add(load(&a[4 * lane..]), c), top));
                    sb = add_sat(sb, tent(add(load(&b[4 * lane..]), c), top));
                }
            }
            x += sum(sa);
            y += sum(sb);
        }
        (x, y)
    }
    /// A lower bound on the score of an offset, closer than the floors, over 4 h.
    #[inline(never)]
    fn closer(&self, e: usize, at: usize, lift: u32, cut: u32, h: u8) -> u32 {
        let mut total = 0;
        for lane in 0..16 {
            let mut s = 0;
            for l in 0..K {
                let turned = &self.coarse[l][at..at + 256];
                for (a, c) in self.bases[e][l]
                    .chunks_exact(64)
                    .zip(turned.chunks_exact(64))
                {
                    let u = add(add(load(&a[4 * lane..]), load(&c[4 * lane..])), lift);
                    let x = tent(u, 2 * cut);
                    s = add_sat(add_sat(s, x), sub_sat(x, four(2 * h)));
                }
            }
            total += sum(s);
        }
        total
    }
    /// The score of an offset, or a part of it that has reached best.
    #[inline(never)]
    fn exact(&self, e: usize, at: usize, lift: u32, reach: u32, best: u32) -> u32 {
        let mut s = 0;
        for l in 0..K {
            if s >= best {
                break;
            }
            let turned = &self.coarse[l][at..at + 256];
            for (a, c) in self.bases[e][l].chunks_exact(4).zip(turned.chunks_exact(4)) {
                s += squares(tent(add(add(load(a), load(c)), lift), 2 * reach));
            }
        }
        s
    }
    /// The first offset of least score. The offset of least bound sets a first target, and only an offset whose bound
    /// lies below the target needs its score.
    fn best_offset(&mut self, reach: u8) -> usize {
        let h = reach / 3;
        let cut = reach - h;
        self.lay_bases(cut);
        for two in 0..4 {
            for turn in 0..512 {
                let (x, y) = Self::tents(
                    &self.bases[2 * two],
                    &self.bases[2 * two + 1],
                    self.coarse,
                    start(turn),
                    four(2 * cut),
                );
                self.floors[1024 * two + turn] = x as u16;
                self.floors[1024 * two + 512 + turn] = y as u16;
            }
        }
        let floor = |x: &Self, p: usize| 4 * u32::from(h) * u32::from(x.floors[p]);
        let score = |x: &Self, p: usize, best: u32| {
            let (e, at, fifth) = (p / 512, start(p % 512), reach / 5);
            // The bases are lifted by cut already.
            let near = reach - fifth;
            let bound = 4
                * u32::from(fifth)
                * x.closer(e, at, four(near.wrapping_sub(cut)), four(near), fifth);
            if bound >= best {
                bound
            } else {
                x.exact(e, at, four(h), four(reach), best)
            }
        };
        let mut lowest = 0;
        for p in 0..4096 {
            if self.floors[p] < self.floors[lowest] {
                lowest = p;
            }
        }
        let mut best = score(self, lowest, u32::MAX) + 1;
        let mut kappa = 0;
        for p in 0..4096 {
            if floor(self, p) < best {
                let s = score(self, p, best);
                if s < best {
                    (best, kappa) = (s, p);
                }
            }
        }
        kappa
    }

    /// The buckets of W under the offset, and the places inside them.
    fn cells(&mut self, kappa: usize) {
        for l in 0..K {
            for i in 0..256 {
                let v = self.w[l][i]
                    .wrapping_add(turned(&self.second[l], kappa / 512, i))
                    .wrapping_add(turned(&self.first[l], kappa % 512, i))
                    .wrapping_add(2048);
                self.w1[l][i] = (v / 4096) as u8;
                self.off[l][i] = 8 * ((v % 4096) as i16 - 2048);
            }
        }
    }
    /// The three places nearest an edge.
    fn nearest(&self) -> [usize; 3] {
        let mut near = [usize::MAX; 3];
        for e in 0..3 {
            let mut most = -1;
            for p in 0..256 * K {
                let s = i32::from(self.off[p / 256][p % 256]).abs();
                if s > most && !near[..e].contains(&p) {
                    most = s;
                    near[e] = p;
                }
            }
        }
        near
    }
    /// Moves a place to the next bucket.
    fn flip(&mut self, p: usize) {
        let (l, i) = (p / 256, p % 256);
        let (off, s) = (
            i32::from(self.off[l][i]),
            if self.off[l][i] >= 0 { 1 } else { -1 },
        );
        self.w1[l][i] = ((i32::from(self.w1[l][i]) + s) & 15) as u8;
        self.off[l][i] = (off - 32768 * s) as i16;
    }
    fn commitment_hash(&self, mu: &Digest) -> Digest {
        let mut x = Xof::shake256();
        x.absorb(mu);
        for w in self.w1.iter() {
            let mut b = [0; 128];
            for (b, w) in b.iter_mut().zip(w.chunks_exact(2)) {
                *b = w[0] | w[1] << 4;
            }
            x.absorb(&b);
        }
        x.digest()
    }
    /// The expected trouble with hints under a challenge, or a part of it that has reached best.
    #[inline(never)]
    fn hint_score(&self, c: &Turns, reach: u16, best: i64) -> i64 {
        let mut s = 0i64;
        for l in 0..K {
            if s >= best {
                break;
            }
            let mut x = self.off[l];
            for &from in c.starts() {
                // The slice from this place in (-a, a, -a): the end of one copy, then the start of the next.
                let (copy, at) = (from / 256, usize::from(from % 256));
                let (head, tail) = x.split_at_mut(256 - at);
                let (plus, minus) = if copy == 1 {
                    (head, tail)
                } else {
                    (tail, head)
                };
                let (a, b) = self.low[l].split_at(at);
                let (a, b) = if copy == 1 { (b, a) } else { (a, b) };
                plus.iter_mut()
                    .zip(a)
                    .for_each(|(x, t)| *x = x.wrapping_add(*t));
                minus
                    .iter_mut()
                    .zip(b)
                    .for_each(|(x, t)| *x = x.wrapping_sub(*t));
            }
            let quarter = i64::from(reach / 4);
            for x in x {
                let m = x.unsigned_abs();
                let over = m.saturating_sub(16384);
                let g = i64::from(reach.saturating_sub(over | 16384u16.saturating_sub(m)) >> 2);
                s += if over == 0 {
                    g * g
                } else {
                    2 * quarter * quarter - g * g
                };
            }
        }
        s
    }
    /// The commitment hash of the pick for the message hash and the rows of W: among the first eight subsets of three
    /// moves, the first of least score whose challenge is admissible, if there is one.
    pub fn pick(&mut self, reach: Reach, mu: &Digest) -> Option<Digest> {
        let kappa = self.best_offset(reach.coarse);
        self.cells(kappa);
        let near = self.nearest();
        // A move reads the values before any move, and the three places differ, so a second move has to be undone by
        // the old values.
        let old = near.map(|p| (self.w1[p / 256][p % 256], self.off[p / 256][p % 256]));
        let (mut best, mut pick) = (i64::MAX, None);
        for mask in 0..8 {
            for (e, &p) in near.iter().enumerate() {
                (self.w1[p / 256][p % 256], self.off[p / 256][p % 256]) = old[e];
                if (mask >> e) & 1 == 1 {
                    self.flip(p);
                }
            }
            let ctilde = self.commitment_hash(mu);
            let c = sample_in_ball(&ctilde);
            let turns = Turns::new(&c);
            let score = self.hint_score(&turns, reach.fine, best);
            if score < best && admissible(&c, &turns) {
                best = score;
                pick = Some(ctilde);
            }
        }
        pick
    }
}

/// The filter on challenges: the squares of coefficients 1 to 127 of c conj(c) sum to at most the bound.
fn admissible(c: &[i8; 256], turns: &Turns) -> bool {
    let mut conj = [0i32; 256];
    conj[0] = i32::from(c[0]);
    for i in 1..256 {
        conj[i] = -i32::from(c[256 - i]);
    }
    let mut a = [0; 256];
    turns.times(&conj, &mut a);
    let s: i64 = a[1..128].iter().map(|&x| i64::from(x) * i64::from(x)).sum();
    turns.starts().len() == TAU && s <= FILTER
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_fast_bounds_equal_the_plain_ones() {
        let mut x = 1u64;
        let mut next = || {
            x = x
                .wrapping_mul(6364136223846793005)
                .wrapping_add(1442695040888963407);
            (x >> 56) as u8
        };
        let (mut a, mut b, mut column) = ([[0u8; 256]; K], [[0u8; 256]; K], [[0u8; 768]; K]);
        a.iter_mut()
            .chain(&mut b)
            .flatten()
            .chain(column.iter_mut().flatten())
            .for_each(|x| *x = next());
        for (at, cut) in [(0, 20u8), (77, 1), (512, 60)] {
            let plain = |rows: &[Bytes; K]| {
                let mut sums = [0u8; 32];
                for l in 0..K {
                    for i in 0..256 {
                        let u = rows[l][i].wrapping_add(column[l][at + i]);
                        sums[i % 32] =
                            sums[i % 32].saturating_add(u.min((2 * cut).saturating_sub(u)));
                    }
                }
                sums.iter().map(|&x| u32::from(x)).sum::<u32>()
            };
            assert_eq!(
                Steer::tents(&a, &b, &column, at, four(2 * cut)),
                (plain(&a), plain(&b))
            );
        }
    }
}
