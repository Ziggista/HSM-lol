//! Arithmetic in Z_q and `Z_q[X]/(X^256 + 1)`, and the matrix A, one entry at a time.
//!
//! From the `mldsa` and `rime` crates of crypto-notes (MIT or CC0-1.0). Nothing here branches on, divides by or
//! indexes by a coefficient, apart from ExpandA and SampleInBall on public seeds.
use crate::keccak::Xof;
use crate::params::{L, TAU};
use core::hint::black_box;
use zeroize::Zeroize;

const Q: u32 = crate::params::Q as u32;
/// 256 integer coefficients, or a transform with values in 0..q-1.
pub type Poly = [i32; 256];

/// 1753 to the power BitRev8(i), mod q (Appendix B, which prints 0 for the unused entry 0).
const ZETAS: [u32; 256] = [
    1, 4808194, 3765607, 3761513, 5178923, 5496691, 5234739, 5178987, 7778734, 3542485, 2682288,
    2129892, 3764867, 7375178, 557458, 7159240, 5010068, 4317364, 2663378, 6705802, 4855975,
    7946292, 676590, 7044481, 5152541, 1714295, 2453983, 1460718, 7737789, 4795319, 2815639,
    2283733, 3602218, 3182878, 2740543, 4793971, 5269599, 2101410, 3704823, 1159875, 394148,
    928749, 1095468, 4874037, 2071829, 4361428, 3241972, 2156050, 3415069, 1759347, 7562881,
    4805951, 3756790, 6444618, 6663429, 4430364, 5483103, 3192354, 556856, 3870317, 2917338,
    1853806, 3345963, 1858416, 3073009, 1277625, 5744944, 3852015, 4183372, 5157610, 5258977,
    8106357, 2508980, 2028118, 1937570, 4564692, 2811291, 5396636, 7270901, 4158088, 1528066,
    482649, 1148858, 5418153, 7814814, 169688, 2462444, 5046034, 4213992, 4892034, 1987814,
    5183169, 1736313, 235407, 5130263, 3258457, 5801164, 1787943, 5989328, 6125690, 3482206,
    4197502, 7080401, 6018354, 7062739, 2461387, 3035980, 621164, 3901472, 7153756, 2925816,
    3374250, 1356448, 5604662, 2683270, 5601629, 4912752, 2312838, 7727142, 7921254, 348812,
    8052569, 1011223, 6026202, 4561790, 6458164, 6143691, 1744507, 1753, 6444997, 5720892, 6924527,
    2660408, 6600190, 8321269, 2772600, 1182243, 87208, 636927, 4415111, 4423672, 6084020, 5095502,
    4663471, 8352605, 822541, 1009365, 5926272, 6400920, 1596822, 4423473, 4620952, 6695264,
    4969849, 2678278, 4611469, 4829411, 635956, 8129971, 5925040, 4234153, 6607829, 2192938,
    6653329, 2387513, 4768667, 8111961, 5199961, 3747250, 2296099, 1239911, 4541938, 3195676,
    2642980, 1254190, 8368000, 2998219, 141835, 8291116, 2513018, 7025525, 613238, 7070156,
    6161950, 7921677, 6458423, 4040196, 4908348, 2039144, 6500539, 7561656, 6201452, 6757063,
    2105286, 6006015, 6346610, 586241, 7200804, 527981, 5637006, 6903432, 1994046, 2491325,
    6987258, 507927, 7192532, 7655613, 6545891, 5346675, 8041997, 2647994, 3009748, 5767564,
    4148469, 749577, 4357667, 3980599, 2569011, 6764887, 1723229, 1665318, 2028038, 1163598,
    5011144, 3994671, 8368538, 7009900, 3020393, 3363542, 214880, 545376, 7609976, 3105558,
    7277073, 508145, 7826699, 860144, 3430436, 140244, 6866265, 6195333, 3123762, 2358373, 6187330,
    5365997, 6663603, 2926054, 7987710, 8077412, 3531229, 4405932, 4606686, 1900052, 7598542,
    1054478, 7648983,
];

#[inline(always)]
fn sign_mask(x: u32) -> u32 {
    black_box(0u32.wrapping_sub(x >> 31))
}
/// x mod q, for x below 2q.
#[inline(always)]
fn reduce_once(x: u32) -> u32 {
    let d = x.wrapping_sub(Q);
    d.wrapping_add(Q & sign_mask(d))
}
/// x mod q, for x below 2^52.
#[inline(always)]
pub fn reduce(x: u64) -> u32 {
    let t = (x >> 22).wrapping_mul(8_396_807) >> 24;
    reduce_once(x.wrapping_sub(t.wrapping_mul(u64::from(Q))) as u32)
}
/// a mod q in 0..q-1, for a of size below 2^50.
#[inline(always)]
pub fn freeze64(a: i64) -> i32 {
    reduce(a.wrapping_add(i64::from(Q) << 28) as u64) as i32
}
/// a mod q in 0..q-1, for any a.
#[inline(always)]
pub fn freeze(a: i32) -> i32 {
    let t = (a >> 1).wrapping_add(1 << 21) >> 22;
    let r = a.wrapping_sub(t.wrapping_mul(Q as i32));
    r.wrapping_add((r >> 31) & Q as i32)
}
#[inline(always)]
fn add(a: u32, b: u32) -> u32 {
    reduce_once(a.wrapping_add(b))
}
#[inline(always)]
fn sub(a: u32, b: u32) -> u32 {
    let d = a.wrapping_sub(b);
    d.wrapping_add(Q & sign_mask(d))
}
#[inline(always)]
fn mul(a: u32, b: u32) -> u32 {
    reduce(u64::from(a) * u64::from(b))
}

/// The transform of any integer polynomial, in place, with values in 0..q-1.
#[inline(never)]
pub fn ntt(p: &mut Poly) {
    for x in p.iter_mut() {
        *x = freeze(*x);
    }
    let a: &mut [u32; 256] = bytemuck::cast_mut(p);
    let mut len = 128;
    let mut k = 1;
    while len > 0 {
        for pair in a.chunks_exact_mut(2 * len) {
            let z = ZETAS[k];
            k += 1;
            let (low, high) = pair.split_at_mut(len);
            for (x, y) in low.iter_mut().zip(high) {
                let t = mul(z, *y);
                *y = sub(*x, t);
                *x = add(*x, t);
            }
        }
        len /= 2;
    }
}
/// The inverse of the transform, in place, for values in 0..q-1.
#[inline(never)]
pub fn intt(p: &mut Poly) {
    let a: &mut [u32; 256] = bytemuck::cast_mut(p);
    let mut len = 1;
    let mut k = 256;
    while len < 256 {
        for pair in a.chunks_exact_mut(2 * len) {
            k -= 1;
            let z = Q - ZETAS[k];
            let (low, high) = pair.split_at_mut(len);
            for (x, y) in low.iter_mut().zip(high) {
                let (u, v) = (*x, *y);
                *x = add(u, v);
                *y = mul(z, sub(u, v));
            }
        }
        len *= 2;
    }
    for x in a.iter_mut() {
        *x = mul(8_347_681, *x);
    }
}

/// The stream of an entry of ExpandA, in the transform domain: f takes each coefficient with its place.
fn entry_with(rho: &[u8; 32], r: usize, s: usize, mut f: impl FnMut(usize, u32)) {
    let mut x = Xof::shake128();
    x.absorb(rho);
    x.absorb(&[s as u8, r as u8]);
    let mut stream = x.finish();
    let (mut block, mut j) = ([0u8; 168], 0);
    // Eight blocks run out with a chance under 2^-200.
    for _ in 0..8 {
        if j == 256 {
            break;
        }
        stream.squeeze(&mut block);
        for b in block.chunks_exact(3) {
            let v = u32::from_le_bytes([b[0], b[1], b[2] & 127, 0]);
            if v < Q && j < 256 {
                f(j, v);
                j += 1;
            }
        }
    }
}
/// The entry of A in row r and column s, out of the transform.
pub fn entry(rho: &[u8; 32], r: usize, s: usize, out: &mut Poly) {
    *out = [0; 256];
    entry_with(rho, r, s, |j, v| out[j] = v as i32);
    intt(out);
}
/// Row r of A v mod q, for the transforms hat of v.
#[inline(never)]
pub fn row_times(rho: &[u8; 32], r: usize, hat: &[Poly; L], out: &mut Poly) {
    let mut sum = [0u64; 256];
    for (s, v) in hat.iter().enumerate() {
        entry_with(rho, r, s, |j, a| {
            sum[j] = sum[j].wrapping_add(u64::from(a).wrapping_mul(v[j] as u64));
        });
    }
    for (o, x) in out.iter_mut().zip(&sum) {
        *o = reduce(*x) as i32;
    }
    sum.zeroize();
    intt(out);
}
/// Row r of the image A x1 + x2 mod q, for the transforms hat of x1 and row r of x2.
pub fn image_row(rho: &[u8; 32], r: usize, hat: &[Poly; L], two: &Poly, out: &mut Poly) {
    row_times(rho, r, hat, out);
    for (w, x) in out.iter_mut().zip(two) {
        *w = freeze(w.wrapping_add(*x));
    }
}

/// SampleInBall on 256 bytes of a public seed. Where the places run out, which has a chance under 2^-200, c has fewer
/// than tau terms, and the filter of steering refuses it.
pub fn sample_in_ball(seed: &[u8; 64]) -> [i8; 256] {
    let mut x = Xof::shake256();
    x.absorb(seed);
    let bytes: [u8; 256] = x.digest();
    let mut c = [0i8; 256];
    let (mut i, mut n) = (256 - TAU, 0);
    for &b in &bytes[8..] {
        let j = usize::from(b);
        if i < 256 && j <= i {
            c[i] = c[j];
            c[j] = 1 - 2 * ((bytes[n / 8] >> (n % 8)) & 1) as i8;
            i += 1;
            n += 1;
        }
    }
    c
}

/// Where the product of a with X^e starts in the layout (-a, a, -a), for e in 0..511.
pub fn start(e: usize) -> usize {
    if e < 256 {
        256 - e
    } else {
        768 - e
    }
}
/// A public polynomial with coefficients -1, 0 and 1, as the starts of its terms.
pub struct Turns {
    starts: [u16; 256],
    count: usize,
}
impl Turns {
    pub fn new(c: &[i8; 256]) -> Self {
        let mut t = Self {
            starts: [0; 256],
            count: 0,
        };
        for (j, &x) in c.iter().enumerate() {
            if x != 0 {
                t.starts[t.count] = start(if x < 0 { j + 256 } else { j }) as u16;
                t.count += 1;
            }
        }
        t
    }
    pub fn starts(&self) -> &[u16] {
        &self.starts[..self.count]
    }
    /// The product with p over the integers.
    #[inline(never)]
    pub fn times(&self, p: &Poly, out: &mut Poly) {
        let mut ext = [0i32; 768];
        for i in 0..256 {
            ext[i] = p[i].wrapping_neg();
            ext[256 + i] = p[i];
            ext[512 + i] = p[i].wrapping_neg();
        }
        *out = [0; 256];
        for &s in self.starts() {
            for (o, x) in out
                .iter_mut()
                .zip(&ext[usize::from(s)..usize::from(s) + 256])
            {
                *o = o.wrapping_add(*x);
            }
        }
        ext.zeroize();
    }
}

/// Packs 256 values of bits bits, for bits up to 25, into 32 bits bytes.
pub fn pack(p: &Poly, bits: u32, out: &mut [u8]) {
    let (mut acc, mut n, mut at) = (0u64, 0, 0);
    for &x in p {
        acc |= (x as u64 & ((1 << bits) - 1)) << n;
        n += bits;
        if n >= 32 {
            out[at..at + 4].copy_from_slice(&(acc as u32).to_le_bytes());
            at += 4;
            acc >>= 32;
            n -= 32;
        }
    }
}
pub fn unpack(b: &[u8], bits: u32, out: &mut Poly) {
    let (mut acc, mut n, mut at) = (0u64, 0, 0);
    for x in out.iter_mut() {
        if n < bits {
            acc |= u64::from(u32::from_le_bytes([b[at], b[at + 1], b[at + 2], b[at + 3]])) << n;
            at += 4;
            n += 32;
        }
        *x = (acc & ((1 << bits) - 1)) as i32;
        acc >>= bits;
        n -= bits;
    }
}
