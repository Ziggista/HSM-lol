//! The loader's decisions, on every start.
//!
//! 1. A complete, signed image waiting in the staging slot, not older than
//!    the lowest accepted version, replaces the installed one.  The staged
//!    copy is only given up once the installed one has been checked, so a
//!    power cut anywhere starts the copy again.
//! 2. The installed image must carry a good signature, match its hash and
//!    not be older than the lowest accepted version.
//! 3. The lowest accepted version is raised to this image's.
//!
//! There is one installed slot, so no way back to the previous image: an
//! image that is signed but doesn't work needs a debug probe (before the
//! device is locked) or leaves the device unusable (after).

use crate::flash::{PageFlash, PAGE, QUAD};
use crate::image::{content_matches, header, pq_signer, Header, Key};
use crate::{map, version};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Refused {
    /// No well-formed, signed, intact image is installed.
    NoImage,
    /// The installed image is older than one that has run here.
    TooOld,
    /// The version log could not be written.
    Flash,
}

/// Header and content of the slot at `page` are good.
///
/// Checked twice, with `pause` (a random delay on the chip) in between: one
/// well-timed glitch must not be enough to start foreign code.
fn good(flash: &dyn PageFlash, page: u32, keys: &[Key], pause: &mut dyn FnMut()) -> Option<Header> {
    let check = || {
        header(flash, page, map::IMAGE_PAGES)
            .filter(|h| pq_signer(flash, page, h).is_some_and(|pq| h.signed_by(keys, &pq)))
            .filter(|h| content_matches(flash, page, h))
    };
    let first = check()?;
    pause();
    let second = core::hint::black_box(check())?;
    (first == second).then_some(second)
}

fn copy(flash: &dyn PageFlash, h: &Header, tick: &mut dyn FnMut()) -> bool {
    let (from, to) = (map::STAGING * PAGE, map::IMAGE * PAGE);
    // Last page first, so that the header, without which nothing starts,
    // goes first and comes back last.
    for page in 0..map::IMAGE_PAGES {
        tick();
        if !flash.erase(map::IMAGE + page) {
            return false;
        }
    }
    let mut at = h.len();
    while at > 0 {
        at -= QUAD as u32;
        if at % PAGE == 0 {
            tick();
        }
        let mut quad = [0u8; QUAD];
        if !flash.read(from + at, &mut quad) {
            return false;
        }
        if quad != [0xFF; QUAD] && !flash.program(to + at, &quad) {
            return false;
        }
    }
    true
}

/// Install what is waiting, check what is installed.  `Ok`: start it.
pub fn start(
    flash: &dyn PageFlash,
    keys: &[Key],
    pause: &mut dyn FnMut(),
    tick: &mut dyn FnMut(),
) -> Result<Header, Refused> {
    let floor = version::floor(flash, map::VERSION);
    let mut waiting = [0u8; QUAD];
    let sound = flash.read(map::STAGING * PAGE, &mut waiting);
    if !sound || waiting != [0xFF; QUAD] {
        let new = good(flash, map::STAGING, keys, pause).filter(|h| h.security_version() >= floor);
        let done = match new {
            Some(new) => {
                header(flash, map::IMAGE, map::IMAGE_PAGES) == Some(new)
                    && content_matches(flash, map::IMAGE, &new)
                    || copy(flash, &new, tick) && content_matches(flash, map::IMAGE, &new)
            }
            // Foreign, damaged or too old: forget it.
            None => true,
        };
        if done {
            // The header alone: without it the rest is nothing.
            flash.erase(map::STAGING);
        }
    }
    tick();
    let image = good(flash, map::IMAGE, keys, pause).ok_or(Refused::NoImage)?;
    // The floor was read before; read it again, also against glitches.
    let again = version::floor(flash, map::VERSION);
    if image.security_version() < floor || image.security_version() < again {
        return Err(Refused::TooOld);
    }
    if !version::raise(flash, map::VERSION, image.security_version()) {
        return Err(Refused::Flash);
    }
    Ok(image)
}

#[cfg(test)]
mod tests {
    extern crate std;
    use super::*;
    use crate::image::{CHIP, CONTEXT, END_PART, FORMAT, HEADER, MAGIC, SIGNED, VECTORS};
    use crate::model::Model;
    use p256::ecdsa::{signature::hazmat::PrehashSigner, Signature, SigningKey};
    use pico2hsm_pqc::mldsa::{self, Set::MlDsa87};
    use sha2::{Digest, Sha256, Sha384};
    use std::vec::Vec;

    struct Signer {
        ec: SigningKey,
        pq: [u8; 32],
    }

    impl Signer {
        fn pq_public(&self) -> Vec<u8> {
            let mut pk = std::vec![0; MlDsa87.pk_len()];
            mldsa::public_key(MlDsa87, &self.pq, &mut pk).unwrap();
            pk
        }

        fn key(&self) -> Key {
            let mut key = [0; 112];
            let point = self.ec.verifying_key().to_sec1_point(false);
            key[..64].copy_from_slice(&point.as_bytes()[1..]);
            key[64..].copy_from_slice(&Sha384::digest(self.pq_public()));
            key
        }
    }

    fn signer(n: u8) -> (Signer, Key) {
        let s = Signer {
            ec: SigningKey::from_slice(&[n; 32]).unwrap(),
            pq: [n; 32],
        };
        let key = s.key();
        (s, key)
    }

    /// `len`: with both signatures.
    fn image(sk: &Signer, version: u32, fill: u8, len: usize) -> Vec<u8> {
        let mut v = std::vec![fill; len];
        v[..HEADER].fill(0);
        v[..8].copy_from_slice(&MAGIC);
        for (at, w) in [
            (8, FORMAT),
            (12, len as u32),
            (16, version),
            (20, 0x20300),
            (24, VECTORS),
            (28, CHIP),
        ] {
            v[at..at + 4].copy_from_slice(&w.to_le_bytes());
        }
        let end = len - END_PART;
        let hash = Sha384::digest(&v[HEADER..end]);
        v[32..80].copy_from_slice(&hash);
        let sig: Signature = sk.ec.sign_prehash(&Sha256::digest(&v[..SIGNED])).unwrap();
        v[128..192].copy_from_slice(&sig.to_bytes());
        let (head, end) = v.split_at_mut(end);
        end.fill(0);
        let message = mldsa::Message::Pure {
            msg: &head[..SIGNED],
            ctx: CONTEXT,
        };
        let (pk, rest) = end.split_at_mut(MlDsa87.pk_len());
        pk.copy_from_slice(&sk.pq_public());
        let sig = &mut rest[..MlDsa87.sig_len()];
        mldsa::sign(MlDsa87, &sk.pq, message, &[0; 32], sig).unwrap();
        v
    }

    fn put(m: &Model, page: u32, img: &[u8]) {
        for p in 0..map::IMAGE_PAGES {
            assert!(m.erase(page + p));
        }
        for (i, q) in img.chunks(QUAD).enumerate() {
            let q: &[u8; QUAD] = q.try_into().unwrap();
            if *q != [0xFF; QUAD] {
                assert!(m.program(page * PAGE + (i * QUAD) as u32, q));
            }
        }
    }

    fn run(m: &Model, keys: &[Key]) -> Result<Header, Refused> {
        start(m, keys, &mut || {}, &mut || {})
    }

    #[test]
    fn a_signed_image_starts_and_anything_else_does_not() {
        let (sk, key) = signer(1);
        let (other, _) = signer(2);
        let m = Model::leak(map::STORE);
        assert_eq!(run(m, &[key]), Err(Refused::NoImage));
        let img = image(&sk, 3, 0xAB, 20_000);
        put(m, map::IMAGE, &img);
        assert_eq!(run(m, &[key]).unwrap().security_version(), 3);
        assert_eq!(run(m, &[]), Err(Refused::NoImage));
        put(m, map::IMAGE, &image(&other, 3, 0xAB, 20_000));
        assert_eq!(run(m, &[key]), Err(Refused::NoImage));
        // Every signed field, every zero, the code and both signatures count.
        let end = 20_000 - END_PART;
        for at in [
            0, 8, 12, 16, 20, 24, 28, 32, 79, 80, 127, 128, 191, 192, 255, 256,
        ]
        .into_iter()
        .chain([end - 1, end, end + 2591, end + 2592, end + 7218, 19_999])
        {
            let mut bad = img.clone();
            bad[at] ^= 1;
            put(m, map::IMAGE, &bad);
            assert_eq!(run(m, &[key]), Err(Refused::NoImage), "byte {at}");
        }
    }

    /// Whoever breaks one of the two algorithms still can't make an image.
    #[test]
    fn one_good_signature_of_two_is_not_enough() {
        let (sk, key) = signer(1);
        let (other, other_key) = signer(2);
        let m = Model::leak(map::STORE);
        for (ec, pq) in [(&sk, &other), (&other, &sk)] {
            let mixed = Signer {
                ec: ec.ec.clone(),
                pq: pq.pq,
            };
            put(m, map::IMAGE, &image(&mixed, 3, 1, 20_000));
            // Not with both owners' keys known either: they don't mix.
            assert_eq!(run(m, &[key, other_key]), Err(Refused::NoImage));
            assert!(run(m, &[mixed.key()]).is_ok());
        }
    }

    #[test]
    fn a_waiting_image_is_installed_and_the_version_never_goes_back() {
        let (sk, key) = signer(1);
        let m = Model::leak(map::STORE);
        put(m, map::IMAGE, &image(&sk, 3, 1, 20_000));
        run(m, &[key]).unwrap();
        put(m, map::STAGING, &image(&sk, 5, 2, 30_000));
        assert_eq!(run(m, &[key]).unwrap().security_version(), 5);
        assert!(header(m, map::STAGING, map::IMAGE_PAGES).is_none());
        assert_eq!(version::floor(m, map::VERSION), 5);
        // An old one waiting is ignored, an old one installed is refused.
        put(m, map::STAGING, &image(&sk, 4, 3, 30_000));
        assert_eq!(run(m, &[key]).unwrap().security_version(), 5);
        put(m, map::IMAGE, &image(&sk, 4, 3, 30_000));
        assert_eq!(run(m, &[key]), Err(Refused::TooOld));
        // The same version again is fine (a rebuilt release).
        put(m, map::STAGING, &image(&sk, 5, 4, 10_000));
        assert_eq!(run(m, &[key]).unwrap().len(), 10_000);
        assert_eq!(m.refused(), 0);
    }

    #[test]
    fn a_foreign_or_damaged_waiting_image_changes_nothing() {
        let (sk, key) = signer(1);
        let (other, _) = signer(2);
        let m = Model::leak(map::STORE);
        let old = image(&sk, 3, 1, 20_000);
        put(m, map::IMAGE, &old);
        let mut cut_short = image(&sk, 9, 2, 30_000);
        cut_short[29_000] ^= 0x80;
        for bad in [image(&other, 9, 2, 30_000), cut_short] {
            put(m, map::STAGING, &bad);
            assert_eq!(run(m, &[key]).unwrap().raw[..], old[..HEADER]);
            assert_eq!(version::floor(m, map::VERSION), 3);
        }
    }

    #[test]
    fn an_install_survives_a_power_cut_anywhere() {
        let (sk, key) = signer(1);
        let new = image(&sk, 5, 2, 9_216);
        // 103 erases, 576 quad-words, the staging erase, the version.
        for cut in (1..=690).step_by(3).chain(670..=690) {
            let m = Model::leak(map::STORE);
            put(m, map::IMAGE, &image(&sk, 3, 1, 20_000));
            run(m, &[key]).unwrap();
            put(m, map::STAGING, &new);
            m.cut_after(Some(cut));
            let _ = run(m, &[key]);
            m.cut_after(None);
            assert_eq!(run(m, &[key]).unwrap().raw[..], new[..HEADER], "cut {cut}");
            assert_eq!(version::floor(m, map::VERSION), 5);
            assert_eq!(m.refused(), 0);
        }
    }
}
