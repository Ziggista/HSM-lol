//! The public tables of a row, from its parameters.
use num_bigint::BigUint;
use pico2hsm_threshold::Row;

/// The thresholds of the rejection test: entry j is about 2^64 exp(-2^j / z). As `trials` in rime's accept.rs.
fn trials(z: u64) -> [u64; 64] {
    let one: BigUint = BigUint::from(1u8) << 256;
    let (mut p, mut u) = (one.clone(), one);
    for step in 0..8u64 {
        let by = BigUint::from(z * (step + 1));
        let (q, rest) = (&u / &by, &u % &by);
        if step % 2 == 0 {
            u = q + u8::from(rest > BigUint::ZERO);
            p -= &u;
        } else {
            u = q;
            p += &u;
        }
    }
    p -= 32u8;
    std::array::from_fn(|_| {
        let top = (&p >> 192u32).to_u64_digits().first().copied().unwrap_or(0);
        p = (&p * &p) >> 256;
        top
    })
}
/// Row b holds bit b of each of the 256 entries of the sampler's alias table.
fn pattern(variance: u64, out: &mut Vec<u8>) {
    let entry = gauss::alias_table(variance, 1);
    for b in 0..104 {
        for eight in entry.chunks(8) {
            out.push(
                eight
                    .iter()
                    .enumerate()
                    .map(|(i, e)| ((e >> b) as u8 & 1) << i)
                    .sum(),
            );
        }
    }
}
/// The bytes of `tables/TofN.bin`.
pub fn of(row: &Row) -> Vec<u8> {
    let (v, d) = (u64::from(row.v), u64::from(row.d()));
    let mut out: Vec<u8> = trials(64 * d * d * v)
        .iter()
        .flat_map(|x| x.to_le_bytes())
        .collect();
    pattern(32 * v, &mut out);
    pattern(v, &mut out);
    out
}
