//! Prints what the Cortex-M33 run in `m33/` must print too.
use pico2hsm_pqc::{mldsa, mlkem};

fn sum(b: &[u8]) -> u64 {
    b.iter().fold(0xcbf2_9ce4_8422_2325u64, |h, x| {
        (h ^ *x as u64).wrapping_mul(0x100_0000_01b3)
    })
}

#[test]
fn reference() {
    let msg = mldsa::Message::Pure {
        msg: b"pico2hsm",
        ctx: b"",
    };
    for s in mldsa::Set::ALL {
        let (mut pk, mut sig) = (vec![0; s.pk_len()], vec![0; s.sig_len()]);
        mldsa::public_key(s, &[7; 32], &mut pk).unwrap();
        mldsa::sign(s, &[7; 32], msg, &[0; 32], &mut sig).unwrap();
        println!(
            "{}: fnv pk={:016x} sig={:016x}",
            s.name(),
            sum(&pk),
            sum(&sig)
        );
    }
    for s in mlkem::Set::ALL {
        let (mut ek, mut ct) = (vec![0; s.ek_len()], vec![0; s.ct_len()]);
        mlkem::public_key(s, &[7; 64], &mut ek).unwrap();
        let k = mlkem::encapsulate(s, &ek, &[9; 32], &mut ct).unwrap();
        println!(
            "{}: fnv ek={:016x} ct={:016x} k={:016x}",
            s.name(),
            sum(&ek),
            sum(&ct),
            sum(&k[..])
        );
    }
}
