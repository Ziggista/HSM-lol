//! A constant-time sampler of vectors that are close to discrete Gaussians, on 64 random strings at once. Bit i of each
//! word belongs to string i, and four lanes run side by side, so no branch or address depends on the strings.
//!
//! From the `gauss` crate of crypto-notes (MIT or CC0-1.0). It gives the same values. Here the random blocks go straight
//! into their places in the caller's memory, and the public tables come from flash.
use crate::params::{K, L, PATTERN};
use crate::ring::Poly;
use core::hint::black_box;
use zeroize::Zeroize;

type Four = [u64; 4];
type Number = [Four; 24];
const ZERO: Four = [0; 4];
const ONES: Four = [u64::MAX; 4];
const LANES: usize = 4 * (L + K);
/// The blocks of a string, and the strings.
const PER: usize = LANES / 8;
const STRINGS: usize = 64;
const PLANES: usize = 64 * 17 * PER;
const ENTRY_BITS: usize = 104;
const LEVELS: usize = 12;

/// sets[k][s] says whether the index is 4 k + c for a bit c of s. The 32 KB come from the caller, so that the stack needs
/// less.
pub type Sets = [[Four; 16]; 64];

/// The working memory of a draw.
struct Bench<'a> {
    /// Bit i of planes[p] is bit p of string i.
    planes: &'a mut [u64; PLANES],
    sets: &'a mut Sets,
    /// The bits of the entry at the index.
    entry: &'a mut [Four; ENTRY_BITS],
}
impl Zeroize for Bench<'_> {
    fn zeroize(&mut self) {
        self.planes.zeroize();
        self.sets.as_flattened_mut().as_flattened_mut().zeroize();
        self.entry.as_flattened_mut().zeroize();
    }
}

/// The table and the ladder of one variance.
struct Width {
    levels: usize,
    ladder: [u8; LEVELS],
    bits: usize,
    /// 2^23 less half the largest sum of the ladder's bits.
    offset: u32,
    /// Bit c of nibble k of row b is bit b of entry 4 k + c.
    pattern: &'static [u8],
}
impl Width {
    fn new(variance: u64, pattern: &'static [u8]) -> Self {
        /// THETA[m - 4] is the least variance, divided by 4^l + 2, at which level l takes m bits.
        const THETA: [u64; 11] = [
            26_000_000, 750_000, 75_000, 15_500, 5_200, 1_950, 920, 600, 360, 260, 0,
        ];
        let (mut ladder, mut levels, mut top) = ([0; LEVELS], 0, 496);
        while variance > top {
            let step = (1 << (2 * levels)) + 2;
            let k = THETA
                .iter()
                .position(|t| variance >= t * step)
                .unwrap_or(THETA.len() - 1);
            ladder[levels] = 4 + k as u8;
            top *= 4;
            levels += 1;
        }
        ladder[0] += ladder[0] % 2;
        let bits = ladder.iter().map(|&m| usize::from(m)).sum();
        let most: u32 = ladder
            .iter()
            .enumerate()
            .map(|(l, &m)| u32::from(m) << l)
            .sum();
        Self {
            levels,
            ladder,
            bits,
            offset: (1 << 23) - most / 2,
            pattern,
        }
    }
}

#[inline(always)]
fn zip(a: Four, b: Four, f: impl Fn(u64, u64) -> u64) -> Four {
    [f(a[0], b[0]), f(a[1], b[1]), f(a[2], b[2]), f(a[3], b[3])]
}
#[inline(always)]
fn xor(a: Four, b: Four) -> Four {
    zip(a, b, |a, b| a ^ b)
}
#[inline(always)]
fn and(a: Four, b: Four) -> Four {
    zip(a, b, |a, b| a & b)
}
#[inline(always)]
fn or(a: Four, b: Four) -> Four {
    zip(a, b, |a, b| a | b)
}
#[inline(always)]
fn not(a: Four) -> Four {
    [!a[0], !a[1], !a[2], !a[3]]
}

#[inline(always)]
fn exchange(a: &mut [u64], j: usize, mask: u64) {
    for q in 0..32 {
        let k = q + q / j * j;
        let t = ((a[k] >> j) ^ a[k + j]) & mask;
        a[k] ^= t << j;
        a[k + j] ^= t;
    }
}
/// Bit j of a[i] becomes bit i of a[j], for 64 words.
#[inline(never)]
fn transpose(a: &mut [u64]) {
    exchange(a, 32, 0x0000_0000_ffff_ffff);
    exchange(a, 16, 0x0000_ffff_0000_ffff);
    exchange(a, 8, 0x00ff_00ff_00ff_00ff);
    exchange(a, 4, 0x0f0f_0f0f_0f0f_0f0f);
    exchange(a, 2, 0x3333_3333_3333_3333);
    exchange(a, 1, 0x5555_5555_5555_5555);
}

/// Whether u < v on one more bit, given whether it held on the bits below.
#[inline(always)]
fn borrow(u: Four, v: Four, below: Four) -> Four {
    or(and(not(u), v), and(not(xor(u, v)), below))
}
/// y += x, mod 2^24.
fn add(y: &mut Number, x: &Number) {
    let mut carry = ZERO;
    for b in 0..24 {
        let (p, q) = (y[b], x[b]);
        let s = xor(p, q);
        y[b] = xor(s, carry);
        carry = or(and(p, q), and(s, carry));
    }
}

impl Bench<'_> {
    /// The planes p, p + step, p + 2 step and p + 3 step.
    #[inline(always)]
    fn read(&self, p: usize, step: usize) -> Four {
        let x = &self.planes[p..p + 3 * step + 1];
        [x[0], x[step], x[2 * step], x[3 * step]]
    }
    /// Lays the blocks that `block` gives into the planes.
    fn lay(&mut self, mut block: impl FnMut(u32, &mut [u8])) {
        let mut b = [0; 136];
        for i in 0..STRINGS {
            for m in 0..PER {
                block((PER * i + m) as u32, &mut b);
                for (w, x) in b.chunks_exact(8).enumerate() {
                    let mut word = [0; 8];
                    word.copy_from_slice(x);
                    self.planes[64 * (17 * m + w) + i] = u64::from_le_bytes(word);
                }
            }
        }
        b.zeroize();
        for a in self.planes.chunks_exact_mut(64) {
            transpose(a);
        }
    }
    /// Sets the sets from the index of the lanes g to g + 3.
    #[inline(never)]
    fn find(&mut self, g: usize) {
        // The last 256 places first say which value the index has, in order.
        let index: [Four; 8] = core::array::from_fn(|t| self.read(LANES * t + g, 1));
        let all = self.sets.as_flattened_mut();
        let cells = &mut all[1024 - 256..];
        cells[0] = ONES;
        for (t, x) in index.into_iter().enumerate() {
            for c in 0..1 << t {
                cells[c + (1 << t)] = and(cells[c], x);
                cells[c] = and(cells[c], not(x));
            }
        }
        // A set is written from place 16 k on, and its cells are read from place 768 + 4 k on, which it never passes
        // before they are read.
        for k in 0..64 {
            let c: [Four; 4] = core::array::from_fn(|b| all[768 + 4 * k + b]);
            let s = &mut all[16 * k..16 * k + 16];
            s[0] = ZERO;
            for (b, c) in c.into_iter().enumerate() {
                for m in 0..1 << b {
                    s[m + (1 << b)] = or(s[m], c);
                }
            }
        }
    }
    /// The entry at the index. The places that it reads follow from the public table alone.
    #[inline(never)]
    fn look_up(&mut self, pattern: &[u8]) {
        for (e, row) in self.entry.iter_mut().zip(pattern.chunks_exact(32)) {
            let mut x = ZERO;
            for (two, r) in self.sets.chunks_exact(2).zip(row) {
                x = xor(
                    x,
                    xor(two[0][usize::from(r % 16)], two[1][usize::from(r / 16)]),
                );
            }
            *e = x;
        }
    }
    /// Whether the number of each lane is below its threshold, and whether it ties on the high 36 bits. Its low bits are
    /// the sum of a shared word and of two pools, which the lanes read from different places.
    #[inline(never)]
    fn compare(&self, g: usize) -> (Four, Four) {
        let mut below = ZERO;
        for t in 0..60 {
            let pools = xor(
                self.read(45 * LANES + 60 + g + t, 1),
                self.read(46 * LANES + 119 + 2 * g + t, 2),
            );
            let shared = self.planes[45 * LANES + t];
            below = borrow(xor([shared; 4], pools), self.entry[t], below);
        }
        let mut tie = ONES;
        for t in 0..36 {
            let (u, v) = (self.read(LANES * (9 + t) + g, 1), self.entry[60 + t]);
            below = borrow(u, v, below);
            tie = and(tie, not(xor(u, v)));
        }
        (below, tie)
    }
    /// Adds 2^l times the sum of the bits of each level l, which lie from plane p on, step apart.
    #[inline(never)]
    fn climb(&self, w: &Width, mut p: usize, step: usize, y: &mut Number) {
        for l in 0..w.levels {
            let mut x = [ZERO; 24];
            for _ in 0..w.ladder[l] {
                let mut carry = self.read(p, 1);
                for n in &mut x[l..l + 4] {
                    let next = and(*n, carry);
                    *n = xor(*n, carry);
                    carry = next;
                }
                p += step;
            }
            add(y, &x);
            x.zeroize();
        }
    }
    /// The values of the lanes g to g + 3, and whether each ties.
    #[inline(never)]
    fn lanes(&mut self, w: &Width, g: usize, p: usize, step: usize, out: &mut Poly) -> Four {
        self.find(g);
        self.look_up(w.pattern);
        let (below, tie) = self.compare(g);
        let sign = self.read(8 * LANES + g, 1);
        let (mut y, mut x) = ([ZERO; 24], [ZERO; 24]);
        for b in 0..8 {
            let index = self.read(LANES * b + g, 1);
            let size = xor(index, and(not(below), xor(index, self.entry[96 + b])));
            y[w.levels + b] = xor(size, sign);
        }
        for z in &mut y[w.levels + 8..] {
            *z = sign;
        }
        // Flipping the bits and adding 2^levels negates the size.
        x[w.levels] = sign;
        self.climb(w, p, step, &mut x);
        add(&mut y, &x);
        for (b, z) in x.iter_mut().enumerate() {
            *z = if (w.offset >> b) & 1 == 1 { ONES } else { ZERO };
        }
        add(&mut y, &x);
        let mut a = [0u64; 64];
        for (l, out) in out.chunks_exact_mut(64).enumerate() {
            for b in 0..64 {
                a[b] = if b < 24 { y[b][l] } else { 0 };
            }
            transpose(&mut a);
            for (o, a) in out.iter_mut().zip(&a) {
                *o = (*a as i32).wrapping_sub(1 << 23);
            }
        }
        a.zeroize();
        x.zeroize();
        y.zeroize();
        tie
    }
}

/// Draws both parts of a nonce of variances 32 v and v from the blocks that `block` gives by number, and says whether
/// the draw is good. A draw fails, with negligible chance, if four values of one string tie with their thresholds, and
/// its output is then zero. It takes 64 KB of the stack, and leaves no copy of a secret there or in the sets.
#[inline(never)]
pub fn sample(
    v: u32,
    patterns: &'static [u8],
    sets: &mut Sets,
    block: impl FnMut(u32, &mut [u8]),
    one: &mut [Poly; L],
    two: &mut [Poly; K],
) -> bool {
    let (w1, w2) = (
        Width::new(32 * u64::from(v), &patterns[..PATTERN]),
        Width::new(u64::from(v), &patterns[PATTERN..]),
    );
    let (mut planes, mut entry) = ([0; PLANES], [ZERO; ENTRY_BITS]);
    let mut bench = Bench {
        planes: &mut planes,
        sets,
        entry: &mut entry,
    };
    bench.lay(block);
    let first = 48 * LANES + 177;
    let second = first + 4 * L * w1.bits;
    // The count of ties of each string: two bits, and whether it has reached four.
    let (mut low, mut high, mut four) = (0u64, 0u64, 0u64);
    let polys = one
        .iter_mut()
        .enumerate()
        .map(|(k, p)| (&w1, 4 * k, first + 4 * k, 4 * L, p));
    let more = two
        .iter_mut()
        .enumerate()
        .map(|(k, p)| (&w2, 4 * (L + k), second + 4 * k, 4 * K, p));
    for (w, g, p, step, out) in polys.chain(more) {
        for tie in bench.lanes(w, g, p, step, out) {
            let carry = low & tie;
            low ^= tie;
            four |= high & carry;
            high ^= carry;
        }
    }
    bench.zeroize();
    let good = black_box(four == 0);
    let keep = black_box(i32::from(good).wrapping_neg());
    for p in one.iter_mut().chain(two.iter_mut()) {
        for x in p.iter_mut() {
            *x &= keep;
        }
    }
    good
}
