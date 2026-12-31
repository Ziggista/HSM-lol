//! ML-DSA-65 and ML-DSA-87 (FIPS 204) over
//! [mldsa-native](https://github.com/pq-code-package/mldsa-native).
//!
//! The device stores the FIPS 204 seed ξ (32 bytes) for either.  Every
//! operation expands it into the private key (4032 or 4896 bytes) on the
//! stack and wipes that before returning.

use zeroize::Zeroizing;

pub const SEED_LEN: usize = 32;
/// Length of the external message representative µ.
pub const MU_LEN: usize = 64;
pub const RND_LEN: usize = 32;

/// The parameter set.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Set {
    MlDsa65,
    MlDsa87,
}

pub const MAX_PK_LEN: usize = Set::MlDsa87.pk_len();
pub const MAX_SIG_LEN: usize = Set::MlDsa87.sig_len();
const MAX_SK_LEN: usize = 4896;

impl Set {
    pub const ALL: [Set; 2] = [Set::MlDsa65, Set::MlDsa87];

    pub const fn pk_len(self) -> usize {
        match self {
            Set::MlDsa65 => 1952,
            Set::MlDsa87 => 2592,
        }
    }

    pub const fn sig_len(self) -> usize {
        match self {
            Set::MlDsa65 => 3309,
            Set::MlDsa87 => 4627,
        }
    }

    /// DER value of id-ml-dsa-65 / -87, 2.16.840.1.101.3.4.3.18 / .19.
    pub const fn oid(self) -> &'static [u8] {
        match self {
            Set::MlDsa65 => &[0x60, 0x86, 0x48, 0x01, 0x65, 0x03, 0x04, 0x03, 0x12],
            Set::MlDsa87 => &[0x60, 0x86, 0x48, 0x01, 0x65, 0x03, 0x04, 0x03, 0x13],
        }
    }

    pub const fn name(self) -> &'static str {
        match self {
            Set::MlDsa65 => "ML-DSA-65",
            Set::MlDsa87 => "ML-DSA-87",
        }
    }

    /// The set whose public keys have this length.
    pub fn of_public_key(len: usize) -> Option<Set> {
        Self::ALL.into_iter().find(|s| s.pk_len() == len)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Error {
    /// Context string longer than 255 bytes.
    BadContext,
    /// A key or signature buffer of another parameter set.
    BadLength,
    /// The library failed, or the new signature did not verify (a fault).
    Failed,
}

/// What to sign.
#[derive(Clone, Copy)]
pub enum Message<'a> {
    /// Pure ML-DSA: the message and its context string.
    Pure { msg: &'a [u8], ctx: &'a [u8] },
    /// µ, computed by the host for messages too long for one command.
    /// The device can't tell what it signs.
    ExternalMu(&'a [u8; MU_LEN]),
}

type Keypair = unsafe extern "C" fn(*mut u8, *mut u8, *const u8) -> i32;
/// sig, m, mlen, pre, prelen, rnd, sk, externalmu
type Sign = unsafe extern "C" fn(
    *mut u8,
    *const u8,
    usize,
    *const u8,
    usize,
    *const u8,
    *const u8,
    i32,
) -> i32;
/// sig, m, mlen, pre, prelen, pk, externalmu
type Verify =
    unsafe extern "C" fn(*const u8, *const u8, usize, *const u8, usize, *const u8, i32) -> i32;

mod c {
    extern "C" {
        pub fn p2hsm_mldsa65_keypair_internal(pk: *mut u8, sk: *mut u8, seed: *const u8) -> i32;
        pub fn p2hsm_mldsa87_keypair_internal(pk: *mut u8, sk: *mut u8, seed: *const u8) -> i32;
        pub fn p2hsm_mldsa65_signature_internal(
            sig: *mut u8,
            m: *const u8,
            mlen: usize,
            pre: *const u8,
            prelen: usize,
            rnd: *const u8,
            sk: *const u8,
            externalmu: i32,
        ) -> i32;
        pub fn p2hsm_mldsa87_signature_internal(
            sig: *mut u8,
            m: *const u8,
            mlen: usize,
            pre: *const u8,
            prelen: usize,
            rnd: *const u8,
            sk: *const u8,
            externalmu: i32,
        ) -> i32;
        pub fn p2hsm_mldsa65_verify_internal(
            sig: *const u8,
            m: *const u8,
            mlen: usize,
            pre: *const u8,
            prelen: usize,
            pk: *const u8,
            externalmu: i32,
        ) -> i32;
        pub fn p2hsm_mldsa87_verify_internal(
            sig: *const u8,
            m: *const u8,
            mlen: usize,
            pre: *const u8,
            prelen: usize,
            pk: *const u8,
            externalmu: i32,
        ) -> i32;
    }
}

fn expand(
    set: Set,
    seed: &[u8; SEED_LEN],
    pk: &mut [u8],
    sk: &mut [u8; MAX_SK_LEN],
) -> Result<(), Error> {
    if pk.len() != set.pk_len() {
        return Err(Error::BadLength);
    }
    let f: Keypair = match set {
        Set::MlDsa65 => c::p2hsm_mldsa65_keypair_internal,
        Set::MlDsa87 => c::p2hsm_mldsa87_keypair_internal,
    };
    // SAFETY: `pk` has the set's length, `sk` the longest of any set.
    match unsafe { f(pk.as_mut_ptr(), sk.as_mut_ptr(), seed.as_ptr()) } {
        0 => Ok(()),
        _ => Err(Error::Failed),
    }
}

/// The public key of `seed` (ML-DSA.KeyGen_internal).
pub fn public_key(set: Set, seed: &[u8; SEED_LEN], pk: &mut [u8]) -> Result<(), Error> {
    let mut sk = Zeroizing::new([0u8; MAX_SK_LEN]);
    expand(set, seed, pk, &mut sk)
}

/// The FIPS 204 prefix `0 || len(ctx) || ctx`, and its length.
fn prefix(ctx: &[u8]) -> Result<([u8; 257], usize), Error> {
    let len = u8::try_from(ctx.len()).map_err(|_| Error::BadContext)?;
    let mut pre = [0u8; 257];
    pre[1] = len;
    pre[2..2 + ctx.len()].copy_from_slice(ctx);
    Ok((pre, 2 + ctx.len()))
}

/// Sign with the key of `seed`.  `rnd` is fresh random data (hedged
/// signing) or zeros (deterministic).  The signature is verified before it
/// is released, so a fault during signing can't leak the key through a bad
/// signature; on any error `sig` is zeroed.
pub fn sign(
    set: Set,
    seed: &[u8; SEED_LEN],
    message: Message<'_>,
    rnd: &[u8; RND_LEN],
    sig: &mut [u8],
) -> Result<(), Error> {
    let r = sign_inner(set, seed, message, rnd, sig);
    if r.is_err() {
        sig.fill(0);
    }
    r
}

fn sign_inner(
    set: Set,
    seed: &[u8; SEED_LEN],
    message: Message<'_>,
    rnd: &[u8; RND_LEN],
    sig: &mut [u8],
) -> Result<(), Error> {
    if sig.len() != set.sig_len() {
        return Err(Error::BadLength);
    }
    let mut pk = [0u8; MAX_PK_LEN];
    let pk = &mut pk[..set.pk_len()];
    {
        let mut sk = Zeroizing::new([0u8; MAX_SK_LEN]);
        expand(set, seed, pk, &mut sk)?;
        let (pre, pre_len, m, ext) = match message {
            Message::Pure { msg, ctx } => {
                let (p, n) = prefix(ctx)?;
                (p, n, msg, 0)
            }
            Message::ExternalMu(mu) => ([0u8; 257], 0, &mu[..], 1),
        };
        let f: Sign = match set {
            Set::MlDsa65 => c::p2hsm_mldsa65_signature_internal,
            Set::MlDsa87 => c::p2hsm_mldsa87_signature_internal,
        };
        // SAFETY: `sig` has the set's length, `sk` the longest of any set;
        // `m` and `pre` are valid for the lengths given.
        let r = unsafe {
            f(
                sig.as_mut_ptr(),
                m.as_ptr(),
                m.len(),
                pre.as_ptr(),
                pre_len,
                rnd.as_ptr(),
                sk.as_ptr(),
                ext,
            )
        };
        if r != 0 {
            return Err(Error::Failed);
        }
    }
    if verify(set, pk, message, sig) {
        Ok(())
    } else {
        Err(Error::Failed)
    }
}

/// Whether `sig` is a valid signature.  False for a key or signature of
/// another length.
pub fn verify(set: Set, pk: &[u8], message: Message<'_>, sig: &[u8]) -> bool {
    if pk.len() != set.pk_len() || sig.len() != set.sig_len() {
        return false;
    }
    let (pre, pre_len, m, ext) = match message {
        Message::Pure { msg, ctx } => match prefix(ctx) {
            Ok((p, n)) => (p, n, msg, 0),
            Err(_) => return false,
        },
        Message::ExternalMu(mu) => ([0u8; 257], 0, &mu[..], 1),
    };
    let f: Verify = match set {
        Set::MlDsa65 => c::p2hsm_mldsa65_verify_internal,
        Set::MlDsa87 => c::p2hsm_mldsa87_verify_internal,
    };
    // SAFETY: lengths checked above; `m` and `pre` as given.
    unsafe {
        f(
            sig.as_ptr(),
            m.as_ptr(),
            m.len(),
            pre.as_ptr(),
            pre_len,
            pk.as_ptr(),
            ext,
        ) == 0
    }
}
