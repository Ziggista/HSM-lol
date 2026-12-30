//! WRAP / UNWRAP of an ML-DSA-65 key: AES-256 key wrap with padding.
//!
//! ```text
//! KCV(8) | D5 | 02 | salt(32) | KWP(K, seed(32) | key flags(1) | policy TLV)
//! K = HKDF-SHA256(salt, DKEK, "pico2hsm ML-DSA-65 key wrap")
//! ```
//!
//! KWP is SP 800-38F (RFC 5649) and HKDF is SP 800-56C with a fresh random
//! salt, so every backup has its own key.  KWP authenticates what it wraps;
//! the header needs nothing more, because a change to it either is refused
//! here or gives another K.  The KCV only tells which DKEK is needed.
//! Other key types keep the SmartCard-HSM format, which OpenSC knows.

use aes_kw::KekAes256;
use subtle::ConstantTimeEq;
use zeroize::Zeroizing;

use crate::security::dkek::DkekError;
use crate::security::key_blob::KEY_TYPE_MLDSA65;
use crate::security::key_management::{AlgorithmId, KeyObject, KeyType};
use crate::security::key_policy::{KeyPolicy, MAX_POLICY_EXT};

const VERSION: u8 = 2;
const SEED: usize = 32;
const SALT: usize = 32;
const HEADER: usize = 8 + 2 + SALT;
const MAX_PLAIN: usize = (SEED + 1 + MAX_POLICY_EXT + 7) / 8 * 8;
const INFO: &[u8] = b"pico2hsm ML-DSA-65 key wrap";

/// Whether `blob` is of this kind (byte 8 is the key type).
pub fn is_mldsa(blob: &[u8]) -> bool {
    blob.get(8) == Some(&KEY_TYPE_MLDSA65)
}

fn kek(dkek: &[u8; 32], salt: &[u8]) -> Result<KekAes256, DkekError> {
    let mut k = Zeroizing::new([0u8; 32]);
    crate::crypto::kdf::hkdf_sha256(salt, dkek, INFO, &mut k[..])
        .map_err(|_| DkekError::KdfFailure)?;
    Ok(KekAes256::from(*k))
}

pub fn wrap<const N: usize>(
    dkek: &[u8; 32],
    kcv: &[u8; 8],
    key: &KeyObject,
    key_flags: u8,
    rng: &mut (impl rand_core::CryptoRng + rand_core::RngCore),
) -> Result<heapless::Vec<u8, N>, DkekError> {
    if key.private_key.len() != SEED {
        return Err(DkekError::UnsupportedKey);
    }
    let fail = |_| DkekError::EncryptFailure;
    let mut plain: Zeroizing<heapless::Vec<u8, MAX_PLAIN>> = Zeroizing::new(heapless::Vec::new());
    plain.extend_from_slice(&key.private_key).map_err(fail)?;
    plain
        .push(key_flags)
        .map_err(|_| DkekError::EncryptFailure)?;
    key.policy
        .encode(&mut *plain)
        .map_err(|()| DkekError::EncryptFailure)?;

    let mut salt = [0u8; SALT];
    rng.fill_bytes(&mut salt);
    let mut out = heapless::Vec::new();
    out.extend_from_slice(kcv).map_err(fail)?;
    out.extend_from_slice(&[KEY_TYPE_MLDSA65, VERSION])
        .map_err(fail)?;
    out.extend_from_slice(&salt).map_err(fail)?;
    let len = plain.len().div_ceil(8) * 8 + 8;
    out.resize(HEADER + len, 0).map_err(fail)?;
    kek(dkek, &salt)?
        .wrap_with_padding(&plain, &mut out[HEADER..])
        .map_err(|_| DkekError::EncryptFailure)?;
    Ok(out)
}

/// Decode `blob` into `out`; returns the key flags.
pub fn unwrap(
    dkek: &[u8; 32],
    kcv: &[u8; 8],
    blob: &[u8],
    out: &mut KeyObject,
) -> Result<u8, DkekError> {
    let bad = DkekError::InvalidWrapBlob;
    let (head, wrapped) = blob.split_at_checked(HEADER).ok_or(bad)?;
    if !bool::from(kcv.ct_eq(&head[..8]))
        || head[8..10] != [KEY_TYPE_MLDSA65, VERSION]
        || wrapped.len() < 16
        || wrapped.len() > MAX_PLAIN + 8
        || wrapped.len() % 8 != 0
    {
        return Err(bad);
    }
    let mut buf = Zeroizing::new([0u8; MAX_PLAIN]);
    let plain = kek(dkek, &head[10..])?
        .unwrap_with_padding(wrapped, &mut buf[..wrapped.len() - 8])
        .map_err(|_| bad)?;
    let (seed, rest) = plain.split_at_checked(SEED).ok_or(bad)?;
    let (&flags, policy) = rest.split_first().ok_or(bad)?;
    out.policy = KeyPolicy::decode(policy).map_err(|_| bad)?;
    out.private_key.clear();
    out.private_key.extend_from_slice(seed).map_err(|_| bad)?;
    out.public_key.clear();
    out.key_type = KeyType::MlDsa;
    out.algorithm = AlgorithmId::MlDsa65;
    out.key_flags = flags;
    Ok(flags)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::protocol::sc_hsm::FwRng;
    use pico2hsm_core::key::AppletId;

    fn empty() -> KeyObject {
        KeyObject::new(KeyType::Generic, 1, AppletId::ScHsm, AlgorithmId::AesGcm)
    }

    #[test]
    fn a_backup_opens_only_unchanged_and_with_its_dkek() {
        let mut key = empty();
        key.key_type = KeyType::MlDsa;
        key.private_key.extend_from_slice(&[7; 32]).unwrap();
        key.policy.algorithms.extend_from_slice(&[0xD5]).unwrap();
        key.policy.domain = Some(0);
        let (dkek, kcv) = ([9; 32], [1; 8]);
        let blob: heapless::Vec<u8, 256> = wrap(&dkek, &kcv, &key, 5, &mut FwRng).unwrap();
        assert!(is_mldsa(&blob));
        let again: heapless::Vec<u8, 256> = wrap(&dkek, &kcv, &key, 5, &mut FwRng).unwrap();
        assert_ne!(blob[HEADER..], again[HEADER..]);

        let mut back = empty();
        assert_eq!(unwrap(&dkek, &kcv, &blob, &mut back), Ok(5));
        assert_eq!(back.private_key, key.private_key);
        assert_eq!(back.policy, key.policy);
        assert_eq!(back.key_type, KeyType::MlDsa);

        for i in 0..blob.len() {
            let mut b = blob.clone();
            b[i] ^= 0x10;
            assert!(unwrap(&dkek, &kcv, &b, &mut empty()).is_err(), "{i}");
            assert!(unwrap(&dkek, &kcv, &blob[..i], &mut empty()).is_err());
        }
        assert!(unwrap(&[8; 32], &kcv, &blob, &mut empty()).is_err());
    }

    /// Opened by `mldsa-ca.py verify` too: the same constants are in
    /// tools/python/tests/test_mldsa_ca.py.
    #[test]
    fn fixed_blob() {
        struct Fixed;
        impl rand_core::RngCore for Fixed {
            fn next_u32(&mut self) -> u32 {
                0
            }
            fn next_u64(&mut self) -> u64 {
                0
            }
            fn fill_bytes(&mut self, b: &mut [u8]) {
                b.fill(0x42)
            }
            fn try_fill_bytes(&mut self, b: &mut [u8]) -> Result<(), rand_core::Error> {
                b.fill(0x42);
                Ok(())
            }
        }
        impl rand_core::CryptoRng for Fixed {}
        let mut key = empty();
        key.key_type = KeyType::MlDsa;
        key.private_key.extend_from_slice(&[7; 32]).unwrap();
        key.policy.algorithms.extend_from_slice(&[0xD5]).unwrap();
        let blob: heapless::Vec<u8, 256> = wrap(&[9; 32], &[1; 8], &key, 5, &mut Fixed).unwrap();
        let hex: std::string::String = blob.iter().map(|b| std::format!("{b:02x}")).collect();
        assert_eq!(hex, FIXED);
    }
    extern crate std;
    const FIXED: &str = "0101010101010101d5024242424242424242424242424242424242424242424242424242424242424242d92da2d55a632a0be17d9a30c3fd317a75d2ccdb18cb9c861363af1b7c90fd6d1dbd0b2f17d31fcbd2bdcd3762fa8bcf";
}
