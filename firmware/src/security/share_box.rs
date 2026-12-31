//! A DKEK share, encrypted for one holder, or for the device that restores.
//!
//! ```text
//! recipient key: EC point | ML-KEM encapsulation key
//! sealed share:  "P2KE" | version | EC point | ML-KEM ciphertext
//!                | KWP(K, share) (64)
//! K = HKDF(salt = H(recipient key | sealed share up to KWP),
//!          Z(ECDH) | Z(ML-KEM), label)
//! ```
//!
//! | Version | Curve | ML-KEM | Hash | Label | Key | Sealed share |
//! |---|---|---|---|---|---|---|
//! | 1 | P-256 | 768 | SHA-256 | `pico2hsm share` | 1249 bytes | 1222 bytes |
//! | 2 | P-384 | 1024 | SHA-384 | `pico2hsm share 2` | 1665 bytes | 1734 bytes |
//!
//! New keys should be version 2.  Version 1 stays for the keys that holders
//! already have.  The length of a recipient key tells its version.
//!
//! Both key agreements have to be broken to open a share: ECDH (SP 800-56A)
//! with a key made for this one share, and ML-KEM (FIPS 203), combined as SP
//! 800-56C allows.  The salt ties K to both keys and to all that goes in
//! clear.  Nothing here says who the recipient is: whoever runs the ceremony
//! has to know that each key came from its holder.

use aes_kw::KekAes256;
use pico2hsm_core::error::CryptoError;
use pico2hsm_core::key::KeyType;
use pico2hsm_pqc::mlkem;
use pico2hsm_pqc::shamir::SHARE_LEN;
use sha2::{Digest, Sha256, Sha384};
use zeroize::{Zeroize, Zeroizing};

use crate::crypto::{asymmetric, kdf};

const MAGIC: [u8; 4] = *b"P2KE";
const HEAD: usize = MAGIC.len() + 1;
const WRAPPED: usize = SHARE_LEN + 8;
const MAX_FIELD: usize = 48;

pub const MAX_RECIPIENT_LEN: usize = Version::V2.recipient_len();
pub const MAX_SEALED_LEN: usize = Version::V2.sealed_len();

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum Version {
    V1 = 1,
    V2 = 2,
}

impl Version {
    /// Version 1 uses P-256, so only with `deprecated-algorithms`.
    pub const fn in_use(self) -> bool {
        crate::crypto::DEPRECATED || matches!(self, Self::V2)
    }

    const fn curve(self) -> KeyType {
        match self {
            Self::V1 => KeyType::EcPrivateP256,
            Self::V2 => KeyType::EcPrivateP384,
        }
    }

    const fn kem(self) -> mlkem::Set {
        match self {
            Self::V1 => mlkem::Set::MlKem768,
            Self::V2 => mlkem::Set::MlKem1024,
        }
    }

    /// Bytes of a coordinate, a private key and the ECDH result.
    const fn field(self) -> usize {
        match self {
            Self::V1 => 32,
            Self::V2 => 48,
        }
    }

    const fn point(self) -> usize {
        1 + 2 * self.field()
    }

    pub const fn recipient_len(self) -> usize {
        self.point() + self.kem().ek_len()
    }

    const fn clear_len(self) -> usize {
        HEAD + self.point() + self.kem().ct_len()
    }

    pub const fn sealed_len(self) -> usize {
        self.clear_len() + WRAPPED
    }
}

/// A recipient key, checked.
pub struct Recipient<'a> {
    raw: &'a [u8],
    version: Version,
}

impl Recipient<'_> {
    pub fn version(&self) -> Version {
        self.version
    }
}

/// Check a recipient key: the length, that the point is on the curve, and
/// FIPS 203's check of the ML-KEM part.
#[inline(never)]
pub fn recipient(raw: &[u8]) -> Result<Recipient<'_>, CryptoError> {
    let version = [Version::V1, Version::V2]
        .into_iter()
        .find(|v| v.recipient_len() == raw.len())
        .filter(|v| v.in_use())
        .ok_or(CryptoError::WrongKeyLength)?;
    let (point, ek) = raw.split_at(version.point());
    if point[0] != 0x04 {
        return Err(CryptoError::WrongKeyLength);
    }
    let on_curve = match version {
        Version::V1 => p256::PublicKey::from_sec1_bytes(point).is_ok(),
        Version::V2 => p384::PublicKey::from_sec1_bytes(point).is_ok(),
    };
    if !on_curve || mlkem::check_public_key(version.kem(), ek).is_err() {
        return Err(CryptoError::EcdhFailure);
    }
    Ok(Recipient { raw, version })
}

fn wrap_key(
    version: Version,
    ecdh: &[u8],
    kem: &[u8; mlkem::SECRET_LEN],
    recipient: &[u8],
    clear: &[u8],
) -> Result<KekAes256, CryptoError> {
    let mut z = Zeroizing::new([0u8; MAX_FIELD + mlkem::SECRET_LEN]);
    let n = version.field();
    if ecdh.len() != n {
        return Err(CryptoError::WrongKeyLength);
    }
    z[..n].copy_from_slice(ecdh);
    z[n..n + kem.len()].copy_from_slice(kem);
    let z = &z[..n + kem.len()];
    let mut k = Zeroizing::new([0u8; 32]);
    match version {
        Version::V1 => {
            let salt = Sha256::new()
                .chain_update(recipient)
                .chain_update(clear)
                .finalize();
            kdf::hkdf_sha256(&salt, z, b"pico2hsm share", &mut k[..])?;
        }
        Version::V2 => {
            let salt = Sha384::new()
                .chain_update(recipient)
                .chain_update(clear)
                .finalize();
            kdf::hkdf_sha384(&salt, z, b"pico2hsm share 2", &mut k[..])?;
        }
    }
    Ok(KekAes256::from(*k))
}

/// Encrypt `share` into `out`, which has the version's `sealed_len`.
#[inline(never)]
pub fn seal(
    to: &Recipient<'_>,
    share: &[u8; SHARE_LEN],
    rng: &mut (impl rand_core::CryptoRng + rand_core::RngCore),
    out: &mut [u8],
) -> Result<(), CryptoError> {
    let v = to.version;
    if out.len() != v.sealed_len() {
        return Err(CryptoError::WrongKeyLength);
    }
    let (point, ek) = to.raw.split_at(v.point());
    let (clear, wrapped) = out.split_at_mut(v.clear_len());
    let (head, body) = clear.split_at_mut(HEAD);
    head[..MAGIC.len()].copy_from_slice(&MAGIC);
    head[MAGIC.len()] = v as u8;
    let (once_point, ct) = body.split_at_mut(v.point());

    let mut once = asymmetric::generate_ec_keypair(v.curve(), rng)?;
    let ecdh = asymmetric::ecdh_agree(v.curve(), &once.private_key, point);
    once.private_key.zeroize();
    let ecdh = Zeroizing::new(ecdh?);
    once_point.copy_from_slice(&once.public_key);

    let mut m = Zeroizing::new([0u8; mlkem::RND_LEN]);
    rng.fill_bytes(&mut m[..]);
    let kem = mlkem::encapsulate(v.kem(), ek, &m, ct).map_err(|_| CryptoError::EcdhFailure)?;

    wrap_key(v, &ecdh, &kem, to.raw, clear)?
        .wrap_with_padding(share, wrapped)
        .map_err(|_| CryptoError::EcdhFailure)?;
    Ok(())
}

/// The key a restoring device makes for one session.
pub struct RestoreKey {
    version: Version,
    ec: Zeroizing<[u8; MAX_FIELD]>,
    kem: Zeroizing<[u8; mlkem::SEED_LEN]>,
    public: [u8; MAX_RECIPIENT_LEN],
}

impl RestoreKey {
    #[inline(never)]
    pub fn new(
        version: Version,
        rng: &mut (impl rand_core::CryptoRng + rand_core::RngCore),
    ) -> Result<Self, CryptoError> {
        let mut key = RestoreKey {
            version,
            ec: Zeroizing::new([0; MAX_FIELD]),
            kem: Zeroizing::new([0; mlkem::SEED_LEN]),
            public: [0; MAX_RECIPIENT_LEN],
        };
        let mut pair = asymmetric::generate_ec_keypair(version.curve(), rng)?;
        key.ec[..version.field()].copy_from_slice(&pair.private_key);
        pair.private_key.zeroize();
        rng.fill_bytes(&mut key.kem[..]);
        let (point, ek) = key.public[..version.recipient_len()].split_at_mut(version.point());
        point.copy_from_slice(&pair.public_key);
        let failed = |_| CryptoError::EcdhFailure;
        mlkem::public_key(version.kem(), &key.kem, ek).map_err(failed)?;
        // Pair-wise consistency (the EC pair had its own).
        let mut ct = [0u8; mlkem::MAX_CT_LEN];
        let ct = &mut ct[..version.kem().ct_len()];
        let k = mlkem::encapsulate(version.kem(), ek, &[0x5A; 32], ct).map_err(failed)?;
        let again = mlkem::decapsulate(version.kem(), &key.kem, ct).map_err(failed)?;
        if *again != *k {
            crate::crypto::selftest::fail(crate::crypto::selftest::Test::KeyPair);
            return Err(CryptoError::EcdhFailure);
        }
        Ok(key)
    }

    pub fn public(&self) -> &[u8] {
        &self.public[..self.version.recipient_len()]
    }

    /// Decrypt a share sealed for this key.
    #[inline(never)]
    pub fn open(&self, sealed: &[u8]) -> Result<Zeroizing<[u8; SHARE_LEN]>, CryptoError> {
        let v = self.version;
        if sealed.len() != v.sealed_len()
            || sealed[..MAGIC.len()] != MAGIC
            || sealed[MAGIC.len()] != v as u8
        {
            return Err(CryptoError::WrongKeyLength);
        }
        let (clear, wrapped) = sealed.split_at(v.clear_len());
        let (point, ct) = clear[HEAD..].split_at(v.point());
        let ec = &self.ec[..v.field()];
        let ecdh = Zeroizing::new(asymmetric::ecdh_agree(v.curve(), ec, point)?);
        let kem =
            mlkem::decapsulate(v.kem(), &self.kem, ct).map_err(|_| CryptoError::EcdhFailure)?;
        let mut share = Zeroizing::new([0u8; SHARE_LEN]);
        let len = wrap_key(v, &ecdh, &kem, self.public(), clear)?
            .unwrap_with_padding(wrapped, &mut share[..])
            .map_err(|_| CryptoError::EcdhFailure)?
            .len();
        if len != SHARE_LEN {
            return Err(CryptoError::EcdhFailure);
        }
        Ok(share)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::protocol::sc_hsm::FwRng;

    const SHARE: [u8; SHARE_LEN] = [0xA7; SHARE_LEN];

    fn in_use() -> impl Iterator<Item = Version> {
        [Version::V1, Version::V2]
            .into_iter()
            .filter(|v| v.in_use())
    }

    #[cfg(not(feature = "deprecated-algorithms"))]
    #[test]
    fn no_new_p256_shares() {
        assert!(RestoreKey::new(Version::V1, &mut FwRng).is_err());
        // A good key of version 1, with p256 and ML-KEM's own code.
        let mut raw = [0u8; Version::V1.recipient_len()];
        let (point, ek) = raw.split_at_mut(65);
        let sk = p256::SecretKey::from_slice(&[7; 32]).unwrap();
        use p256::elliptic_curve::sec1::ToSec1Point;
        point.copy_from_slice(sk.public_key().to_sec1_point(false).as_bytes());
        mlkem::public_key(mlkem::Set::MlKem768, &[7; 64], ek).unwrap();
        assert!(recipient(&raw).is_err());
    }

    #[test]
    fn only_its_recipient_opens_a_share() {
        assert_eq!(
            (Version::V1.recipient_len(), Version::V1.sealed_len()),
            (1249, 1222)
        );
        assert_eq!((MAX_RECIPIENT_LEN, MAX_SEALED_LEN), (1665, 1734));
        for v in in_use() {
            let [a, b] = [(); 2].map(|()| RestoreKey::new(v, &mut FwRng).unwrap());
            let mut s = [0u8; MAX_SEALED_LEN];
            let s = &mut s[..v.sealed_len()];
            seal(&recipient(a.public()).unwrap(), &SHARE, &mut FwRng, s).unwrap();
            assert!(!s.windows(8).any(|w| w == [0xA7; 8]));
            assert_eq!(*a.open(s).unwrap(), SHARE);
            assert!(b.open(s).is_err());
            // Any change is noticed, wherever it is.
            for at in (0..s.len()).step_by(41).chain([4, s.len() - 1]) {
                s[at] ^= 1;
                assert!(a.open(s).is_err(), "byte {at}");
                s[at] ^= 1;
            }
            assert!(a.open(&s[1..]).is_err());
            assert!(a.open(s).is_ok());
        }
    }

    #[test]
    fn bad_recipient_keys_are_refused() {
        for v in in_use() {
            let key = RestoreKey::new(v, &mut FwRng).unwrap();
            let good = key.public();
            assert_eq!(recipient(good).unwrap().version(), v);
            assert!(recipient(&good[..good.len() - 1]).is_err());
            let mut bad = key.public;
            let bad = &mut bad[..good.len()];
            bad[40] ^= 1;
            assert!(recipient(bad).is_err(), "off the curve");
            bad.copy_from_slice(good);
            // A coefficient above q: FIPS 203, 7.2.
            bad[v.point()..v.point() + 3].copy_from_slice(&[0xFF; 3]);
            assert!(recipient(bad).is_err());
        }
    }
}
