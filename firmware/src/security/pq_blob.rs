//! WRAP / UNWRAP of a post-quantum key: AES-256 key wrap with padding.
//!
//! ```text
//! KCV(8) | algorithm | 02 | salt(32) | KWP(K, seed | key flags(1) | policy TLV)
//! K = HKDF(salt, DKEK, "pico2hsm <name> key wrap")
//! ```
//!
//! The algorithm is the byte of `security/pq.rs`, the seed 32 bytes for
//! ML-DSA and 64 for ML-KEM.  HKDF uses SHA-384, and SHA-256 for ML-DSA-65,
//! whose backups are older.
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
use crate::security::key_management::KeyObject;
use crate::security::key_policy::{KeyPolicy, MAX_POLICY_EXT};
use crate::security::pq::Kind;

const VERSION: u8 = 2;
const MAX_SEED: usize = 64;
const SALT: usize = 32;
const HEADER: usize = 8 + 2 + SALT;
const MAX_PLAIN: usize = (MAX_SEED + 1 + MAX_POLICY_EXT + 7) / 8 * 8;

/// The kind of key in `blob`, if it is one of these (byte 8 is the key type).
pub fn kind(blob: &[u8]) -> Option<Kind> {
    Kind::from_algo(*blob.get(8)?)
}

fn kek(kind: Kind, dkek: &[u8; 32], salt: &[u8]) -> Result<KekAes256, DkekError> {
    use crate::crypto::kdf::{hkdf_sha256, hkdf_sha384};
    use pico2hsm_pqc::{mldsa, mlkem};
    let mut k = Zeroizing::new([0u8; 32]);
    let k_out = &mut k[..];
    match kind {
        Kind::Sign(mldsa::Set::MlDsa65) => {
            hkdf_sha256(salt, dkek, b"pico2hsm ML-DSA-65 key wrap", k_out)
        }
        Kind::Sign(mldsa::Set::MlDsa87) => {
            hkdf_sha384(salt, dkek, b"pico2hsm ML-DSA-87 key wrap", k_out)
        }
        Kind::Kem(mlkem::Set::MlKem768) => {
            hkdf_sha384(salt, dkek, b"pico2hsm ML-KEM-768 key wrap", k_out)
        }
        Kind::Kem(mlkem::Set::MlKem1024) => {
            hkdf_sha384(salt, dkek, b"pico2hsm ML-KEM-1024 key wrap", k_out)
        }
    }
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
    let kind = Kind::from_algo(key.algorithm as u8)
        .filter(|k| k.key_type() == key.key_type && k.seed_len() == key.private_key.len())
        .ok_or(DkekError::UnsupportedKey)?;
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
    out.extend_from_slice(&[kind.algo(), VERSION])
        .map_err(fail)?;
    out.extend_from_slice(&salt).map_err(fail)?;
    let len = plain.len().div_ceil(8) * 8 + 8;
    out.resize(HEADER + len, 0).map_err(fail)?;
    kek(kind, dkek, &salt)?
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
    let kind = kind(blob).ok_or(bad)?;
    let (head, wrapped) = blob.split_at_checked(HEADER).ok_or(bad)?;
    if !bool::from(kcv.ct_eq(&head[..8]))
        || head[9] != VERSION
        || wrapped.len() < 16
        || wrapped.len() > MAX_PLAIN + 8
        || wrapped.len() % 8 != 0
    {
        return Err(bad);
    }
    let mut buf = Zeroizing::new([0u8; MAX_PLAIN]);
    let plain = kek(kind, dkek, &head[10..])?
        .unwrap_with_padding(wrapped, &mut buf[..wrapped.len() - 8])
        .map_err(|_| bad)?;
    let (seed, rest) = plain.split_at_checked(kind.seed_len()).ok_or(bad)?;
    let (&flags, policy) = rest.split_first().ok_or(bad)?;
    out.policy = KeyPolicy::decode(policy).map_err(|_| bad)?;
    out.private_key.clear();
    out.private_key.extend_from_slice(seed).map_err(|_| bad)?;
    out.public_key.clear();
    out.key_type = kind.key_type();
    out.algorithm = kind.algorithm();
    out.key_flags = flags;
    Ok(flags)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::protocol::sc_hsm::FwRng;
    use pico2hsm_core::key::AppletId;

    fn empty() -> KeyObject {
        KeyObject::new(
            crate::security::key_management::KeyType::Generic,
            1,
            AppletId::ScHsm,
            crate::security::key_management::AlgorithmId::AesGcm,
        )
    }

    fn key(algo: u8) -> KeyObject {
        let kind = Kind::from_algo(algo).unwrap();
        let mut key = empty();
        key.key_type = kind.key_type();
        key.algorithm = kind.algorithm();
        key.private_key.resize(kind.seed_len(), 7).unwrap();
        key.policy.algorithms.extend_from_slice(&[algo]).unwrap();
        key
    }

    #[test]
    fn a_backup_opens_only_unchanged_and_with_its_dkek() {
        for algo in KINDS {
            let mut key = key(algo);
            key.policy.domain = Some(0);
            let (dkek, kcv) = ([9; 32], [1; 8]);
            let blob: heapless::Vec<u8, 256> = wrap(&dkek, &kcv, &key, 5, &mut FwRng).unwrap();
            assert_eq!(kind(&blob), Kind::from_algo(algo));
            let again: heapless::Vec<u8, 256> = wrap(&dkek, &kcv, &key, 5, &mut FwRng).unwrap();
            assert_ne!(blob[HEADER..], again[HEADER..]);

            let mut back = empty();
            assert_eq!(unwrap(&dkek, &kcv, &blob, &mut back), Ok(5));
            assert_eq!(back.private_key, key.private_key);
            assert_eq!(back.policy, key.policy);
            assert_eq!(back.key_type, key.key_type);
            assert_eq!(back.algorithm, key.algorithm);

            for i in 0..blob.len() {
                let mut b = blob.clone();
                b[i] ^= 0x10;
                assert!(unwrap(&dkek, &kcv, &b, &mut empty()).is_err(), "{i}");
                assert!(unwrap(&dkek, &kcv, &blob[..i], &mut empty()).is_err());
            }
            // Nor as another kind of key.
            for other in KINDS.into_iter().filter(|o| *o != algo) {
                let mut b = blob.clone();
                b[8] = other;
                assert!(unwrap(&dkek, &kcv, &b, &mut empty()).is_err());
            }
            assert!(unwrap(&[8; 32], &kcv, &blob, &mut empty()).is_err());
        }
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
        for (algo, fixed) in KINDS.into_iter().zip(FIXED) {
            let blob: heapless::Vec<u8, 256> =
                wrap(&[9; 32], &[1; 8], &key(algo), 5, &mut Fixed).unwrap();
            let hex: std::string::String = blob.iter().map(|b| std::format!("{b:02x}")).collect();
            assert_eq!(hex, fixed);
        }
    }
    extern crate std;

    #[cfg(feature = "mlkem")]
    const KINDS: [u8; 4] = [0xD5, 0xD8, 0xDA, 0xDB];
    #[cfg(not(feature = "mlkem"))]
    const KINDS: [u8; 2] = [0xD5, 0xD8];
    /// From an independent implementation (Python, OpenSSL).
    const FIXED: [&str; 4] = [
        "0101010101010101d5024242424242424242424242424242424242424242424242424242424242424242d92da2d55a632a0be17d9a30c3fd317a75d2ccdb18cb9c861363af1b7c90fd6d1dbd0b2f17d31fcbd2bdcd3762fa8bcf",
        "0101010101010101d80242424242424242424242424242424242424242424242424242424242424242425ef7af8ab23da6d3756b4ba61d4476149043a4f80882c1cefcdaa530c60a155690aff20d40dc166fd573c8f7e8191d8f",
        "0101010101010101da024242424242424242424242424242424242424242424242424242424242424242dc9f3132365b7b4779d0b0dd536397571b2bc86532eeed2e45444f50fabbb4a6b1325115add6dc171b5fa571f8c8a79f854e44182ca5a9b8c9b4093c6a05ee4e4078c695008c90e1aedc544f631eec91",
        "0101010101010101db02424242424242424242424242424242424242424242424242424242424242424230c7366a04b0f57ff8239d90c475e46e861fe7377195558bcea62f474af01ef06c8eecd6e1e6a5261e9bffa46f70a2e03e9cea77c3bfc6975288241b65533a30ebf7c4ea399f1d5de9a44fd996b4a336",
    ];
}
