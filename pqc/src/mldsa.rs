//! ML-DSA-65 over [mldsa-native](https://github.com/pq-code-package/mldsa-native).
//!
//! The device stores the FIPS 204 seed ξ (32 bytes).  Every operation
//! expands it into the 4032-byte private key on the stack and wipes that
//! before returning.

use zeroize::Zeroizing;

pub const SEED_LEN: usize = 32;
pub const PK_LEN: usize = 1952;
pub const SK_LEN: usize = 4032;
pub const SIG_LEN: usize = 3309;
/// Length of the external message representative µ.
pub const MU_LEN: usize = 64;
pub const RND_LEN: usize = 32;

/// DER value of id-ml-dsa-65, 2.16.840.1.101.3.4.3.18.
pub const OID: &[u8] = &[0x60, 0x86, 0x48, 0x01, 0x65, 0x03, 0x04, 0x03, 0x12];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Error {
    /// Context string longer than 255 bytes.
    BadContext,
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

extern "C" {
    #[link_name = "p2hsm_mldsa65_keypair_internal"]
    fn c_keypair(pk: *mut u8, sk: *mut u8, seed: *const u8) -> i32;
    #[link_name = "p2hsm_mldsa65_signature_internal"]
    fn c_sign(
        sig: *mut u8,
        m: *const u8,
        mlen: usize,
        pre: *const u8,
        prelen: usize,
        rnd: *const u8,
        sk: *const u8,
        externalmu: i32,
    ) -> i32;
    #[link_name = "p2hsm_mldsa65_verify_internal"]
    fn c_verify(
        sig: *const u8,
        m: *const u8,
        mlen: usize,
        pre: *const u8,
        prelen: usize,
        pk: *const u8,
        externalmu: i32,
    ) -> i32;
}

fn expand(
    seed: &[u8; SEED_LEN],
    pk: &mut [u8; PK_LEN],
    sk: &mut [u8; SK_LEN],
) -> Result<(), Error> {
    // SAFETY: every buffer has the size the C prototype asks for.
    match unsafe { c_keypair(pk.as_mut_ptr(), sk.as_mut_ptr(), seed.as_ptr()) } {
        0 => Ok(()),
        _ => Err(Error::Failed),
    }
}

/// The public key of `seed` (ML-DSA.KeyGen_internal).
pub fn public_key(seed: &[u8; SEED_LEN], pk: &mut [u8; PK_LEN]) -> Result<(), Error> {
    let mut sk = Zeroizing::new([0u8; SK_LEN]);
    expand(seed, pk, &mut sk)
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
    seed: &[u8; SEED_LEN],
    message: Message<'_>,
    rnd: &[u8; RND_LEN],
    sig: &mut [u8; SIG_LEN],
) -> Result<(), Error> {
    let r = sign_inner(seed, message, rnd, sig);
    if r.is_err() {
        sig.fill(0);
    }
    r
}

fn sign_inner(
    seed: &[u8; SEED_LEN],
    message: Message<'_>,
    rnd: &[u8; RND_LEN],
    sig: &mut [u8; SIG_LEN],
) -> Result<(), Error> {
    let mut pk = [0u8; PK_LEN];
    {
        let mut sk = Zeroizing::new([0u8; SK_LEN]);
        expand(seed, &mut pk, &mut sk)?;
        let (pre, pre_len, m, ext) = match message {
            Message::Pure { msg, ctx } => {
                let (p, n) = prefix(ctx)?;
                (p, n, msg, 0)
            }
            Message::ExternalMu(mu) => ([0u8; 257], 0, &mu[..], 1),
        };
        // SAFETY: sizes as in the C prototype; `m` and `pre` are valid for
        // the lengths given.
        let r = unsafe {
            c_sign(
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
    if verify(&pk, message, sig) {
        Ok(())
    } else {
        Err(Error::Failed)
    }
}

/// Whether `sig` is a valid signature.
pub fn verify(pk: &[u8; PK_LEN], message: Message<'_>, sig: &[u8; SIG_LEN]) -> bool {
    let (pre, pre_len, m, ext) = match message {
        Message::Pure { msg, ctx } => match prefix(ctx) {
            Ok((p, n)) => (p, n, msg, 0),
            Err(_) => return false,
        },
        Message::ExternalMu(mu) => ([0u8; 257], 0, &mu[..], 1),
    };
    // SAFETY: sizes as in the C prototype.
    unsafe {
        c_verify(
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
