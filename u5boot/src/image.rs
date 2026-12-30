//! An installable image: a 256-byte header, then code.
//!
//! ```text
//!   0  magic "HSMU5IMG"
//!   8  header format (1), u32 (all numbers little-endian)
//!  12  length of the whole image, header included; a multiple of 16
//!  16  security version: the loader never goes back below the highest
//!      one it has started
//!  20  release version, for people: major << 16 | minor << 8 | patch
//!  24  offset of the vector table (1024)
//!  28  chip: 0x481, the STM32U59x/U5Ax device number
//!  32  SHA-256 of everything after the header
//!  64  zeros
//! 128  ECDSA P-256 signature (r || s) over bytes 0..128
//! 192  zeros
//! ```
//!
//! The firmware's own ML-DSA signature (`crypto::selftest`) sits inside the
//! code and leaves out the first 256 bytes, so it is made first.

use crate::flash::{PageFlash, PAGE};
use p256::ecdsa::{signature::hazmat::PrehashVerifier, Signature, VerifyingKey};
use sha2::{Digest, Sha256};

pub const HEADER: usize = 256;
pub const MAGIC: [u8; 8] = *b"HSMU5IMG";
pub const FORMAT: u32 = 1;
pub const VECTORS: u32 = 1024;
pub const CHIP: u32 = 0x481;
const SIGNED: usize = 128;

/// A public key, x || y.
pub type Key = [u8; 64];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Header {
    pub raw: [u8; HEADER],
}

fn word(b: &[u8], at: usize) -> u32 {
    u32::from_le_bytes([b[at], b[at + 1], b[at + 2], b[at + 3]])
}

impl Header {
    /// Well-formed for this chip and a slot of `slot` bytes?  Says nothing
    /// about who made it.
    pub fn parse(raw: &[u8; HEADER], slot: u32) -> Option<Self> {
        let h = Header { raw: *raw };
        let ok = raw[..8] == MAGIC
            && word(raw, 8) == FORMAT
            && word(raw, 24) == VECTORS
            && word(raw, 28) == CHIP
            && raw[64..SIGNED].iter().all(|&b| b == 0)
            && raw[192..].iter().all(|&b| b == 0)
            && h.len() % 16 == 0
            && h.len() > VECTORS
            && h.len() <= slot;
        ok.then_some(h)
    }
    pub fn len(&self) -> u32 {
        word(&self.raw, 12)
    }
    pub fn is_empty(&self) -> bool {
        false
    }
    pub fn security_version(&self) -> u32 {
        word(&self.raw, 16)
    }
    pub fn release(&self) -> u32 {
        word(&self.raw, 20)
    }
    pub fn hash(&self) -> &[u8] {
        &self.raw[32..64]
    }

    /// Signed by one of `keys`?
    pub fn signed_by(&self, keys: &[Key]) -> bool {
        let digest = Sha256::digest(&self.raw[..SIGNED]);
        let Ok(sig) = Signature::from_slice(&self.raw[128..192]) else {
            return false;
        };
        keys.iter().any(|k| {
            let mut sec1 = [4u8; 65];
            sec1[1..].copy_from_slice(k);
            VerifyingKey::from_sec1_bytes(&sec1)
                .is_ok_and(|v| v.verify_prehash(&digest, &sig).is_ok())
        })
    }
}

/// Read the header of the image in the slot that starts at `page`.
pub fn header(flash: &dyn PageFlash, page: u32, pages: u32) -> Option<Header> {
    let mut raw = [0u8; HEADER];
    if !flash.read(page * PAGE, &mut raw) {
        return None;
    }
    Header::parse(&raw, pages * PAGE)
}

/// Whether the code in the slot is what the header says.
pub fn content_matches(flash: &dyn PageFlash, page: u32, h: &Header) -> bool {
    let mut sha = Sha256::new();
    let mut buf = [0u8; 1024];
    let mut at = HEADER as u32;
    while at < h.len() {
        let n = (h.len() - at).min(buf.len() as u32) as usize;
        if !flash.read(page * PAGE + at, &mut buf[..n]) {
            return false;
        }
        sha.update(&buf[..n]);
        at += n as u32;
    }
    sha.finalize()[..] == *h.hash()
}
