//! An installable image: a 256-byte header, code, and a post-quantum
//! signature.
//!
//! ```text
//!   0  magic "HSMU5IMG"
//!   8  header format (3), u32 (all numbers little-endian)
//!  12  length of the whole image, header included; a multiple of 16
//!  16  security version: the loader never goes back below the highest
//!      one it has started
//!  20  release version, for people: major << 16 | minor << 8 | patch
//!  24  offset of the vector table (1024)
//!  28  chip: the device number, 0x481 for STM32U59x/U5Ax, 0x485 for
//!      STM32H7R/S
//!  32  SHA-384 of the code: everything between the header and the end part
//!  80  the build marker, 4 bytes, or zeros.  The loader takes any; two
//!      debug lights show its checksum (the firmware's `port::marker`)
//!  84  zeros
//! 128  zeros
//! 256  the code
//!      the end part, the last 7232 bytes: ML-DSA-87 public key (2592),
//!      ML-DSA-87 signature over bytes 0..128 (4627), zeros
//! ```
//!
//! A [`Key`] is the hash of an ML-DSA-87 key.  Format 2 also had an ECDSA
//! P-256 signature; NIST deprecates that curve, so it is gone.
//!
//! The firmware's own ML-DSA signature (`crypto::selftest`) sits inside the
//! code and leaves out the first 256 bytes, so it is made first.

use crate::flash::{PageFlash, PAGE};
use pico2hsm_pqc::mldsa;
use sha2::{Digest, Sha384};

pub const HEADER: usize = 256;
pub const MAGIC: [u8; 8] = *b"HSMU5IMG";
pub const FORMAT: u32 = 3;
pub const VECTORS: u32 = 1024;
pub const CHIP: u32 = 0x481;
/// The same for STM32H7R/S chips, whose images run from RAM ([`crate::outside`]).
pub const CHIP_H7: u32 = 0x485;
pub const SIGNED: usize = 128;
const SET: mldsa::Set = mldsa::Set::MlDsa87;
/// The context string of the ML-DSA signature.
pub const CONTEXT: &[u8] = b"pico2hsm STM32U5 image";
/// Public key, signature and zeros up to a whole quad-word.
pub const END_PART: usize = (SET.pk_len() + SET.sig_len()).next_multiple_of(16);
const HASH: usize = 48;
/// The build marker, 4 bytes.
pub const MARKER_AT: usize = 32 + HASH;

/// Who may sign: SHA-384 of an ML-DSA-87 public key.
pub type Key = [u8; HASH];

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
        Self::parse_for(CHIP, raw, slot)
    }

    pub fn parse_for(chip: u32, raw: &[u8; HEADER], slot: u32) -> Option<Self> {
        let h = Header { raw: *raw };
        let ok = raw[..8] == MAGIC
            && word(raw, 8) == FORMAT
            && word(raw, 24) == VECTORS
            && word(raw, 28) == chip
            && raw[MARKER_AT + 4..].iter().all(|&b| b == 0)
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
}

/// Read the header of the image in the slot that starts at `page`.
pub fn header(flash: &dyn PageFlash, page: u32, pages: u32) -> Option<Header> {
    let mut raw = [0u8; HEADER];
    if !flash.read(page * PAGE, &mut raw) {
        return None;
    }
    Header::parse(&raw, pages * PAGE)
}

/// The key that signed `h`, from the image's end part; `None` if the
/// signature is not good.  Whether that key may sign is for the caller.
#[inline(never)]
pub fn signer(flash: &dyn PageFlash, page: u32, h: &Header) -> Option<Key> {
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

/// Whether a loader of `size` bytes is as it was built: its last 48 bytes are
/// the SHA-384 of the rest (`stm32h7/image.py loader`).  That finds damage,
/// not an attacker, who could change both; the chip's write protection is
/// against those.  After [`self_test`].
#[inline(never)]
pub fn loader_intact(flash: &dyn PageFlash, size: u32) -> bool {
    let (mut sha, mut buf, mut at) = (Sha384::new(), [0u8; 256], 0);
    let code = size - HASH as u32;
    while at < code {
        let n = (code - at).min(buf.len() as u32) as usize;
        if !flash.read(at, &mut buf[..n]) {
            return false;
        }
        sha.update(&buf[..n]);
        at += n as u32;
    }
    flash.read(code, &mut buf[..HASH]) && sha.finalize()[..] == buf[..HASH]
}

/// Known answers for the two algorithms that decide what may start, made
/// with another implementation (OpenSSL): the public key, then its signature
/// over [`TEST_MESSAGE`].
static TEST_SIGNATURE: &[u8; SET.pk_len() + SET.sig_len()] = include_bytes!("known_answer.bin");
const TEST_MESSAGE: &[u8] = b"known answer for the loader";
/// SHA-384 of "abc" (FIPS 180-4 example).
const TEST_HASH: [u8; HASH] = [
    0xCB, 0x00, 0x75, 0x3F, 0x45, 0xA3, 0x5E, 0x8B, 0xB5, 0xA0, 0x3D, 0x69, 0x9A, 0xC6, 0x50, 0x07,
    0x27, 0x2C, 0x32, 0xAB, 0x0E, 0xDE, 0xD1, 0x63, 0x1A, 0x8B, 0x60, 0x5A, 0x43, 0xFF, 0x5B, 0xED,
    0x80, 0x86, 0x07, 0x2B, 0xA1, 0xE7, 0xCC, 0x23, 0x58, 0xBA, 0xEC, 0xA1, 0x34, 0xC8, 0x25, 0xA7,
];

/// SHA-384 and the ML-DSA-87 check work: a good signature passes and the
/// same one over another message doesn't.  To be asked before [`signer`].
#[inline(never)]
pub fn self_test() -> bool {
    let (pk, sig) = TEST_SIGNATURE.split_at(SET.pk_len());
    let verify = |msg| mldsa::verify(SET, pk, mldsa::Message::Pure { msg, ctx: CONTEXT }, sig);
    Sha384::digest(core::hint::black_box(b"abc"))[..] == TEST_HASH
        && verify(TEST_MESSAGE)
        && !verify(&TEST_MESSAGE[1..])
}
