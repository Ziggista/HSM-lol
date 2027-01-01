//! The key check: bounds on |c s|^2 over all admissible challenges c, and on its moment generating function over
//! random ones. About one new key in a hundred fails it, and the boxes then make another. No branch or address follows
//! the share, and only the result shows.
//!
//! From `rime` of crypto-notes (MIT or CC0-1.0). The normalised terms carry 40 fractional bits, and the values of the
//! recursion 30.
use crate::params::{Row, CAP, L, SPREAD, TAU};
use crate::share::Short;
use core::hint::black_box;
use zeroize::Zeroizing;

const ONE: i64 = 1 << 30;
const LIMIT: i64 = 1 << 27;
/// The cut at step k, for k = 2..60, in units of the root mean square over 256.
const CUT: [i64; 59] = [
    738, 681, 645, 619, 597, 580, 564, 551, 539, 528, 518, 508, 500, 491, 484, 476, 469, 463, 457,
    451, 445, 439, 434, 429, 424, 419, 414, 409, 405, 401, 396, 392, 388, 384, 380, 377, 373, 369,
    366, 362, 359, 356, 352, 349, 346, 343, 340, 337, 334, 331, 328, 325, 322, 320, 317, 314, 312,
    309, 306,
];

fn positive(x: i64) -> i64 {
    x & !black_box(x >> 63)
}
fn magnitude(x: i64) -> i64 {
    let s = black_box(x >> 63);
    (x ^ s).wrapping_sub(s)
}
/// min(x, y), for values of size below 2^62.
fn least(x: i64, y: i64) -> i64 {
    y + ((x - y) & black_box((x - y) >> 63))
}
fn clamp(x: i64, top: i64) -> i64 {
    -least(-least(x, top), top)
}
/// The largest integer whose square is at most x, for x below 2^63.
fn isqrt(mut x: u64) -> u64 {
    let mut r = 0u64;
    for step in 0..32u32 {
        let bit = 1u64 << (62 - 2 * step);
        let t = r + bit;
        let take = black_box(0u64.wrapping_sub((x.wrapping_sub(t) >> 63) ^ 1));
        x = x.wrapping_sub(t & take);
        r = (r >> 1) + (bit & take);
    }
    r
}

/// At least 2 (cosh u - 1) / u^2, for 0 <= u <= 8.
fn psi(u: i64) -> i128 {
    let one = i128::from(ONE);
    let x = ((i128::from(u) * i128::from(u)) >> 30) + 1;
    let mut p = 2 * one;
    for j in (1..25i128).rev() {
        p = one
            + (((((x * p) >> 30) + 1) * ((1 << 40) / ((2 * j + 1) * (2 * j + 2)) + 1)) >> 40)
            + 1;
    }
    p
}
/// Coefficient j of p conj(p), from the coefficients of p followed by their negatives.
fn correlation(ext: &[i32; 512], j: usize) -> i64 {
    let mut s = 0i64;
    for (a, b) in ext[..256].iter().zip(&ext[j..j + 256]) {
        s = s.wrapping_add(i64::from(*a) * i64::from(*b));
    }
    s
}
/// Lays the sum over m of v[m] (X^m - X^(256 - m)) for a clamped to LIMIT, and its negative into ext. The result is
/// negative if some entry of a passes LIMIT.
fn mirror(a: &[i64; 128], ext: &mut [i32; 512]) -> i64 {
    let mut out = 0i64;
    for m in 1..128 {
        out |= LIMIT - magnitude(a[m]);
        let v = clamp(a[m], LIMIT) as i32;
        ext[m] = v;
        ext[256 - m] = -v;
        ext[256 + m] = -v;
        ext[512 - m] = v;
    }
    out
}
/// The recursion on a[1..127], for k = tau down to 2: the bound on the logarithm of the moment generating function,
/// and a word that is negative if a test fails.
fn log_mgf(a: &mut [i64; 128]) -> (i64, i64) {
    let mut ext = Zeroizing::new([0i32; 512]);
    let (mut bound, mut out) = (0i64, 0i64);
    for k in (2..TAU + 1).rev() {
        out |= mirror(a, &mut ext);
        let energy = correlation(&ext, 0);
        // floor(energy / 255) as a product, since a division may take a time that follows it.
        let mean = ((u128::from(energy as u64) * 0x8080_8080_8080_8081) >> 71) as u64;
        let cut = (2 * isqrt(mean) as i64 * CUT[k - 2]) >> 8;
        let excess: i64 = ext[1..128]
            .iter()
            .map(|&v| positive(2 * magnitude(i64::from(v)) - cut))
            .sum();
        let u = (k as i64 - 1) * cut + 2 * excess;
        let sc = ((2 * psi(least(u, 8 * ONE)) * ((1 << 40) / (257 - k as i128) + 1)) >> 40) + 1;
        for m in 1..128 {
            a[m] = i64::from(ext[m]) + ((sc * i128::from(correlation(&ext, m))) >> 60) as i64;
        }
        bound += (k as i64 - 1) * (((sc * i128::from(energy)) >> 60) as i64 + 1);
        out |= 8 * ONE - u;
    }
    (bound, out)
}

/// Whether a scaled share passes the key check of its row.
#[inline(never)]
pub fn passes(row: &Row, share: &Short) -> bool {
    let mut g = Zeroizing::new([0i64; 128]);
    let mut out = 0i64;
    let mut ext = Zeroizing::new([0i32; 512]);
    let top = 1i64 << row.nb;
    for (l, p) in share.iter().enumerate() {
        for (i, &x) in p.iter().enumerate() {
            let x = i64::from(x);
            out |= (x + top) | (top - 1 - x);
            let v = clamp(x, top) as i32;
            ext[i] = v;
            ext[256 + i] = -v;
        }
        for (m, g) in g.iter_mut().enumerate() {
            *g += if l < L { 1 } else { 2 } * correlation(&ext, m);
        }
    }
    let unit = (1i128 << 88) / i128::from(row.nom);
    for g in g.iter_mut() {
        *g = ((i128::from(*g) * unit) >> 48) as i64;
    }
    let mean = ((TAU as i64 * g[0]) >> 10) + 1;
    let room = i128::from(CAP * ONE - mean);
    let mut spread = 0i128;
    for g in &mut g[1..] {
        spread += i128::from(*g) * i128::from(*g);
        *g = (row.tilt * *g) >> 10;
    }
    let (bound, more) = log_mgf(&mut g);
    black_box(
        ((out | more) >= 0)
            & (row.off + row.tilt * mean + bound <= 0)
            & ((2 * SPREAD * spread) >> 20 < room * room),
    )
}
