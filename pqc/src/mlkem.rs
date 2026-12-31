//! ML-KEM-768 and ML-KEM-1024 (FIPS 203) over
//! [mlkem-native](https://github.com/pq-code-package/mlkem-native).
//!
//! A private key is its seed `d || z` (64 bytes); every operation expands
//! it into the decapsulation key (2400 or 3168 bytes) on the stack and wipes
//! that before returning.  The caller supplies all randomness.

use zeroize::Zeroizing;

pub const SEED_LEN: usize = 64;
/// Length of the shared secret, for either set.
pub const SECRET_LEN: usize = 32;
/// Length of the randomness for one encapsulation.
pub const RND_LEN: usize = 32;

/// The parameter set.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Set {
    MlKem768,
    MlKem1024,
}

pub const MAX_EK_LEN: usize = Set::MlKem1024.ek_len();
pub const MAX_CT_LEN: usize = Set::MlKem1024.ct_len();
const MAX_DK_LEN: usize = 3168;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Error {
    /// A key or ciphertext of another length.
    BadLength,
    /// FIPS 203, 7.2: not an encoded key.
    BadKey,
    /// The library failed.
    Failed,
}

impl Set {
    pub const ALL: [Set; 2] = [Set::MlKem768, Set::MlKem1024];

    /// Length of the encapsulation (public) key.
    pub const fn ek_len(self) -> usize {
        match self {
            Set::MlKem768 => 1184,
            Set::MlKem1024 => 1568,
        }
    }

    /// Length of the ciphertext.
    pub const fn ct_len(self) -> usize {
        match self {
            Set::MlKem768 => 1088,
            Set::MlKem1024 => 1568,
        }
    }

    /// DER value of id-alg-ml-kem-768 / -1024, 2.16.840.1.101.3.4.4.2 / .3.
    pub const fn oid(self) -> &'static [u8] {
        match self {
            Set::MlKem768 => &[0x60, 0x86, 0x48, 0x01, 0x65, 0x03, 0x04, 0x04, 0x02],
            Set::MlKem1024 => &[0x60, 0x86, 0x48, 0x01, 0x65, 0x03, 0x04, 0x04, 0x03],
        }
    }

    pub const fn name(self) -> &'static str {
        match self {
            Set::MlKem768 => "ML-KEM-768",
            Set::MlKem1024 => "ML-KEM-1024",
        }
    }

    /// The set whose encapsulation keys have this length.
    pub fn of_public_key(len: usize) -> Option<Set> {
        Self::ALL.into_iter().find(|s| s.ek_len() == len)
    }
}

mod c {
    extern "C" {
        pub fn p2hsm_mlkem768_keypair_derand(ek: *mut u8, dk: *mut u8, seed: *const u8) -> i32;
        pub fn p2hsm_mlkem1024_keypair_derand(ek: *mut u8, dk: *mut u8, seed: *const u8) -> i32;
        pub fn p2hsm_mlkem768_enc_derand(
            ct: *mut u8,
            ss: *mut u8,
            ek: *const u8,
            m: *const u8,
        ) -> i32;
        pub fn p2hsm_mlkem1024_enc_derand(
            ct: *mut u8,
            ss: *mut u8,
            ek: *const u8,
            m: *const u8,
        ) -> i32;
        pub fn p2hsm_mlkem768_dec(ss: *mut u8, ct: *const u8, dk: *const u8) -> i32;
        pub fn p2hsm_mlkem1024_dec(ss: *mut u8, ct: *const u8, dk: *const u8) -> i32;
        pub fn p2hsm_mlkem768_check_pk(ek: *const u8) -> i32;
        pub fn p2hsm_mlkem1024_check_pk(ek: *const u8) -> i32;
    }
}

fn expand(
    set: Set,
    seed: &[u8; SEED_LEN],
    ek: &mut [u8],
    dk: &mut [u8; MAX_DK_LEN],
) -> Result<(), Error> {
    if ek.len() != set.ek_len() {
        return Err(Error::BadLength);
    }
    // SAFETY: `ek` has the set's length, `dk` the longest of any set.
    let r = unsafe {
        let (ek, dk, seed) = (ek.as_mut_ptr(), dk.as_mut_ptr(), seed.as_ptr());
        match set {
            Set::MlKem768 => c::p2hsm_mlkem768_keypair_derand(ek, dk, seed),
            Set::MlKem1024 => c::p2hsm_mlkem1024_keypair_derand(ek, dk, seed),
        }
    };
    if r == 0 {
        Ok(())
    } else {
        Err(Error::Failed)
    }
}

/// The encapsulation key of `seed`.
pub fn public_key(set: Set, seed: &[u8; SEED_LEN], ek: &mut [u8]) -> Result<(), Error> {
    let mut dk = Zeroizing::new([0u8; MAX_DK_LEN]);
    expand(set, seed, ek, &mut dk)
}

/// FIPS 203's check of an encapsulation key: length and coefficient range.
pub fn check_public_key(set: Set, ek: &[u8]) -> Result<(), Error> {
    if ek.len() != set.ek_len() {
        return Err(Error::BadLength);
    }
    // SAFETY: `ek` has the set's length.
    let r = unsafe {
        match set {
            Set::MlKem768 => c::p2hsm_mlkem768_check_pk(ek.as_ptr()),
            Set::MlKem1024 => c::p2hsm_mlkem1024_check_pk(ek.as_ptr()),
        }
    };
    if r == 0 {
        Ok(())
    } else {
        Err(Error::BadKey)
    }
}

/// Make a shared secret for the holder of `ek`.  `m` has to be fresh random
/// data: whoever knows it knows the secret.
pub fn encapsulate(
    set: Set,
    ek: &[u8],
    m: &[u8; RND_LEN],
    ct: &mut [u8],
) -> Result<Zeroizing<[u8; SECRET_LEN]>, Error> {
    check_public_key(set, ek)?;
    if ct.len() != set.ct_len() {
        return Err(Error::BadLength);
    }
    let mut k = Zeroizing::new([0u8; SECRET_LEN]);
    // SAFETY: both have the set's length.
    let r = unsafe {
        let (ct, k, ek, m) = (ct.as_mut_ptr(), k.as_mut_ptr(), ek.as_ptr(), m.as_ptr());
        match set {
            Set::MlKem768 => c::p2hsm_mlkem768_enc_derand(ct, k, ek, m),
            Set::MlKem1024 => c::p2hsm_mlkem1024_enc_derand(ct, k, ek, m),
        }
    };
    if r == 0 {
        Ok(k)
    } else {
        Err(Error::Failed)
    }
}

/// The shared secret in `ct`.  A ciphertext that was not made for this key
/// gives an unrelated secret and no error (FIPS 203's implicit rejection).
pub fn decapsulate(
    set: Set,
    seed: &[u8; SEED_LEN],
    ct: &[u8],
) -> Result<Zeroizing<[u8; SECRET_LEN]>, Error> {
    if ct.len() != set.ct_len() {
        return Err(Error::BadLength);
    }
    let mut dk = Zeroizing::new([0u8; MAX_DK_LEN]);
    let mut ek = [0u8; MAX_EK_LEN];
    expand(set, seed, &mut ek[..set.ek_len()], &mut dk)?;
    let mut k = Zeroizing::new([0u8; SECRET_LEN]);
    // SAFETY: `ct` has the set's length, `dk` the longest of any set.
    let r = unsafe {
        let (k, ct, dk) = (k.as_mut_ptr(), ct.as_ptr(), dk.as_ptr());
        match set {
            Set::MlKem768 => c::p2hsm_mlkem768_dec(k, ct, dk),
            Set::MlKem1024 => c::p2hsm_mlkem1024_dec(k, ct, dk),
        }
    };
    if r == 0 {
        Ok(k)
    } else {
        Err(Error::Failed)
    }
}
