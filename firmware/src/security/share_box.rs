//! A DKEK share, encrypted for one holder, or for the device that restores.
//!
//! ```text
//! recipient key: P-256 point (65) | ML-KEM-768 encapsulation key (1184)
//! sealed share:  "P2KE" | 01 | P-256 point (65) | ML-KEM ciphertext (1088)
//!                | KWP(K, share) (64)
//! K = HKDF-SHA256(salt = SHA-256(recipient key | sealed share up to KWP),
//!                 Z(ECDH) | Z(ML-KEM), "pico2hsm share")
//! ```
//!
//! Both key agreements have to be broken to open a share: P-256 (SP
//! 800-56A) with a key made for this one share, and ML-KEM (FIPS 203),
//! combined as SP 800-56C allows.  The salt ties K to both keys and to all
//! that goes in clear.  Nothing here says who the recipient is: whoever runs
//! the ceremony has to know that each key came from its holder.

use aes_kw::KekAes256;
use ml_kem::kem::{Decapsulate, KeyExport};
use ml_kem::ml_kem_768::{Ciphertext, DecapsulationKey, EncapsulationKey};
use pico2hsm_core::error::CryptoError;
use pico2hsm_core::key::KeyType;
use pico2hsm_pqc::shamir::SHARE_LEN;
use sha2::{Digest, Sha256};
use zeroize::Zeroizing;

use crate::crypto::{asymmetric, kdf};

const POINT: usize = 65;
const EK: usize = 1184;
const CT: usize = 1088;
const HEAD: usize = 5;
const WRAPPED: usize = SHARE_LEN + 8;
const MAGIC: [u8; HEAD] = *b"P2KE\x01";
const INFO: &[u8] = b"pico2hsm share";
const CURVE: KeyType = KeyType::EcPrivateP256;

pub const RECIPIENT_LEN: usize = POINT + EK;
pub const SEALED_LEN: usize = HEAD + POINT + CT + WRAPPED;
const CLEAR: usize = SEALED_LEN - WRAPPED;

/// A recipient key, checked.
pub struct Recipient<'a> {
    raw: &'a [u8],
    kem: EncapsulationKey,
}

/// Check a recipient key: the length, that the point is on the curve, and
/// FIPS 203's check of the ML-KEM part.
#[inline(never)]
pub fn recipient(raw: &[u8]) -> Result<Recipient<'_>, CryptoError> {
    if raw.len() != RECIPIENT_LEN || raw[0] != 0x04 {
        return Err(CryptoError::WrongKeyLength);
    }
    p256::PublicKey::from_sec1_bytes(&raw[..POINT]).map_err(|_| CryptoError::EcdhFailure)?;
    let ek = raw[POINT..]
        .try_into()
        .map_err(|_| CryptoError::WrongKeyLength)?;
    let kem = EncapsulationKey::new(ek).map_err(|_| CryptoError::EcdhFailure)?;
    Ok(Recipient { raw, kem })
}

fn wrap_key(
    ecdh: &[u8],
    kem: &[u8],
    recipient: &[u8],
    clear: &[u8],
) -> Result<KekAes256, CryptoError> {
    let mut z = Zeroizing::new([0u8; 64]);
    if ecdh.len() != 32 || kem.len() != 32 {
        return Err(CryptoError::WrongKeyLength);
    }
    z[..32].copy_from_slice(ecdh);
    z[32..].copy_from_slice(kem);
    let salt = Sha256::new()
        .chain_update(recipient)
        .chain_update(clear)
        .finalize();
    let mut k = Zeroizing::new([0u8; 32]);
    kdf::hkdf_sha256(&salt, &z[..], INFO, &mut k[..])?;
    Ok(KekAes256::from(*k))
}

/// Encrypt `share` into `out`.
#[inline(never)]
pub fn seal(
    to: &Recipient<'_>,
    share: &[u8; SHARE_LEN],
    rng: &mut (impl rand_core::CryptoRng + rand_core::RngCore),
    out: &mut [u8; SEALED_LEN],
) -> Result<(), CryptoError> {
    let mut once = asymmetric::generate_ec_keypair(CURVE, rng)?;
    let ecdh = asymmetric::ecdh_agree(CURVE, &once.private_key, &to.raw[..POINT]);
    zeroize::Zeroize::zeroize(&mut once.private_key);
    let ecdh = Zeroizing::new(ecdh?);
    let mut m = Zeroizing::new([0u8; 32]);
    rng.fill_bytes(&mut m[..]);
    let (ct, kem) = to.kem.encapsulate_deterministic((&*m).into());
    let kem = Zeroizing::new(kem);

    let (clear, wrapped) = out.split_at_mut(CLEAR);
    clear[..HEAD].copy_from_slice(&MAGIC);
    clear[HEAD..HEAD + POINT].copy_from_slice(&once.public_key);
    clear[HEAD + POINT..].copy_from_slice(&ct);
    wrap_key(&ecdh, &kem[..], to.raw, clear)?
        .wrap_with_padding(share, wrapped)
        .map_err(|_| CryptoError::EcdhFailure)?;
    Ok(())
}

/// The key a restoring device makes for one session.
pub struct RestoreKey {
    ec: Zeroizing<[u8; 32]>,
    kem: Zeroizing<[u8; 64]>,
    public: [u8; RECIPIENT_LEN],
}

impl RestoreKey {
    #[inline(never)]
    pub fn new(
        rng: &mut (impl rand_core::CryptoRng + rand_core::RngCore),
    ) -> Result<Self, CryptoError> {
        let mut pair = asymmetric::generate_ec_keypair(CURVE, rng)?;
        let mut key = RestoreKey {
            ec: Zeroizing::new([0; 32]),
            kem: Zeroizing::new([0; 64]),
            public: [0; RECIPIENT_LEN],
        };
        key.ec.copy_from_slice(&pair.private_key);
        zeroize::Zeroize::zeroize(&mut pair.private_key);
        rng.fill_bytes(&mut key.kem[..]);
        key.public[..POINT].copy_from_slice(&pair.public_key);
        let dk = DecapsulationKey::from_seed((*key.kem).into());
        key.public[POINT..].copy_from_slice(&dk.encapsulation_key().to_bytes());
        // Pair-wise consistency (the P-256 pair had its own).
        let (ct, k) = dk
            .encapsulation_key()
            .encapsulate_deterministic(&[0x5A; 32].into());
        if dk.decapsulate(&ct) != k {
            crate::crypto::selftest::fail(crate::crypto::selftest::Test::KeyPair);
            return Err(CryptoError::EcdhFailure);
        }
        Ok(key)
    }

    pub fn public(&self) -> &[u8; RECIPIENT_LEN] {
        &self.public
    }

    /// Decrypt a share sealed for this key.
    #[inline(never)]
    pub fn open(&self, sealed: &[u8]) -> Result<Zeroizing<[u8; SHARE_LEN]>, CryptoError> {
        if sealed.len() != SEALED_LEN || sealed[..HEAD] != MAGIC {
            return Err(CryptoError::WrongKeyLength);
        }
        let (clear, wrapped) = sealed.split_at(CLEAR);
        let ecdh = Zeroizing::new(asymmetric::ecdh_agree(
            CURVE,
            &self.ec[..],
            &clear[HEAD..HEAD + POINT],
        )?);
        let ct: &Ciphertext = clear[HEAD + POINT..]
            .try_into()
            .map_err(|_| CryptoError::WrongKeyLength)?;
        let dk = DecapsulationKey::from_seed((*self.kem).into());
        let kem = Zeroizing::new(dk.decapsulate(ct));
        let mut share = Zeroizing::new([0u8; SHARE_LEN]);
        let len = wrap_key(&ecdh, &kem[..], &self.public, clear)?
            .unwrap_with_padding(wrapped, &mut share[..])
            .map_err(|_| CryptoError::EcdhFailure)?
            .len();
        if len != SHARE_LEN {
            return Err(CryptoError::EcdhFailure);
        }
        Ok(share)
    }
}

/// Known-answer test of ML-KEM-768: key from a seed, encapsulation with
/// fixed randomness, decapsulation, and rejection of a damaged ciphertext.
/// SHA-256 of `ek | ct | shared key`.
#[inline(never)]
pub fn mlkem_digest() -> Option<[u8; 32]> {
    let mut seed = [0u8; 64];
    for (i, b) in seed.iter_mut().enumerate() {
        *b = i as u8;
    }
    let dk = DecapsulationKey::from_seed(seed.into());
    let ek = dk.encapsulation_key();
    let (mut ct, k) = ek.encapsulate_deterministic(&[0x3C; 32].into());
    let digest = Sha256::new()
        .chain_update(ek.to_bytes())
        .chain_update(ct)
        .chain_update(k)
        .finalize();
    let good = dk.decapsulate(&ct) == k;
    ct[7] ^= 1;
    (good && dk.decapsulate(&ct) != k).then_some(digest.into())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::protocol::sc_hsm::FwRng;

    const SHARE: [u8; SHARE_LEN] = [0xA7; SHARE_LEN];

    #[test]
    fn only_its_recipient_opens_a_share() {
        let (a, b) = (
            RestoreKey::new(&mut FwRng).unwrap(),
            RestoreKey::new(&mut FwRng).unwrap(),
        );
        let mut s = [0u8; SEALED_LEN];
        seal(&recipient(a.public()).unwrap(), &SHARE, &mut FwRng, &mut s).unwrap();
        assert!(!s.windows(8).any(|w| w == [0xA7; 8]));
        assert_eq!(*a.open(&s).unwrap(), SHARE);
        assert!(b.open(&s).is_err());
        // Any change is noticed, wherever it is.
        for at in (0..SEALED_LEN).step_by(41).chain([SEALED_LEN - 1]) {
            s[at] ^= 1;
            assert!(a.open(&s).is_err(), "byte {at}");
            s[at] ^= 1;
        }
        assert!(a.open(&s[1..]).is_err());
        assert!(a.open(&s).is_ok());
    }

    #[test]
    fn bad_recipient_keys_are_refused() {
        let good = *RestoreKey::new(&mut FwRng).unwrap().public();
        assert!(recipient(&good).is_ok());
        assert!(recipient(&good[..RECIPIENT_LEN - 1]).is_err());
        let mut off_curve = good;
        off_curve[40] ^= 1;
        assert!(recipient(&off_curve).is_err());
        // A coefficient above q: FIPS 203, 7.2.
        let mut too_big = good;
        too_big[POINT..POINT + 3].copy_from_slice(&[0xFF; 3]);
        assert!(recipient(&too_big).is_err());
    }
}
