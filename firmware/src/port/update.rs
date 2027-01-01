//! Taking in a new image over USB, for the loader to check and install at
//! the next start.
//!
//! EXTRAS (INS 54) P1 = 6E, all but the status with the SO-PIN:
//!
//! | P2 | Data | Does |
//! | --- | --- | --- |
//! | 0 | | status, 24 bytes: see [`status`] |
//! | 1 | the image's first 256 bytes | checks the version, empties the slot |
//! | 2 | offset (4 bytes, big-endian), then a multiple of 16 bytes | writes the next piece, in order |
//! | 3 | | APPROVE button; checks the hash and the ML-DSA signature, hands it to the loader, restarts |
//!
//! Nothing here decides what may run: the loader checks the signature and
//! the version by itself, and ignores a slot without a header, which is
//! written last.

use super::flash::PageFlash;
use pico2hsm_core::apdu::ApduResponse;
use pico2hsm_u5boot::flash::{PAGE, QUAD};
use pico2hsm_u5boot::image::{content_matches, signer, Header, HEADER};
#[cfg(not(feature = "stm32h7s3"))]
use pico2hsm_u5boot::map::{IMAGE_PAGES as SLOT_PAGES, STAGING};
#[cfg(feature = "stm32h7s3")]
use pico2hsm_u5boot::outside::{STAGING, STAGING_PAGES as SLOT_PAGES};

const SW_WRONG_LENGTH: u16 = 0x6700;
const SW_SECURITY: u16 = 0x6982;
const SW_CONDITIONS: u16 = 0x6985;
const SW_WRONG_DATA: u16 = 0x6A80;
const SW_WRONG_P1P2: u16 = 0x6A86;
const SW_MEMORY: u16 = 0x6581;

/// For this board's chip, and not too long.
fn parse(raw: &[u8; HEADER]) -> Option<Header> {
    #[cfg(feature = "stm32h7s3")]
    return pico2hsm_u5boot::outside::parse(raw);
    #[cfg(not(feature = "stm32h7s3"))]
    Header::parse(raw, SLOT_PAGES * PAGE)
}

/// An image on its way in.
#[derive(Clone, Copy)]
pub struct Update {
    header: Header,
    /// The next byte expected.
    at: u32,
}

fn write(flash: &dyn PageFlash, at: u32, data: &[u8]) -> Result<(), u16> {
    for (i, q) in data.chunks(QUAD).enumerate() {
        let q: &[u8; QUAD] = q.try_into().map_err(|_| SW_WRONG_LENGTH)?;
        let at = STAGING * PAGE + at + (i * QUAD) as u32;
        if *q != [0xFF; QUAD] && !flash.program(at, q) {
            return Err(SW_MEMORY);
        }
    }
    Ok(())
}

impl Update {
    /// `installed`: the running image's security version.
    pub fn begin(
        flash: &dyn PageFlash,
        installed: u32,
        header: &[u8],
        progress: &mut dyn FnMut(),
    ) -> Result<Self, u16> {
        let raw = header.try_into().map_err(|_| SW_WRONG_LENGTH)?;
        let header = parse(raw).ok_or(SW_WRONG_DATA)?;
        // The loader would refuse it: say so now.
        if header.security_version() < installed {
            return Err(SW_CONDITIONS);
        }
        // The first page first, so that a cut leaves nothing to install.
        for page in 0..SLOT_PAGES {
            progress();
            if !flash.erase(STAGING + page) {
                return Err(SW_MEMORY);
            }
        }
        Ok(Update {
            header,
            at: HEADER as u32,
        })
    }

    pub fn write(&mut self, flash: &dyn PageFlash, data: &[u8]) -> Result<(), u16> {
        let (at, data) = data.split_first_chunk::<4>().ok_or(SW_WRONG_LENGTH)?;
        let end = self.at as usize + data.len();
        if data.is_empty() || data.len() % QUAD != 0 || end > self.header.len() as usize {
            return Err(SW_WRONG_LENGTH);
        }
        if u32::from_be_bytes(*at) != self.at {
            return Err(SW_WRONG_DATA);
        }
        write(flash, self.at, data)?;
        self.at = end as u32;
        Ok(())
    }

    /// Everything here and as signed?  Then make it visible to the loader.
    pub fn finish(self, flash: &dyn PageFlash) -> Result<(), u16> {
        if self.at != self.header.len() {
            return Err(SW_CONDITIONS);
        }
        // Damage on the way is noticed here; who signed is the loader's part.
        if !content_matches(flash, STAGING, &self.header)
            || signer(flash, STAGING, &self.header).is_none()
        {
            return Err(SW_WRONG_DATA);
        }
        write(flash, QUAD as u32, &self.header.raw[QUAD..])?;
        write(flash, 0, &self.header.raw[..QUAD])
    }
}

fn installed() -> Option<Header> {
    let raw = super::chip().image().first_chunk::<HEADER>()?;
    parse(raw)
}

/// Running image: security version, release version, length; largest image;
/// bytes taken in so far; then four bytes: debug port closed, loader fixed,
/// storage key secret, tamper detection on.
fn status(at: u32) -> ApduResponse {
    let mut out = [0u8; 24];
    if let Some(h) = installed() {
        out[..4].copy_from_slice(&h.security_version().to_be_bytes());
        out[4..8].copy_from_slice(&h.release().to_be_bytes());
        out[8..12].copy_from_slice(&h.len().to_be_bytes());
    }
    out[12..16].copy_from_slice(&(SLOT_PAGES * PAGE).to_be_bytes());
    out[16..20].copy_from_slice(&at.to_be_bytes());
    let l = super::chip().locks();
    out[20..].copy_from_slice(
        &[l.debug_closed, l.loader_fixed, l.key_secret, l.tamper_on].map(u8::from),
    );
    ApduResponse::ok(&out)
}

/// EXTRAS P1 = 6E.
pub fn handle(
    current: &mut Option<Update>,
    so_pin_verified: bool,
    p2: u8,
    data: &[u8],
) -> ApduResponse {
    let Some(flash) = super::try_chip().and_then(|c| c.staging()) else {
        return ApduResponse::err(0x6D00);
    };
    if p2 == 0 {
        return status(current.map_or(0, |u| u.at));
    }
    if !so_pin_verified {
        return ApduResponse::err(SW_SECURITY);
    }
    // It could not go onto the backups.
    if cfg!(feature = "stm32h7s3") && super::panel::switches().is_some_and(|s| s.backup_lock) {
        return ApduResponse::err(SW_CONDITIONS);
    }
    match step(current, flash, p2, data) {
        Ok(()) => ApduResponse::ok(&[]),
        Err(sw) => ApduResponse::err(sw),
    }
}

fn step(
    current: &mut Option<Update>,
    flash: &dyn PageFlash,
    p2: u8,
    data: &[u8],
) -> Result<(), u16> {
    match p2 {
        1 => {
            *current = None;
            let now = installed().map_or(0, |h| h.security_version());
            *current = Some(Update::begin(
                flash,
                now,
                data,
                &mut crate::watchdog::progress,
            )?);
            Ok(())
        }
        // A piece that doesn't fit is refused, not the whole update; after
        // a failed write the slot can't be used without a new start.
        2 => {
            let r = current.as_mut().ok_or(SW_CONDITIONS)?.write(flash, data);
            if r == Err(SW_MEMORY) {
                *current = None;
            }
            r
        }
        3 => {
            let u = current.take().ok_or(SW_CONDITIONS)?;
            crate::presence::require()?;
            u.finish(flash)?;
            crate::update_mode::request();
            Ok(())
        }
        _ => Err(SW_WRONG_P1P2),
    }
}

#[cfg(test)]
mod tests {
    extern crate std;
    use super::*;
    use pico2hsm_pqc::mldsa::{self, Set::MlDsa87};
    use pico2hsm_u5boot::image::{CONTEXT, END_PART, FORMAT, MAGIC, SIGNED, VECTORS};
    use pico2hsm_u5boot::model::Model;

    #[cfg(not(feature = "stm32h7s3"))]
    use pico2hsm_u5boot::image::CHIP;
    #[cfg(feature = "stm32h7s3")]
    use pico2hsm_u5boot::image::CHIP_H7 as CHIP;
    const PAGES: u32 = STAGING + SLOT_PAGES;

    fn waiting(m: &Model) -> Option<Header> {
        let mut raw = [0; HEADER];
        m.read(STAGING * PAGE, &mut raw).then(|| parse(&raw))?
    }
    use sha2::{Digest, Sha384};
    use std::{vec, vec::Vec};

    fn image(version: u32, len: usize) -> Vec<u8> {
        let mut v: Vec<u8> = (0..len).map(|i| (i / 7) as u8).collect();
        v[4096..4160].fill(0xFF);
        v[..HEADER].fill(0);
        v[..8].copy_from_slice(&MAGIC);
        for (at, w) in [
            (8, FORMAT),
            (12, len as u32),
            (16, version),
            (24, VECTORS),
            (28, CHIP),
        ] {
            v[at..at + 4].copy_from_slice(&w.to_le_bytes());
        }
        let (head, end) = v.split_at_mut(len - END_PART);
        let hash = Sha384::digest(&head[HEADER..]);
        head[32..80].copy_from_slice(&hash);
        end.fill(0);
        let (pk, rest) = end.split_at_mut(MlDsa87.pk_len());
        mldsa::public_key(MlDsa87, &[7; 32], pk).unwrap();
        let message = mldsa::Message::Pure {
            msg: &head[..SIGNED],
            ctx: CONTEXT,
        };
        let sig = &mut rest[..MlDsa87.sig_len()];
        mldsa::sign(MlDsa87, &[7; 32], message, &[0; 32], sig).unwrap();
        v
    }

    fn piece(at: usize, data: &[u8]) -> Vec<u8> {
        [&(at as u32).to_be_bytes()[..], data].concat()
    }

    fn send(m: &Model, img: &[u8], installed: u32) -> Result<(), u16> {
        let mut u = Update::begin(m, installed, &img[..HEADER], &mut || {})?;
        for (i, c) in img[HEADER..].chunks(1024).enumerate() {
            u.write(m, &piece(HEADER + i * 1024, c))?;
        }
        u.finish(m)
    }

    #[test]
    fn a_whole_image_is_handed_over() {
        let m = Model::leak(PAGES);
        let img = image(4, 20_000);
        send(m, &img, 4).unwrap();
        let h = waiting(m).unwrap();
        assert!(content_matches(m, STAGING, &h));
        assert_eq!(h.security_version(), 4);
        // Again over the old one.
        send(m, &image(5, 9_600), 4).unwrap();
        assert_eq!(m.refused(), 0);
    }

    #[test]
    fn what_does_not_fit_is_refused_and_never_shown_to_the_loader() {
        let m = Model::leak(PAGES);
        let img = image(4, 20_000);
        assert_eq!(send(m, &img, 5), Err(SW_CONDITIONS), "older");
        for at in [9_000, 19_000] {
            let mut bad = img.clone();
            bad[at] ^= 1;
            assert_eq!(send(m, &bad, 1), Err(SW_WRONG_DATA), "code, signature");
        }
        let mut u = Update::begin(m, 1, &img[..HEADER], &mut || {}).unwrap();
        for (p, sw) in [
            (piece(0, &img[..16]), SW_WRONG_DATA),
            (piece(512, &img[512..528]), SW_WRONG_DATA),
            (piece(HEADER, &img[..15]), SW_WRONG_LENGTH),
            (piece(HEADER, &[]), SW_WRONG_LENGTH),
            (piece(HEADER, &img), SW_WRONG_LENGTH),
            (vec![0, 0, 1], SW_WRONG_LENGTH),
        ] {
            assert_eq!(u.write(m, &p), Err(sw));
        }
        assert_eq!(u.finish(m), Err(SW_CONDITIONS), "not all there");
        assert!(waiting(m).is_none());
    }

    #[test]
    fn a_cut_never_shows_the_loader_a_partial_image() {
        let img = image(4, 9_600);
        for cut in (1..=SLOT_PAGES + 603)
            .step_by(5)
            .chain(SLOT_PAGES + 587..=SLOT_PAGES + 603)
        {
            let m = Model::leak(PAGES);
            m.cut_after(Some(cut));
            let done = send(m, &img, 1).is_ok();
            m.cut_after(None);
            if let Some(h) = waiting(m) {
                assert!(content_matches(m, STAGING, &h), "cut {cut}");
            } else {
                assert!(!done, "cut {cut}");
            }
            send(m, &img, 1).unwrap();
            assert_eq!(m.refused(), 0);
        }
    }
}
