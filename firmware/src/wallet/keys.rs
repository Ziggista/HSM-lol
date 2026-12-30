//! Wallet keys: 32 random bytes, the same as 24 words (BIP 39).
//!
//! Only the 32 bytes are stored.  The words are never shown or sent; they
//! are what makes a key from a restored backup usable in other wallet
//! software, so the seed is made from them and not from the bytes.

use hmac::{Hmac, Mac};
use k256::elliptic_curve::sec1::ToSec1Point;
use pico2hsm_core::{
    error::CryptoError,
    key::{KeyId, KeyMaterial, KeyType},
};
use pico2hsm_wallet::{fingerprint, Cosigner, SignInput, ACCOUNT_PATH};
use sha2::{Digest, Sha256, Sha512};
use zeroize::Zeroizing;

use crate::crypto::{asymmetric, kdf};
use crate::protocol::sc_hsm::FwRng;

pub const ENTROPY_LEN: usize = 32;
const WORDS: usize = 24;
/// The longest word has eight letters.
const MAX_WORDS_LEN: usize = WORDS * 9;
/// BIP 39's English list, one word a line (CC0, from the `bip39` crate).
const LIST: &str = include_str!("english.txt");
/// Version bytes of a test network public key (`tpub`).
const TPUB: [u8; 4] = [0x04, 0x35, 0x87, 0xCF];
/// The longest signature: DER with a low S, and the hash type.
pub const MAX_SIG: usize = 72;

type Text = Zeroizing<heapless::Vec<u8, MAX_WORDS_LEN>>;

/// The 24 words, separated by spaces.
fn words(entropy: &[u8; ENTROPY_LEN]) -> Text {
    let mut out: Text = Zeroizing::new(heapless::Vec::new());
    let check = Sha256::digest(entropy)[0];
    let byte = |i: usize| u32::from(entropy.get(i).copied().unwrap_or(check));
    for w in 0..WORDS {
        // 11 bits, starting at bit 11 * w, are inside three bytes.
        let bit = w * 11;
        let b = byte(bit / 8) << 16
            | byte(bit / 8 + 1) << 8
            | if bit / 8 + 2 <= ENTROPY_LEN {
                byte(bit / 8 + 2)
            } else {
                0
            };
        let index = (b >> (24 - 11 - bit % 8)) & 0x7FF;
        if w > 0 {
            let _ = out.push(b' ');
        }
        let word = LIST.lines().nth(index as usize).unwrap_or_default();
        let _ = out.extend_from_slice(word.as_bytes());
    }
    out
}

/// BIP 39 without a passphrase.  About 4,000 SHA-512 blocks.
fn seed(entropy: &[u8; ENTROPY_LEN]) -> Zeroizing<[u8; 64]> {
    let mut out = Zeroizing::new([0u8; 64]);
    // HMAC takes a key of any length.
    let _ = pbkdf2::pbkdf2::<Hmac<Sha512>>(&words(entropy), b"mnemonic", 2048, &mut out[..]);
    out
}

fn public(key: &KeyMaterial) -> Result<[u8; 33], CryptoError> {
    let secret = key.raw.get(..32).ok_or(CryptoError::WrongKeyLength)?;
    let secret = k256::SecretKey::from_slice(secret).map_err(|_| CryptoError::KdfFailure)?;
    let point = secret.public_key().to_sec1_point(true);
    point
        .as_bytes()
        .try_into()
        .map_err(|_| CryptoError::KdfFailure)
}

/// A wallet key, worked out down to its account ([`ACCOUNT_PATH`]).
pub struct Account {
    key: KeyMaterial,
    /// What the other signers and the PC may know.
    pub cosigner: Cosigner,
    master: [u8; 4],
    xpub: [u8; 78],
}

impl Account {
    #[inline(never)]
    pub fn new(entropy: &[u8; ENTROPY_LEN]) -> Result<Self, CryptoError> {
        let (key, chain) = kdf::slip10_master_key(&seed(entropy)[..], kdf::Slip10Curve::Secp256k1)?;
        let (key, chain) = (Zeroizing::new(key), Zeroizing::new(chain));
        let mut raw = heapless::Vec::new();
        for half in [&key, &chain] {
            raw.extend_from_slice(&half[..])
                .map_err(|_| CryptoError::BufferTooSmall)?;
        }
        let master = KeyMaterial {
            key_type: KeyType::Bip32Master,
            key_id: KeyId(0),
            raw,
        };
        let (last, parents) = ACCOUNT_PATH.split_last().ok_or(CryptoError::KdfFailure)?;
        let parent = kdf::bip32_derive(&master, parents)?;
        let key = kdf::bip32_derive(&parent, &[*last])?;

        let master = fingerprint(&public(&master)?);
        let mut xpub = [0; 78];
        xpub[..4].copy_from_slice(&TPUB);
        xpub[4] = ACCOUNT_PATH.len() as u8;
        xpub[5..9].copy_from_slice(&fingerprint(&public(&parent)?));
        xpub[9..13].copy_from_slice(&last.to_be_bytes());
        xpub[13..45].copy_from_slice(&key.raw[32..64]);
        xpub[45..].copy_from_slice(&public(&key)?);
        let cosigner = Cosigner::from_xpub(master, &xpub).map_err(|_| CryptoError::KdfFailure)?;
        Ok(Self {
            key,
            cosigner,
            master,
            xpub,
        })
    }

    /// Fingerprint of the master key, then the 78 bytes of the account's
    /// extended public key.
    pub fn public(&self) -> [u8; 82] {
        let mut out = [0; 82];
        out[..4].copy_from_slice(&self.master);
        out[4..].copy_from_slice(&self.xpub);
        out
    }

    /// Sign one input of an approved transaction: DER and the hash type.
    #[inline(never)]
    pub fn sign(&self, input: &SignInput) -> Result<heapless::Vec<u8, MAX_SIG>, CryptoError> {
        let key = kdf::bip32_derive(&self.key, &[u32::from(input.change), input.index])?;
        // The checks worked the public key out on their own.
        if public(&key)? != input.key {
            return Err(CryptoError::KdfFailure);
        }
        let der = asymmetric::ecdsa_sign(
            KeyType::EcPrivateK256,
            &key.raw[..32],
            &input.hash,
            &mut FwRng,
        )?;
        let mut out = heapless::Vec::new();
        out.extend_from_slice(&der)
            .and_then(|()| out.extend_from_slice(&[1])) // SIGHASH_ALL
            .map_err(|_| CryptoError::BufferTooSmall)?;
        Ok(out)
    }
}

/// Proof, for this key only, that a wallet was approved on the screen: the
/// PC keeps it, so the check code has to be compared just once.
pub fn registration(entropy: &[u8; ENTROPY_LEN], wallet: &[u8; 32]) -> [u8; 32] {
    let key = Zeroizing::new(kdf::hmac_sha256(entropy, b"pico2hsm wallet registration 1"));
    kdf::hmac_sha256(&key[..], wallet)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Worked out with Python's hashlib from the same list.
    #[test]
    fn words_and_seed_match_bip39() {
        assert_eq!(LIST.lines().count(), 2048);
        assert_eq!(
            hex::encode(Sha256::digest(LIST)),
            "2f5eed53a4727b4bf8880d8f3f199efc90e58503646d9ff8eff3a2ed3b24dbda"
        );
        let w = words(&[0; 32]);
        assert!(w.starts_with(b"abandon abandon ") && w.ends_with(b" abandon art"));
        assert_eq!(
            hex::encode(&seed(&[0; 32])[..]),
            "408b285c123836004f4b8842c89324c1f01382450c0d439af345ba7fc49acf70\
             5489c6fc77dbd4e3dc1dd8cc6bc9f043db8ada1e243c4a0eafb290d399480840"
        );
        let count: [u8; 32] = core::array::from_fn(|i| i as u8);
        assert_eq!(
            &words(&count)[..],
            b"abandon amount liar amount expire adjust cage candy arch gather drum bullet \
              absurd math era live bid rhythm alien crouch range attend journey unaware"
        );
        assert_eq!(
            hex::encode(&seed(&count)[..]),
            "0a6d060f6242aece4b074e48e7d8166f792a9b2bb7b295fa5ac289eda7647290\
             c3d80e7436d6e9e34e72769c06f6582192d0b57ae4a97e9e24c8972a770a57d9"
        );
    }
}
