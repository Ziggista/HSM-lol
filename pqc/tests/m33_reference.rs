//! Prints what the Cortex-M33 run in `m33/` must print too.
use pico2hsm_pqc::mldsa::*;
#[test]
fn reference() {
    let (mut pk, mut sig) = ([0; PK_LEN], [0; SIG_LEN]);
    public_key(&[7; 32], &mut pk).unwrap();
    sign(
        &[7; 32],
        Message::Pure {
            msg: b"pico2hsm",
            ctx: b"",
        },
        &[0; 32],
        &mut sig,
    )
    .unwrap();
    let sum = |b: &[u8]| {
        b.iter().fold(0xcbf2_9ce4_8422_2325u64, |h, x| {
            (h ^ *x as u64).wrapping_mul(0x100_0000_01b3)
        })
    };
    println!("fnv pk={:016x} sig={:016x}", sum(&pk), sum(&sig));
}
