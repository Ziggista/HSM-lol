//! The public data of a key, as the boxes take them in a session.
use mldsa::round::power2round;
use pico2hsm_threshold::params::{IMAGE, K, Q};

/// 256 values of 23 bits.
fn values(b: &[u8]) -> Vec<u32> {
    (0..256)
        .map(|i| {
            (0..23)
                .map(|k| (u32::from(b[(23 * i + k) / 8]) >> ((23 * i + k) % 8) & 1) << k)
                .sum()
        })
        .collect()
}
fn put(values: impl Iterator<Item = u32>, bits: usize, out: &mut Vec<u8>) {
    let (mut acc, mut n) = (0u64, 0);
    for v in values {
        acc |= u64::from(v) << n;
        n += bits;
        while n >= 8 {
            out.push(acc as u8);
            acc >>= 8;
            n -= 8;
        }
    }
}
/// The public key and t0, from the seed of A and the images of all pieces.
pub fn key_and_t0(rho: &[u8], images: &[u8]) -> Vec<u8> {
    let (mut pk, mut low) = (rho.to_vec(), Vec::new());
    for l in 0..K {
        let mut t = [0u32; 256];
        for image in images.chunks_exact(IMAGE) {
            for (t, x) in t.iter_mut().zip(values(&image[736 * l..736 * (l + 1)])) {
                *t = (*t + x) % Q as u32;
            }
        }
        put(t.iter().map(|&t| power2round(t).0), 10, &mut pk);
        put(
            t.iter().map(|&t| (4096 - power2round(t).1) as u32),
            13,
            &mut low,
        );
    }
    pk.extend(low);
    pk
}
