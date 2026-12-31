//! Pages of working memory kept outside the chip, sealed by the firmware.
//!
//! Each page is encrypted and authenticated with AES-256-GCM. The key is random, made for one session and never
//! stored. The nonce is the page number and a write number that never repeats under a key. The write number of each
//! page's newest version stays inside the chip, so an older copy of a page fails its test, as does a changed page or
//! one from another place. After one failure the vault is dead: it wipes its key and opens nothing more.
#![no_std]
#![forbid(unsafe_code)]

use aes_gcm::aead::generic_array::GenericArray;
use aes_gcm::{AeadInPlace, Aes256Gcm, KeyInit};
use zeroize::Zeroize;

mod window;
pub use window::Window;

/// Bytes of the tag, which follows each page outside.
pub const TAG: usize = 16;

/// The memory outside the chip, which an attacker can read and change.
pub trait Outside {
    fn read(&mut self, at: usize, out: &mut [u8]);
    fn write(&mut self, at: usize, data: &[u8]);
}

/// AES-256-GCM on one page in place, with no other data. The chip's CRYP unit can stand behind this trait.
pub trait Cipher {
    fn seal(&self, nonce: &[u8; 12], page: &mut [u8]) -> [u8; TAG];
    /// Whether the tag holds. If not, the page's bytes must not be used.
    fn open(&self, nonce: &[u8; 12], page: &mut [u8], tag: &[u8; TAG]) -> bool;
}

/// AES-256-GCM in software: constant time without AES instructions, and wiped on drop (feature zeroize of aes).
pub struct Software(Aes256Gcm);
impl Software {
    pub fn new(key: &[u8; 32]) -> Self {
        Self(Aes256Gcm::new(GenericArray::from_slice(key)))
    }
}
impl Cipher for Software {
    fn seal(&self, nonce: &[u8; 12], page: &mut [u8]) -> [u8; TAG] {
        // A page is far below the length limit, the only cause of an error.
        self.0.encrypt_in_place_detached(GenericArray::from_slice(nonce), b"", page).unwrap().into()
    }
    fn open(&self, nonce: &[u8; 12], page: &mut [u8], tag: &[u8; TAG]) -> bool {
        self.0
            .decrypt_in_place_detached(GenericArray::from_slice(nonce), b"", page, GenericArray::from_slice(tag))
            .is_ok()
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Refused {
    /// A page failed its test now or earlier, or the vault was ended.
    Dead,
    /// The write numbers are used up. End the session and start one with a new key.
    Spent,
}

/// N pages of P bytes outside. Inside, it holds the key and four bytes for each page.
pub struct Vault<C, O, const N: usize, const P: usize> {
    cipher: Option<C>,
    outside: O,
    /// The write number of each page's newest version, or 0 for a page that holds nothing and reads as zeros.
    newest: [u32; N],
    last: u32,
}

impl<C: Cipher, O: Outside, const N: usize, const P: usize> Vault<C, O, N, P> {
    /// Bytes that the vault takes outside.
    pub const ROOM: usize = N * (P + TAG);

    /// The cipher must hold a fresh random key that no other vault has had.
    pub const fn new(cipher: C, outside: O) -> Self {
        Self { cipher: Some(cipher), outside, newest: [0; N], last: 0 }
    }

    fn nonce(page: usize, write: u32) -> [u8; 12] {
        let mut out = [0; 12];
        out[..4].copy_from_slice(&(page as u32).to_le_bytes());
        out[4..8].copy_from_slice(&write.to_le_bytes());
        out[8..].copy_from_slice(b"SPv1");
        out
    }

    /// Seals the bytes as the page's newest version. The buffer is zero afterwards, whatever the result.
    pub fn seal(&mut self, page: usize, bytes: &mut [u8; P]) -> Result<(), Refused> {
        let done = self.put(page, bytes);
        bytes.zeroize();
        done
    }
    fn put(&mut self, page: usize, bytes: &mut [u8; P]) -> Result<(), Refused> {
        let cipher = self.cipher.as_ref().ok_or(Refused::Dead)?;
        // The number is used up before anything is encrypted under it.
        self.last = self.last.checked_add(1).ok_or(Refused::Spent)?;
        self.newest[page] = self.last;
        let tag = cipher.seal(&Self::nonce(page, self.last), bytes);
        let at = page * (P + TAG);
        self.outside.write(at, bytes);
        self.outside.write(at + P, &tag);
        Ok(())
    }

    /// Opens the page's newest version into the buffer. The sealed bytes are copied inside once, then tested and
    /// decrypted there, so a change outside during the test has no effect. On a refusal the buffer is zero.
    pub fn open(&mut self, page: usize, out: &mut [u8; P]) -> Result<(), Refused> {
        out.zeroize();
        let cipher = self.cipher.as_ref().ok_or(Refused::Dead)?;
        let write = self.newest[page];
        if write == 0 {
            return Ok(());
        }
        let (at, mut tag) = (page * (P + TAG), [0; TAG]);
        self.outside.read(at, out);
        self.outside.read(at + P, &mut tag);
        if cipher.open(&Self::nonce(page, write), out, &tag) {
            return Ok(());
        }
        out.zeroize();
        self.end();
        Err(Refused::Dead)
    }

    /// Forgets a page. What lies outside can no longer be opened, and the page reads as zeros.
    pub fn discard(&mut self, page: usize) {
        self.newest[page] = 0;
    }
    /// Ends the session: without the key, everything outside is noise.
    pub fn end(&mut self) {
        self.cipher = None;
        self.newest = [0; N];
    }
    /// Whether the page holds a sealed version.
    pub fn holds(&self, page: usize) -> bool {
        self.newest[page] != 0
    }
    /// The number of seals under this key.
    pub fn seals(&self) -> u32 {
        self.last
    }
    pub fn outside(&mut self) -> &mut O {
        &mut self.outside
    }
}

#[cfg(test)]
mod tests;
