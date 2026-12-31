//! WRAP / UNWRAP of EC, RSA and AES keys: AES-256 key wrap with padding.
//!
//! ```text
//! KCV(8) | CC | 02 | salt(32) | KWP(K, type(1) | key flags(1) | policy length(1)
//!                                      | policy TLV | key size(2) | material)
//! K = HKDF-SHA384(salt, DKEK, "pico2hsm key wrap")
//! ```
//!
//! Type, size and material are those of a SmartCard-HSM key blob
//! (`key_blob.rs`).  Only the protection differs: a SmartCard-HSM encrypts
//! with AES-CBC and adds an AES-CMAC, and NIST has deprecated wrapping keys
//! with a cipher mode and a separate MAC.  See `pq_blob.rs` for why KWP with
//! a derived key needs nothing more; post-quantum keys keep that form.

use aes_kw::KekAes256;
use subtle::ConstantTimeEq;
use zeroize::Zeroizing;

use crate::security::dkek::DkekError;
use crate::security::key_blob::{self, BlobError, Decoded};
use crate::security::key_management::KeyObject;
use crate::security::key_policy::{KeyPolicy, MAX_POLICY_EXT};

/// Byte 8: no key type of a SmartCard-HSM, no algorithm of `pq.rs`.
const MARK: u8 = 0xCC;
const VERSION: u8 = 2;
const SALT: usize = 32;
const HEADER: usize = 8 + 2 + SALT;
/// An RSA-4096 key in CRT form is the longest.
const MAX_KEY: usize = 1840;
const MAX_PLAIN: usize = (3 + MAX_POLICY_EXT + MAX_KEY + 7) / 8 * 8;

/// Whether `blob` has this form.
pub fn is_one(blob: &[u8]) -> bool {
    blob.get(8) == Some(&MARK)
}

fn kek(dkek: &[u8; 32], salt: &[u8]) -> Result<KekAes256, DkekError> {
    let mut k = Zeroizing::new([0u8; 32]);
    crate::crypto::kdf::hkdf_sha384(salt, dkek, b"pico2hsm key wrap", &mut k[..])
        .map_err(|_| DkekError::KdfFailure)?;
    Ok(KekAes256::from(*k))
}

#[inline(never)]
pub fn wrap<const N: usize>(
    dkek: &[u8; 32],
    kcv: &[u8; 8],
    key: &KeyObject,
    key_flags: u8,
    rng: &mut (impl rand_core::CryptoRng + rand_core::RngCore),
) -> Result<heapless::Vec<u8, N>, DkekError> {
    let fail = |_| DkekError::EncryptFailure;
    let (key_type, _) = key_blob::classify(key).map_err(|_| DkekError::UnsupportedKey)?;
    let mut plain: Zeroizing<heapless::Vec<u8, MAX_PLAIN>> = Zeroizing::new(heapless::Vec::new());
    plain
        .extend_from_slice(&[key_type, key_flags, 0])
        .map_err(fail)?;
    key.policy
        .encode(&mut *plain)
        .map_err(|()| DkekError::EncryptFailure)?;
    plain[2] = (plain.len() - 3) as u8;
    key_blob::encode_key(key, &mut *plain).map_err(|e| match e {
        BlobError::Unsupported => DkekError::UnsupportedKey,
        BlobError::Malformed => DkekError::EncryptFailure,
    })?;

    let mut salt = [0u8; SALT];
    rng.fill_bytes(&mut salt);
    let mut out = heapless::Vec::new();
    out.extend_from_slice(kcv).map_err(fail)?;
    out.extend_from_slice(&[MARK, VERSION]).map_err(fail)?;
    out.extend_from_slice(&salt).map_err(fail)?;
    let len = plain.len().div_ceil(8) * 8 + 8;
    out.resize(HEADER + len, 0).map_err(fail)?;
    kek(dkek, &salt)?
        .wrap_with_padding(&plain, &mut out[HEADER..])
        .map_err(|_| DkekError::EncryptFailure)?;
    Ok(out)
}

/// Decode `blob` into `out`; returns what the key is and its flags.
#[inline(never)]
pub fn unwrap(
    dkek: &[u8; 32],
    kcv: &[u8; 8],
    blob: &[u8],
    out: &mut KeyObject,
) -> Result<(Decoded, u8), DkekError> {
    let bad = DkekError::InvalidWrapBlob;
    let (head, wrapped) = blob.split_at_checked(HEADER).ok_or(bad)?;
    if !bool::from(kcv.ct_eq(&head[..8]))
        || head[8..10] != [MARK, VERSION]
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
    let [key_type, flags, policy_len, rest @ ..] = plain else {
        return Err(bad);
    };
    let (policy, key) = rest.split_at_checked((*policy_len).into()).ok_or(bad)?;
    let policy = KeyPolicy::decode(policy).map_err(|_| bad)?;
    let decoded = key_blob::decode_key(*key_type, key, out).map_err(|e| match e {
        BlobError::Unsupported => DkekError::UnsupportedKey,
        BlobError::Malformed => bad,
    })?;
    out.policy = policy;
    out.key_flags = *flags;
    Ok((decoded, *flags))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::security::key_management::{AlgorithmId, KeyType};
    use pico2hsm_core::key::AppletId;

    const DKEK: [u8; 32] = [9; 32];
    const KCV: [u8; 8] = [1; 8];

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

    fn key(ty: KeyType, algo: AlgorithmId, d: &[u8]) -> KeyObject {
        let mut k = KeyObject::new(ty, 1, AppletId::ScHsm, algo);
        k.private_key.extend_from_slice(d).unwrap();
        k
    }

    fn blank() -> KeyObject {
        key(KeyType::Generic, AlgorithmId::AesGcm, &[])
    }

    fn sealed(k: &KeyObject, flags: u8) -> heapless::Vec<u8, 2500> {
        wrap(&DKEK, &KCV, k, flags, &mut Fixed).unwrap()
    }

    #[test]
    fn keys_come_back_with_their_policy() {
        let mut ec = key(KeyType::Ec, AlgorithmId::EcdsaP384, &[7; 48]);
        ec.policy.algorithms.extend_from_slice(&[0x74]).unwrap();
        ec.policy.domain = Some(0);
        #[allow(unused_mut)]
        let mut keys = vec![
            ec,
            key(KeyType::Ec, AlgorithmId::EcdsaP521, &[1; 66]),
            key(KeyType::Aes, AlgorithmId::AesGcm, &[7; 32]),
        ];
        #[cfg(feature = "rsa")]
        keys.push(key(
            KeyType::Rsa,
            AlgorithmId::RsaDecrypt,
            include_bytes!("../crypto/selftest/rsa2048_public_test_key.der"),
        ));
        for k in &keys {
            let blob = sealed(k, 5);
            assert!(is_one(&blob));
            let mut back = blank();
            assert_eq!(unwrap(&DKEK, &KCV, &blob, &mut back).unwrap().1, 5);
            assert_eq!(back.private_key, k.private_key);
            assert_eq!((back.key_type, back.algorithm), (k.key_type, k.algorithm));
            assert_eq!(back.policy, k.policy);
        }
    }

    #[test]
    fn a_changed_backup_or_another_dkek_is_refused() {
        let blob = sealed(&key(KeyType::Aes, AlgorithmId::AesGcm, &[7; 32]), 0);
        for i in 0..blob.len() {
            let mut b = blob.clone();
            b[i] ^= 0x10;
            let r = unwrap(&DKEK, &KCV, &b, &mut blank());
            assert_eq!(r, Err(DkekError::InvalidWrapBlob), "{i}");
            assert!(unwrap(&DKEK, &KCV, &blob[..i], &mut blank()).is_err());
        }
        assert!(unwrap(&[8; 32], &KCV, &blob, &mut blank()).is_err());
    }

    /// From an independent implementation (Python, OpenSSL); opened by
    /// `mldsa-ca.py verify` too (tools/python/tests/test_mldsa_ca.py).
    #[test]
    fn fixed_blob() {
        let mut k = key(KeyType::Aes, AlgorithmId::AesGcm, &[7; 32]);
        k.policy.algorithms.push(0x92).unwrap();
        let hex: String = sealed(&k, 5).iter().map(|b| format!("{b:02x}")).collect();
        assert_eq!(hex, FIXED);
    }
    extern crate std;
    use std::{format, string::String, vec};

    const FIXED: &str = "0101010101010101cc0242424242424242424242424242424242424242424242424242424242424242428ee22a3f17866b24ed39aeae8ec203a998454afa4aa9e216554b05e4812c8d4a74dfa68c3990613c64bdef3ef54f61da4dad2f428e1ddf00";
}
