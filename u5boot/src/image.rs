//! An installable image: a 256-byte header, code, and a post-quantum
//! signature.
//!
//! ```text
//!   0  magic "HSMU5IMG"
//!   8  header format (2), u32 (all numbers little-endian)
//!  12  length of the whole image, header included; a multiple of 16
//!  16  security version: the loader never goes back below the highest
//!      one it has started
//!  20  release version, for people: major << 16 | minor << 8 | patch
//!  24  offset of the vector table (1024)
//!  28  chip: 0x481, the STM32U59x/U5Ax device number
//!  32  SHA-384 of the code: everything between the header and the end part
//!  80  zeros
//! 128  ECDSA P-256 signature (r || s) over bytes 0..128
//! 192  zeros
//! 256  the code
//!      the end part, the last 7232 bytes: ML-DSA-87 public key (2592),
//!      ML-DSA-87 signature over bytes 0..128 (4627), zeros
//! ```
//!
//! Both signatures have to be good, and from the same owner: a [`Key`] is a
//! P-256 key and the hash of an ML-DSA-87 key.  A break of either algorithm
//! alone doesn't let anybody make an image.
//!
//! The firmware's own ML-DSA signature (`crypto::selftest`) sits inside the
//! code and leaves out the first 256 bytes, so it is made first.

use crate::flash::{PageFlash, PAGE};
use p256::ecdsa::{signature::hazmat::PrehashVerifier, Signature, VerifyingKey};
use pico2hsm_pqc::mldsa;
use sha2::{Digest, Sha256, Sha384};

pub const HEADER: usize = 256;
pub const MAGIC: [u8; 8] = *b"HSMU5IMG";
pub const FORMAT: u32 = 2;
pub const VECTORS: u32 = 1024;
pub const CHIP: u32 = 0x481;
pub const SIGNED: usize = 128;
const SET: mldsa::Set = mldsa::Set::MlDsa87;
/// The context string of the ML-DSA signature.
pub const CONTEXT: &[u8] = b"pico2hsm STM32U5 image";
/// Public key, signature and zeros up to a whole quad-word.
pub const END_PART: usize = (SET.pk_len() + SET.sig_len()).next_multiple_of(16);
const HASH: usize = 48;

/// Who may sign: a P-256 key, x || y, then SHA-384 of an ML-DSA-87 key.
pub type Key = [u8; 64 + HASH];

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
            && raw[32 + HASH..SIGNED].iter().all(|&b| b == 0)
            && raw[192..].iter().all(|&b| b == 0)
            && h.len() % 16 == 0
            && h.len() > VECTORS + END_PART as u32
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
        &self.raw[32..32 + HASH]
    }

    /// Where the code ends.
    fn code_end(&self) -> u32 {
        self.len() - END_PART as u32
    }

    /// Signed by one of `keys`?  `pq_key`: from [`pq_signer`].
    pub fn signed_by(&self, keys: &[Key], pq_key: &[u8; HASH]) -> bool {
        let digest = Sha256::digest(&self.raw[..SIGNED]);
        let Ok(sig) = Signature::from_slice(&self.raw[128..192]) else {
            return false;
        };
        keys.iter().any(|k| {
            let mut sec1 = [4u8; 65];
            sec1[1..].copy_from_slice(&k[..64]);
            k[64..] == *pq_key
                && VerifyingKey::from_sec1_bytes(&sec1)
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

/// The hash of the ML-DSA key that signed `h`, from the image's end part;
/// `None` if that signature is not good.  Whose key it is, is for
/// [`Header::signed_by`].
#[inline(never)]
pub fn pq_signer(flash: &dyn PageFlash, page: u32, h: &Header) -> Option<[u8; HASH]> {
    let mut end = [0u8; END_PART];
    if !flash.read(page * PAGE + h.code_end(), &mut end) {
        return None;
    }
    let (pk, rest) = end.split_at(SET.pk_len());
    let (sig, zeros) = rest.split_at(SET.sig_len());
    let message = mldsa::Message::Pure {
        msg: &h.raw[..SIGNED],
        ctx: CONTEXT,
    };
    let good = zeros.iter().all(|&b| b == 0) && mldsa::verify(SET, pk, message, sig);
    good.then(|| Sha384::digest(pk).into())
}

/// Whether the code in the slot is what the header says.
pub fn content_matches(flash: &dyn PageFlash, page: u32, h: &Header) -> bool {
    let mut sha = Sha384::new();
    let mut buf = [0u8; 1024];
    let mut at = HEADER as u32;
    while at < h.code_end() {
        let n = (h.code_end() - at).min(buf.len() as u32) as usize;
        if !flash.read(page * PAGE + at, &mut buf[..n]) {
            return false;
        }
        sha.update(&buf[..n]);
        at += n as u32;
    }
    sha.finalize()[..] == *h.hash()
}
