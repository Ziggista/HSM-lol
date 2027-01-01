//! Self-tests and the error state (FIPS 140-3, 7.10).
//!
//! - [`early`]: known-answer tests of what the key store needs (hashes,
//!   MACs, AES modes, KDFs, DRBG), before it opens.
//! - [`firmware_intact`]: the ML-DSA-87 signature over the firmware image.
//! - [`late`]: ECDSA, ECDH, ML-DSA, ML-KEM; on core1, before the first command.
//! - [`rsa_ready`]: RSA, before its first use (a signature takes long).
//!
//! The first failure puts the device in the error state: every command is
//! refused with [`SW_ERROR_STATE`] until a restart, whose self-tests must
//! pass.  A new key pair that fails its consistency check does the same.

use core::sync::atomic::{AtomicU32, AtomicU8, Ordering};

use pico2hsm_core::error::CryptoError;
use pico2hsm_core::key::{KeyId, KeyMaterial, KeyType};
#[cfg(feature = "mldsa")]
use pico2hsm_pqc::{mldsa, mlkem};
use sha2::{Digest, Sha256, Sha384, Sha512};

use super::{asymmetric, drbg::HmacDrbg, kdf, symmetric};

/// Every command in the error state.
pub const SW_ERROR_STATE: u16 = 0x6F5F;

/// What failed (the last byte of the status answer).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum Test {
    Sha = 1,
    Hmac,
    Kdf,
    AesGcm,
    AesCbc,
    AesCmac,
    AesKwp,
    Drbg,
    Ecdsa,
    Ecdh,
    MlDsa,
    Rsa,
    /// The firmware image does not match its signature, or has none.
    Firmware,
    /// A new key pair does not work.
    KeyPair,
    MlKem,
}

/// 0 = not all run yet, `PASSED`, or the failed test.
static STATE: AtomicU8 = AtomicU8::new(0);
const PASSED: u8 = 0xFF;
/// 0 = not run, 1 = passed.
static RSA: AtomicU8 = AtomicU8::new(0);
/// The firmware signature: 0 = not checked, 1 = good, 2 = absent (allowed
/// in development builds only).
static FIRMWARE: AtomicU8 = AtomicU8::new(0);
/// SHA-256 of the key of a good firmware signature.
static RELEASE_KEY: [AtomicU32; 8] = [const { AtomicU32::new(0) }; 8];

/// Enter the error state.
pub fn fail(test: Test) {
    // The first failure is the one reported.
    let _ = STATE.compare_exchange(0, test as u8, Ordering::SeqCst, Ordering::SeqCst);
    let _ = STATE.compare_exchange(PASSED, test as u8, Ordering::SeqCst, Ordering::SeqCst);
}

pub fn failed() -> bool {
    !matches!(STATE.load(Ordering::SeqCst), 0 | PASSED)
}

/// EXTRAS SELF-TEST STATUS: version, 1 = passed / 0 = failed, the failed
/// test, firmware signature (1 good, 2 absent), approved mode, and the
/// SHA-256 of the release key that made the firmware signature.
pub fn status() -> [u8; 37] {
    let s = STATE.load(Ordering::SeqCst);
    let mut out = [0; 37];
    out[..5].copy_from_slice(&[
        1,
        u8::from(s == PASSED),
        if failed() { s } else { 0 },
        FIRMWARE.load(Ordering::SeqCst),
        u8::from(cfg!(feature = "approved-mode")),
    ]);
    for (o, k) in out[5..].chunks_exact_mut(4).zip(&RELEASE_KEY) {
        o.copy_from_slice(&k.load(Ordering::SeqCst).to_be_bytes());
    }
    out
}

const fn nibble(c: u8) -> u8 {
    match c {
        b'0'..=b'9' => c - b'0',
        b'a'..=b'f' => c - b'a' + 10,
        _ => panic!("hex digit"),
    }
}

const fn hex<const N: usize>(s: &str) -> [u8; N] {
    let s = s.as_bytes();
    assert!(s.len() == 2 * N);
    let mut out = [0; N];
    let mut i = 0;
    while i < N {
        out[i] = nibble(s[2 * i]) << 4 | nibble(s[2 * i + 1]);
        i += 1;
    }
    out
}

// Answers from hashlib, OpenSSL (through Python's `cryptography`) and, for
// the DRBG, an independent implementation; ECDSA from RFC 6979 A.2.6 and
// the ML-DSA keys from NIST ACVP keyGen FIPS204, tests 26 (ML-DSA-65) and 65
// (ML-DSA-87, one that signs `M` at the first try).
const K: [u8; 32] = hex("000102030405060708090a0b0c0d0e0f101112131415161718191a1b1c1d1e1f");
const M: &[u8; 32] = b"pico2hsm power-on self-test.....";
const SHA256_OUT: [u8; 32] =
    hex("638c16e2d0c0af256503bebecb5093f894f4b7e4751299a7d79859aaedd4f935");
const SHA384_OUT: [u8; 48] = hex("1200f0c6133caabfbc967149810d2baa2f593e25efd174b17c2b133e868e545212c2a43429fe8e35689005630f384bcb");
const SHA512_OUT: [u8; 64] = hex("eb3aa994e9f5e88f23ee3f317e15b294080d3d07c9e71baae6aa533659279ba91410a5aea768ab666ed42aaa183492af22e974dec8ac1192d2ac49691a86bf65");
const HMAC_OUT: [u8; 32] = hex("1983709aa5502454be39383ca3d72174f4f764e3c7d6098178e43cbc4821533a");
const HKDF_OUT: [u8; 32] = hex("64cc2a23b7a1da4310420350405fdf5d632cb9bda3700d753e96cbcfeb81d449");
const PBKDF2_OUT: [u8; 32] =
    hex("c3349b3a05f6a1a81bf0cdc42b43523bcffafbab47ed17a2e53515187b41678d");
const GCM_OUT: [u8; 48] = hex("060a2592f3be089871b7ef345763bfc4445bbce8780fe514cbecd538613866532000d6c8b6a355439bf1bb5a6d95eeee");
const CBC_OUT: [u8; 32] = hex("f29000b62a499fd0a9f39a6add2e77805ee8e6370c71e745317500daf401f306");
const CMAC_OUT: [u8; 16] = hex("747b74b46829068fd45ab9f2c8262918");
const KWP_OUT: [u8; 48] = hex("8ad92e1d361b81f70f0716ec9c96e34af66a5245045c0784a261af4658ece4bf47c16d7a90aeaa8ff2070262a8d14d43");
const DRBG_OUT: [u8; 64] = hex("51a09cca883821457dcf44aacf33a77533fd882f8218c1f62fbc925d37d75a9d4bd7f9d3b5c9068cedf4ba190fa8bd63323776a3aba3e7babc69533a4f798922");
const ECDH_PEER: [u8; 97] = hex("0477d0a723e2339e5da25fac5581344aaa5730f4877b33969d2f0ad900c6a7f5f9fccf3c7a42016c0b9f6f3f6a5c71e0d636d51136a4cececfcd2fa9f0c552bd14befe85399f655e893ef9f7ab9a254d87444837f79b71a85611a2f1d21b4fd70f");
const ECDH_OUT: [u8; 48] = hex("8334b45714dbb1dc523a0c3f3572f31a5d329fa647968235cf7a9c83c452edc934d7de18d15f734ed60f0490753f7f37");
const ECDSA_D: [u8; 48] = hex("6b9d3dad2e1b8c1c05b19875b6659f4de23c3b667bf297ba9aa47740787137d896d5724e4c70a825f872c9ea60d2edf5");
const ECDSA_Q: [u8; 97] = hex("04ec3a4e415b4e19a4568618029f427fa5da9a8bc4ae92e02e06aae5286b300c64def8f0ea9055866064a254515480bc138015d9b72d7d57244ea8ef9ac0c621896708a59367f9dfb9f54ca84b3f1c9db1288b231c3ae0d4fe7344fd2533264720");
/// The ECDH private key: P-384, as the curve every build has.
const K48: [u8; 48] = hex("000102030405060708090a0b0c0d0e0f101112131415161718191a1b1c1d1e1f202122232425262728292a2b2c2d2e2f");
/// Over SHA-384("sample"), DER.
const ECDSA_SIG: [u8; 104] = hex("306602310094edbb92a5ecb8aad4736e56c691916b3f88140666ce9fa73d64c4ea95ad133c81a648152e44acf96e36dd1e80fabe4602310099ef4aeb15f178cea1fe40db2603138f130e740a19624526203b6351d0a3a94fa329c145786e679e7b82c71a38628ac8");
#[cfg(feature = "rsa")]
const RSA_KEY: &[u8] = include_bytes!("selftest/rsa2048_public_test_key.der");
#[cfg(feature = "rsa")]
const RSA_SHA256_OF_SIG: [u8; 32] =
    hex("c26d4168207de40aa66ddf7cb614cfed62684f2dabe77947f570943a72029827");
/// Parameter set, seed, SHA-256 of the public key and of the signature.
#[cfg(feature = "mldsa")]
const MLDSA: [(mldsa::Set, [u8; 32], [u8; 32], [u8; 32]); 2] = [
    (
        mldsa::Set::MlDsa65,
        hex("a991fd42b071d49c48ae3e75c647459e0daad1e1ba356a04801912d3294bcff8"),
        hex("b1a7d0d2f0d7a04b9d5ffccd9bd578864dab4a01cdd7f70a05cd1f4f0672e43a"),
        hex("1959f8835d0053e8a653ef6ef27eefcd60e71340f77648b89e23dddf34649830"),
    ),
    (
        mldsa::Set::MlDsa87,
        hex("231dffd4ef00d4fced694de9f513288ace987c08dd67fab12d69ede84cddbbdd"),
        hex("154cac3eced862025adbaee8c86b2f4aad7230d2e5dacb87b74c9b71bb9bbafc"),
        hex("48a72ae8d49f917322af7fec547d5aa278c9c6146e21a8b04672648816fa76ab"),
    ),
];

/// SHA-256 of encapsulation key, ciphertext and secret, see [`mlkem`];
/// checked against OpenSSL.
#[cfg(feature = "mldsa")]
const MLKEM: [(mlkem::Set, [u8; 32]); 2] = [
    (
        mlkem::Set::MlKem768,
        hex("521871050c375f96b3aa17a13338bd397eaa4adaf3a88644aea04259fb07d834"),
    ),
    (
        mlkem::Set::MlKem1024,
        hex("ef2e9926ed7a161bdcc85caaecb88965f23004edc74082472b4aa0b64569c342"),
    ),
];

fn key() -> Option<KeyMaterial> {
    Some(KeyMaterial {
        key_type: KeyType::Aes256,
        key_id: KeyId(0),
        raw: heapless::Vec::from_slice(&K).ok()?,
    })
}

fn sha() -> Option<()> {
    let ok = Sha256::digest(M)[..] == SHA256_OUT
        && Sha384::digest(M)[..] == SHA384_OUT
        && Sha512::digest(M)[..] == SHA512_OUT;
    ok.then_some(())
}

fn kdfs() -> Option<()> {
    let mut hkdf = heapless::Vec::<u8, 256>::new();
    kdf::hkdf_expand(&kdf::hkdf_extract(b"salt", &K), b"info", 32, &mut hkdf).ok()?;
    let mut pbkdf2 = [0u8; 32];
    pbkdf2::pbkdf2_hmac::<Sha256>(&K, b"0123456789abcdef", 2, &mut pbkdf2);
    (hkdf[..] == HKDF_OUT && pbkdf2 == PBKDF2_OUT).then_some(())
}

fn gcm() -> Option<()> {
    let nonce = M[..12].try_into().ok()?;
    let ct = symmetric::aes_gcm_encrypt_raw(&K, nonce, M, b"aad").ok()?;
    let pt = symmetric::aes_gcm_decrypt_raw(&K, nonce, &GCM_OUT, b"aad").ok()?;
    let mut bad = GCM_OUT;
    bad[47] ^= 1;
    let refused = symmetric::aes_gcm_decrypt_raw(&K, nonce, &bad, b"aad").is_err();
    (ct[..] == GCM_OUT && pt[..] == M[..] && refused).then_some(())
}

fn cbc() -> Option<()> {
    let (k, iv) = (key()?, M[..16].try_into().ok()?);
    let mut out = heapless::Vec::new();
    symmetric::aes_cbc_nopad(&k, iv, M, true, &mut out).ok()?;
    let encrypted = out[..] == CBC_OUT;
    symmetric::aes_cbc_nopad(&k, iv, &CBC_OUT, false, &mut out).ok()?;
    (encrypted && out[..] == M[..]).then_some(())
}

fn kwp() -> Option<()> {
    let kek = aes_kw::KekAes256::from(K);
    let mut msg = [b'!'; 33];
    msg[..32].copy_from_slice(M);
    let (mut out, mut back) = ([0u8; 48], [0u8; 40]);
    kek.wrap_with_padding(&msg, &mut out).ok()?;
    let wrapped = out == KWP_OUT;
    let opened = kek.unwrap_with_padding(&KWP_OUT, &mut back).ok()? == msg;
    out[20] ^= 1;
    let refused = kek.unwrap_with_padding(&out, &mut back).is_err();
    (wrapped && opened && refused).then_some(())
}

fn drbg() -> Option<()> {
    let mut d = HmacDrbg::new(&[&K, M]);
    let mut out = [0u8; 64];
    let (a, b) = out.split_at_mut(32);
    d.generate(a, &[]).ok()?;
    d.reseed(&[M]);
    d.generate(b, &[]).ok()?;
    (out == DRBG_OUT).then_some(())
}

fn ecdsa() -> Option<()> {
    let p384 = KeyType::EcPrivateP384;
    let hash = Sha384::digest(b"sample");
    // Deterministic (RFC 6979): the RNG is not used.
    let sig = asymmetric::ecdsa_sign(p384, &ECDSA_D, &hash, &mut crate::protocol::sc_hsm::FwRng);
    let good = asymmetric::ecdsa_verify(p384, &ECDSA_Q, &hash, &ECDSA_SIG).ok()?;
    let bad = asymmetric::ecdsa_verify(p384, &ECDSA_Q, M, &ECDSA_SIG).unwrap_or(false);
    (sig.ok()?[..] == ECDSA_SIG && good && !bad).then_some(())
}

fn ecdh() -> Option<()> {
    let z = asymmetric::ecdh_agree(KeyType::EcPrivateP384, &K48, &ECDH_PEER).ok()?;
    (z[..] == ECDH_OUT).then_some(())
}

#[cfg(feature = "mldsa")]
#[inline(never)]
fn mldsa() -> Option<()> {
    use mldsa::{public_key, sign, verify, Message, MAX_PK_LEN, MAX_SIG_LEN};
    let mut pk = [0u8; MAX_PK_LEN];
    let mut sig = [0u8; MAX_SIG_LEN];
    let msg = Message::Pure { msg: M, ctx: &[] };
    for (set, seed, pk_hash, sig_hash) in &MLDSA {
        let (pk, sig) = (&mut pk[..set.pk_len()], &mut sig[..set.sig_len()]);
        public_key(*set, seed, pk).ok()?;
        let keygen = Sha256::digest(&*pk)[..] == *pk_hash;
        crate::WATCHDOG_HEARTBEAT.fetch_add(1, Ordering::Relaxed);
        sign(*set, seed, msg, &[0; 32], sig).ok()?;
        let signed = Sha256::digest(&*sig)[..] == *sig_hash;
        let good = verify(*set, pk, msg, sig);
        sig[100] ^= 1;
        if !(keygen && signed && good && !verify(*set, pk, msg, sig)) {
            return None;
        }
    }
    Some(())
}

/// Key from a seed, encapsulation with fixed randomness, decapsulation, and
/// rejection of a damaged ciphertext.
#[cfg(feature = "mldsa")]
#[inline(never)]
fn mlkem() -> Option<()> {
    let seed: [u8; mlkem::SEED_LEN] = core::array::from_fn(|i| i as u8);
    let mut ek = [0u8; mlkem::MAX_EK_LEN];
    let mut ct = [0u8; mlkem::MAX_CT_LEN];
    for (set, digest) in &MLKEM {
        let (ek, ct) = (&mut ek[..set.ek_len()], &mut ct[..set.ct_len()]);
        mlkem::public_key(*set, &seed, ek).ok()?;
        let k = mlkem::encapsulate(*set, ek, &[0x3C; 32], ct).ok()?;
        let h = Sha256::new()
            .chain_update(&*ek)
            .chain_update(&*ct)
            .chain_update(&k[..])
            .finalize();
        let good = *mlkem::decapsulate(*set, &seed, ct).ok()? == *k;
        ct[7] ^= 1;
        let rejected = *mlkem::decapsulate(*set, &seed, ct).ok()? != *k;
        if !(h[..] == *digest && good && rejected) {
            return None;
        }
    }
    Some(())
}

fn run(tests: &[(Test, fn() -> Option<()>)]) -> bool {
    for (test, f) in tests {
        crate::WATCHDOG_HEARTBEAT.fetch_add(1, Ordering::Relaxed);
        if f().is_none() {
            fail(*test);
            return false;
        }
    }
    true
}

/// The tests the key store depends on.
#[inline(never)]
pub fn early() -> bool {
    run(&[
        (Test::Sha, sha),
        (Test::Hmac, || {
            (kdf::hmac_sha256(&K, M) == HMAC_OUT).then_some(())
        }),
        (Test::Kdf, kdfs),
        (Test::AesGcm, gcm),
        (Test::AesCbc, cbc),
        (Test::AesCmac, || {
            (symmetric::aes_cmac(&key()?, M).ok()? == CMAC_OUT).then_some(())
        }),
        (Test::AesKwp, kwp),
        (Test::Drbg, drbg),
    ])
}

/// The rest; the self-tests have passed when this returns `true`.
#[inline(never)]
pub fn late() -> bool {
    let ok = run(&[
        (Test::Ecdsa, ecdsa),
        (Test::Ecdh, ecdh),
        #[cfg(feature = "mldsa")]
        (Test::MlDsa, mldsa),
        #[cfg(feature = "mldsa")]
        (Test::MlKem, mlkem),
    ]);
    if ok {
        let _ = STATE.compare_exchange(0, PASSED, Ordering::SeqCst, Ordering::SeqCst);
    }
    ok && !failed()
}

/// Run the RSA test unless it has passed already.  Every RSA private-key
/// operation calls it first.
#[cfg(feature = "rsa")]
pub fn rsa_ready() -> Result<(), CryptoError> {
    if RSA.load(Ordering::SeqCst) == 1 {
        return Ok(());
    }
    // Set first: the test itself uses the guarded function.
    RSA.store(1, Ordering::SeqCst);
    let sig = asymmetric::rsa_sign_pkcs1v15(
        KeyType::RsaPrivate2048,
        RSA_KEY,
        &Sha256::digest(M),
        asymmetric::HashAlgorithm::Sha256,
        &mut crate::protocol::sc_hsm::FwRng,
    );
    if sig.is_ok_and(|s| Sha256::digest(&s[..])[..] == RSA_SHA256_OF_SIG) {
        Ok(())
    } else {
        RSA.store(0, Ordering::SeqCst);
        fail(Test::Rsa);
        Err(CryptoError::SignFailure)
    }
}

// ---------------------------------------------------------------------------
// Firmware image signature
// ---------------------------------------------------------------------------

/// Filled in by `tools/sign-firmware.py` after the build.  The signature
/// covers SHA-384 of the image without its first 256 bytes (the boot block,
/// which `picotool seal` rewrites; secure boot covers it) and without the
/// signature itself.  The public key is part of the image, so this finds
/// damage; keeping out other people's firmware is the job of secure boot.
#[repr(C)]
pub struct ImageSignature {
    magic: [u8; 16],
    /// Bytes of the image, from the start of flash.
    len: [u8; 4],
    public_key: [u8; 2592],
    signature: [u8; 4627],
}

pub const IMAGE_MAGIC: [u8; 16] = *b"pico2hsm-imgsig2";
const BOOT_BLOCK: usize = 256;
#[cfg(feature = "mldsa")]
const CONTEXT: &[u8] = b"pico2hsm firmware";

#[used]
static IMAGE_SIGNATURE: ImageSignature = ImageSignature {
    magic: IMAGE_MAGIC,
    len: [0; 4],
    public_key: [0; 2592],
    signature: [0; 4627],
};

/// Check `image` against the signature at `at`.  `None`: not signed.
#[cfg(feature = "mldsa")]
#[inline(never)]
pub fn check_image(image: &[u8], sig: &ImageSignature, sig_at: usize) -> Option<bool> {
    use mldsa::{verify, Message, Set};
    let len = u32::from_le_bytes(sig.len) as usize;
    if len == 0 {
        return None;
    }
    // An address outside the image wraps: refuse it.
    let hole = sig_at
        ..sig_at
            .checked_add(sig.signature.len())
            .unwrap_or(usize::MAX);
    if len > image.len() || hole.start < BOOT_BLOCK || hole.end > len {
        return Some(false);
    }
    const CHUNK: usize = if cfg!(port) { 2 } else { 32 } * 1024;
    let mut h = Sha384::new();
    for part in [&image[BOOT_BLOCK..hole.start], &image[hole.end..len]] {
        for chunk in part.chunks(CHUNK) {
            #[cfg(port)]
            let mut copy = [0; CHUNK];
            #[cfg(port)]
            crate::port::read_image(chunk, &mut copy[..chunk.len()]);
            #[cfg(port)]
            let chunk = &copy[..chunk.len()];
            h.update(chunk);
            crate::WATCHDOG_HEARTBEAT.fetch_add(1, Ordering::Relaxed);
        }
    }
    let msg = Message::Pure {
        msg: &h.finalize(),
        ctx: CONTEXT,
    };
    Some(verify(Set::MlDsa87, &sig.public_key, msg, &sig.signature))
}

/// Check the running firmware.  A missing signature is allowed only in
/// development builds.
#[cfg(all(target_arch = "arm", feature = "mldsa"))]
#[inline(never)]
pub fn firmware_intact() -> bool {
    // Volatile: the compiler must not use the zeros it was built with.
    let sig: &ImageSignature =
        unsafe { &*core::ptr::read_volatile(&core::ptr::addr_of!(IMAGE_SIGNATURE)) };
    // SAFETY: the firmware slot is mapped at the start of flash and nothing
    // writes to it while the firmware runs from it.
    #[cfg(rp)]
    let image = unsafe {
        let slot = crate::storage::flash_layout::BOARD.profile.slot_size as usize;
        core::slice::from_raw_parts(0x1000_0000 as *const u8, slot)
    };
    #[cfg(port)]
    let image = crate::port::chip().image();
    let sig_at = (core::hint::black_box(core::ptr::addr_of!(sig.signature) as usize))
        .wrapping_sub(image.as_ptr() as usize);
    let dev = cfg!(any(debug_assertions, feature = "insecure-dev-keystore"));
    let r = check_image(image, core::hint::black_box(sig), sig_at);
    FIRMWARE.store(if r == Some(true) { 1 } else { 2 }, Ordering::SeqCst);
    match r {
        Some(true) => {
            let hash = Sha256::digest(sig.public_key);
            for (k, h) in RELEASE_KEY.iter().zip(hash.chunks_exact(4)) {
                k.store(
                    u32::from_be_bytes([h[0], h[1], h[2], h[3]]),
                    Ordering::SeqCst,
                );
            }
            true
        }
        None if dev => true,
        _ => {
            fail(Test::Firmware);
            false
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    extern crate std;

    #[test]
    fn known_answers() {
        for (name, f) in [
            ("sha", sha as fn() -> Option<()>),
            ("kdfs", kdfs),
            ("gcm", gcm),
            ("cbc", cbc),
            ("kwp", kwp),
            ("drbg", drbg),
            ("ecdsa", ecdsa),
            ("ecdh", ecdh),
            #[cfg(feature = "mldsa")]
            ("mldsa", mldsa),
            #[cfg(feature = "mldsa")]
            ("mlkem", mlkem),
        ] {
            assert!(f().is_some(), "{name}");
        }
        assert!(early());
        assert!(late());
        #[cfg(feature = "rsa")]
        rsa_ready().unwrap();
        assert_eq!(&status()[..3], &[1, 1, 0]);
    }

    #[cfg(feature = "mldsa")]
    #[test]
    fn image_signature_covers_everything_but_the_boot_block_and_itself() {
        use pico2hsm_pqc::mldsa::{public_key, sign, Message, Set};
        const SET: Set = Set::MlDsa87;
        const SIG_LEN: usize = SET.sig_len();
        let mut image = std::vec![0x5Au8; 20_000];
        let sig_at = 9_001;
        let mut s = ImageSignature {
            magic: IMAGE_MAGIC,
            len: 0u32.to_le_bytes(),
            public_key: [0; SET.pk_len()],
            signature: [0; SIG_LEN],
        };
        assert_eq!(check_image(&image, &s, sig_at), None);
        s.len = 19_000u32.to_le_bytes();
        public_key(SET, &K, &mut s.public_key).unwrap();
        let mut h = Sha384::new();
        h.update(&image[256..sig_at]);
        h.update(&image[sig_at + SIG_LEN..19_000]);
        let msg = Message::Pure {
            msg: &h.finalize(),
            ctx: CONTEXT,
        };
        sign(SET, &K, msg, &[0; 32], &mut s.signature).unwrap();
        assert_eq!(check_image(&image, &s, sig_at), Some(true));
        for (at, ok) in [
            (0, true),
            (255, true),
            (256, false),
            (sig_at - 1, false),
            (sig_at, true),
            (sig_at + SIG_LEN, false),
            (18_999, false),
            (19_000, true),
        ] {
            image[at] ^= 1;
            assert_eq!(check_image(&image, &s, sig_at), Some(ok), "{at}");
            image[at] ^= 1;
        }
        s.len = 20_001u32.to_le_bytes();
        assert_eq!(check_image(&image, &s, sig_at), Some(false));
    }
}
