extern crate std;
use super::super::nor::model::Chip;
use super::super::zeroise::{wipe_outside, Job};
use super::*;
use crate::storage::vouched::MEMORY_BYTES;
use pico2hsm_pqc::mldsa::{self, Set::MlDsa87};
use pico2hsm_u5boot::image::{CHIP_H7, CONTEXT, END_PART, FORMAT, MAGIC, SIGNED, VECTORS};
use pico2hsm_u5boot::outside::STAGING;
use sha2::{Digest, Sha384};
use std::{boxed::Box, cell::Cell, vec, vec::Vec};

const LEN: usize = 20_000;

fn public() -> Vec<u8> {
    let mut pk = vec![0; MlDsa87.pk_len()];
    mldsa::public_key(MlDsa87, &[7; 32], &mut pk).unwrap();
    pk
}

fn image(version: u32) -> Vec<u8> {
    let mut v = vec![version as u8; LEN];
    v[..HEADER].fill(0);
    v[..8].copy_from_slice(&MAGIC);
    for (at, w) in [
        (8, FORMAT),
        (12, LEN as u32),
        (16, version),
        (24, VECTORS),
        (28, CHIP_H7),
    ] {
        v[at..at + 4].copy_from_slice(&w.to_le_bytes());
    }
    let (head, end) = v.split_at_mut(LEN - END_PART);
    let hash = Sha384::digest(&head[HEADER..]);
    head[32..80].copy_from_slice(&hash);
    end.fill(0);
    let (pk, rest) = end.split_at_mut(MlDsa87.pk_len());
    pk.copy_from_slice(&public());
    let message = mldsa::Message::Pure {
        msg: &head[..SIGNED],
        ctx: CONTEXT,
    };
    let sig = &mut rest[..MlDsa87.sig_len()];
    mldsa::sign(MlDsa87, &[7; 32], message, &[0; 32], sig).unwrap();
    v
}

type Flash = Shared<Nor<Chip>>;

/// A flash with as much of it as is used, with `img` installed.
fn flash(img: &[u8]) -> Flash {
    let mut c = Chip::new(STAGING as usize * 8192 + (1 << 20));
    c.mem[IMAGE_AT as usize..][..img.len()].copy_from_slice(img);
    Shared(Box::leak(Box::new(share(Nor::new(c)))))
}

fn holds(f: &Flash, img: &[u8]) -> bool {
    f.with(|n| n.0.mem[IMAGE_AT as usize..][..img.len()] == *img)
}

fn wait(f: &Flash, img: &[u8]) {
    for (i, q) in img.chunks(QUAD).enumerate() {
        let at = STAGING * 8192 + (i * QUAD) as u32;
        assert!(PageFlash::program(f, at, q.try_into().unwrap()));
    }
}

#[test]
fn a_waiting_firmware_goes_onto_all_three() {
    let (old, new) = (image(3), image(4));
    let mut f = [flash(&old), flash(&old), flash(&old)];
    let keys = [Sha384::digest(public()).into()];
    let go = |f: &mut [Flash; 3], running: &[u8], locked| {
        let [x, a, b] = f;
        install((x, a, b), running, &keys, locked, &mut || {})
    };
    assert_eq!(go(&mut f, &old, false), Outcome::Nothing);
    wait(&f[0], &new);
    assert_eq!(go(&mut f, &old, true), Outcome::Locked);
    assert!(f.iter().all(|f| holds(f, &old)));
    assert_eq!(go(&mut f, &old, false), Outcome::Done([true; 3]));
    assert!(f.iter().all(|f| holds(f, &new)));
    assert_eq!(go(&mut f, &new, false), Outcome::Nothing);
    // Its rest, after the restart.
    wait(&f[0], &new);
    assert_eq!(go(&mut f, &new, false), Outcome::Finished([true; 3]));
    assert!(f.iter().all(|f| f.with(|n| n.0.refused == 0)));
}

#[test]
fn the_daily_check_mends_the_copies_of_the_firmware() {
    let img = image(3);
    let mut f = [flash(&img), flash(&img), flash(&img)];
    let hurt = |f: &Flash, at: usize| f.with(|n| n.0.mem[IMAGE_AT as usize + at] ^= 1);
    let round = |f: &mut [Flash; 3], c: &mut FirmwareCheck, ram: &[u8], locked| {
        let [x, a, b] = f;
        let mut steps = 1;
        while !c.step(&mut [x, a, b], ram, locked) {
            steps += 1;
        }
        assert_eq!(steps, 3 * LEN.div_ceil(SECTOR));
    };
    let mut c = FirmwareCheck::NEW;
    hurt(&f[0], 5_000);
    hurt(&f[2], 19_999);
    round(&mut f, &mut c, &img, true);
    assert_eq!(c.bad, [false, false, true]);
    assert!(holds(&f[0], &img) && !holds(&f[2], &img));
    round(&mut f, &mut c, &img, false);
    assert_eq!(c.bad, [false; 3]);
    assert!(holds(&f[2], &img));
    // The running copy itself is damaged: nothing is written.
    let mut ram = img.clone();
    ram[9_000] ^= 1;
    round(&mut f, &mut c, &ram, false);
    assert_eq!(c.bad, [true; 3]);
    assert!(f.iter().all(|f| holds(f, &img)));
}

#[test]
fn a_wipe_takes_the_store_and_leaves_the_firmware() {
    let img = image(3);
    let mut f = [flash(&img), flash(&img), flash(&img)];
    let own = |at: usize| {
        let s = (at / SECTOR) as u32;
        OWN_SECTORS
            .iter()
            .any(|&(n, len)| (n..n + len).contains(&s))
    };
    for f in &f {
        f.with(|n| {
            for at in (0..MEMORY_BYTES as usize)
                .step_by(1 << 11)
                .filter(|&a| own(a))
            {
                n.0.mem[at] = 0;
            }
        });
    }
    // One memory doesn't answer: the others go all the same, and the
    // secure chip went first.
    f[1].with(|n| n.0.dead = true);
    let job = Job { secure_chip: true };
    let go = |f: &mut [Flash; 3], chip: bool| {
        let looks = Cell::new(0);
        let [x, a, b] = f;
        wipe_outside(
            job,
            [x, a, b],
            &mut || {
                assert_eq!(looks.get(), 1, "before any memory");
                chip
            },
            &mut || true,
            &mut |_| looks.set(looks.get() + 1),
        )
    };
    let r = go(&mut f, true);
    assert!(r.internal && !r.complete());
    assert_eq!(r.backups, [Wiped::NoAnswer, Wiped::Yes]);
    f[1].with(|n| n.0.dead = false);
    assert!(!go(&mut f, false).complete());
    assert!(go(&mut f, true).complete());
    for f in &f {
        assert!(holds(f, &img));
        f.with(|n| assert!((0..MEMORY_BYTES as usize).all(|a| !own(a) || n.0.mem[a] == 0xFF)));
    }
}
