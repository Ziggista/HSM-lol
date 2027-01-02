//! A stand-in for the EdgeLock enclave, at the level of NXP's SSS calls.
//!
//! It keeps to the rules NXP documents (MCX W72 Security Reference Manual,
//! Rev. 3): the size of the key store, what each key property allows, which
//! properties stick, that a blob opens on its own chip only.  Where NXP's
//! sources disagree it takes the stricter reading.  It is no evidence of
//! what a real chip does.

use std::cell::RefCell;
use std::collections::BTreeMap;

use aes_gcm::{
    aead::{AeadInPlace, KeyInit},
    Aes256Gcm,
};
use hmac::{Hmac, Mac};
use ml_dsa::{MlDsa44, MlDsa65, MlDsa87, SigningKey};
use rand_core::{OsRng, RngCore};
use sha2::{Digest, Sha256};

const STORE_BYTES: usize = 15_836;
const STORE_KEYS: usize = 128;
const SLOT_EXTRA: usize = 4;
const BLOB_EXTRA: usize = 24;

const NO_IMPORT_EXPORT: u32 = 0x1_0000;
pub const NO_PLAIN_READ: u32 = 0x8000;
const NO_PLAIN_WRITE: u32 = 0x4000;
const NO_SIGN: u32 = 0x1000;
const NO_DECRYPT: u32 = 0x800;
const NO_ENCRYPT: u32 = 0x400;
const STICKY: u32 = 0x1_FC00;
const TRUSTED: u32 = 0x1000_0000;
const SECURE_PRIVILEGED: u32 = 0x6000_0000;
const SIGN_VERIFY: u32 = 0x08;
const AEAD: u32 = 0x04;
const MAC: u32 = 0x02;

const SYMMETRIC: u32 = 0x10;
const MLDSA44: u32 = 0x83;
const MLDSA65: u32 = 0x84;
const MLDSA87: u32 = 0x85;
const PART_DEFAULT: u32 = 1;
const PART_PUBLIC: u32 = 2;
const PART_PAIR: u32 = 4;

fn lengths(cipher: u32) -> Option<(usize, usize)> {
    match cipher {
        MLDSA44 => Some((2560, 1312)),
        MLDSA65 => Some((4032, 1952)),
        MLDSA87 => Some((4896, 2592)),
        _ => None,
    }
}

struct Key {
    cipher: u32,
    part: u32,
    slot: usize,
    properties: u32,
    /// Empty until there is a key in it.
    data: Vec<u8>,
}

/// One chip: what survives a reset, and the enclave's RAM.
pub struct Enclave {
    secret: [u8; 32],
    pub lifecycle: u32,
    pub pairing: Option<Vec<u8>>,
    /// Every call from now on fails.
    pub broken: bool,
    /// Writes to the pairing sector are lost.
    pub flash_worn: bool,
    noise: bool,
    next: u32,
    keys: BTreeMap<u32, Key>,
}

impl Enclave {
    pub fn new() -> Self {
        let mut secret = [0; 32];
        OsRng.fill_bytes(&mut secret);
        Self {
            secret,
            lifecycle: 0x07,
            pairing: None,
            broken: false,
            flash_worn: false,
            noise: false,
            next: 1,
            keys: BTreeMap::new(),
        }
    }

    pub fn reset(&mut self) {
        self.keys.clear();
        self.noise = false;
    }

    pub fn loaded(&self) -> usize {
        self.keys.len()
    }

    /// The manual warns that derived keys can change with the lifecycle.
    fn blob_key(&self) -> Aes256Gcm {
        let k = Sha256::new()
            .chain_update(self.secret)
            .chain_update(self.lifecycle.to_le_bytes())
            .finalize();
        Aes256Gcm::new(&k)
    }

    fn key(&self, id: u32, part: u32, right: u32, denied: u32) -> Option<&Key> {
        let k = self.keys.get(&id)?;
        (!self.broken
            && k.part == part
            && !k.data.is_empty()
            && k.properties & right == right
            && k.properties & denied == 0)
            .then_some(k)
    }

    fn allocate(&mut self, part: u32, cipher: u32, len: usize, properties: u32) -> Option<u32> {
        let fits = match lengths(cipher) {
            Some((s, p)) => part == PART_PAIR && len >= s + p,
            None => cipher == SYMMETRIC && part == PART_DEFAULT && len > 0,
        };
        let slot = len.next_multiple_of(4) + SLOT_EXTRA;
        let used: usize = self.keys.values().map(|k| k.slot).sum();
        if self.broken || !fits || used + slot > STORE_BYTES || self.keys.len() == STORE_KEYS {
            return None;
        }
        let id = self.next;
        self.next += 1;
        self.keys.insert(
            id,
            Key {
                cipher,
                part,
                slot,
                properties: properties | SECURE_PRIVILEGED,
                data: Vec::new(),
            },
        );
        Some(id)
    }

    fn generate(&mut self, id: u32) -> Option<()> {
        if self.broken || !self.noise {
            return None;
        }
        let k = self.keys.get_mut(&id)?;
        let (secret, _) = lengths(k.cipher)?;
        // The seed in place of the expanded key.
        let mut data = vec![0u8; secret];
        OsRng.fill_bytes(&mut data[..32]);
        data.extend_from_slice(&public(k.cipher, &data)?);
        k.data = data;
        if k.properties & (NO_PLAIN_READ | NO_PLAIN_WRITE) == NO_PLAIN_READ | NO_PLAIN_WRITE {
            k.properties |= TRUSTED;
        }
        Some(())
    }

    /// `[properties | cipher | tag | sealed key]`
    fn export(&self, id: u32) -> Option<Vec<u8>> {
        let k = self.keys.get(&id)?;
        if self.broken || k.data.is_empty() {
            return None;
        }
        let mut head = k.properties.to_le_bytes().to_vec();
        head.extend_from_slice(&k.cipher.to_le_bytes());
        let mut body = k.data.clone();
        let tag = self
            .blob_key()
            .encrypt_in_place_detached(&blob_nonce(&head), &head, &mut body)
            .ok()?;
        Some([&head[..], &tag, &body].concat())
    }

    fn import(&mut self, id: u32, blob: &[u8]) -> Option<()> {
        let cipher = self.blob_key();
        let k = self.keys.get_mut(&id)?;
        // NXP's ele_keystore example says a slot made with NoImportExport
        // takes no blob; the manual says a die-unique one always works.
        if self.broken
            || k.properties & NO_IMPORT_EXPORT != 0
            || blob.len() < BLOB_EXTRA
            || blob.len() - BLOB_EXTRA > k.slot - SLOT_EXTRA
        {
            return None;
        }
        let (head, rest) = blob.split_at(8);
        let (tag, body) = rest.split_at(16);
        let mut body = body.to_vec();
        cipher
            .decrypt_in_place_detached(&blob_nonce(head), head, &mut body, tag.into())
            .ok()?;
        if head[4..] != k.cipher.to_le_bytes() {
            return None;
        }
        k.properties = u32::from_le_bytes(head[..4].try_into().ok()?);
        k.data = body;
        Some(())
    }
}

fn blob_nonce(head: &[u8]) -> aes_gcm::Nonce<aes_gcm::aead::consts::U12> {
    aes_gcm::Nonce::clone_from_slice(&Sha256::digest(head)[..12])
}

fn public(cipher: u32, data: &[u8]) -> Option<Vec<u8>> {
    let seed: [u8; 32] = data[..32].try_into().ok()?;
    use ml_dsa::signature::Keypair;
    Some(match cipher {
        MLDSA44 => SigningKey::<MlDsa44>::from_seed(&seed.into())
            .verifying_key()
            .encode()
            .to_vec(),
        MLDSA65 => SigningKey::<MlDsa65>::from_seed(&seed.into())
            .verifying_key()
            .encode()
            .to_vec(),
        MLDSA87 => SigningKey::<MlDsa87>::from_seed(&seed.into())
            .verifying_key()
            .encode()
            .to_vec(),
        _ => return None,
    })
}

fn sign(cipher: u32, data: &[u8], msg: &[u8], ctx: &[u8]) -> Option<Vec<u8>> {
    let seed: [u8; 32] = data[..32].try_into().ok()?;
    let seed = seed.into();
    Some(match cipher {
        MLDSA44 => SigningKey::<MlDsa44>::from_seed(&seed)
            .expanded_key()
            .sign_deterministic(msg, ctx)
            .ok()?
            .encode()
            .to_vec(),
        MLDSA65 => SigningKey::<MlDsa65>::from_seed(&seed)
            .expanded_key()
            .sign_deterministic(msg, ctx)
            .ok()?
            .encode()
            .to_vec(),
        MLDSA87 => SigningKey::<MlDsa87>::from_seed(&seed)
            .expanded_key()
            .sign_deterministic(msg, ctx)
            .ok()?
            .encode()
            .to_vec(),
        _ => return None,
    })
}

thread_local! {
    /// The chip whose firmware is running, for the calls from C.
    static NOW: RefCell<Option<Enclave>> = const { RefCell::new(None) };
}

pub fn with<R>(e: &mut Enclave, f: impl FnOnce() -> R) -> R {
    let idle = Enclave::new();
    NOW.with(|n| *n.borrow_mut() = Some(std::mem::replace(e, idle)));
    let r = f();
    *e = NOW
        .with(|n| n.borrow_mut().take())
        .expect("put there above");
    r
}

fn now<R>(f: impl FnOnce(&mut Enclave) -> R) -> R {
    NOW.with(|n| f(n.borrow_mut().as_mut().expect("called from with()")))
}

/// SAFETY (all of these): called by c/shim.c with the lengths the firmware
/// passed for its own buffers.
unsafe fn bytes<'a>(p: *const u8, len: usize) -> &'a [u8] {
    if len == 0 {
        &[]
    } else {
        unsafe { std::slice::from_raw_parts(p, len) }
    }
}

unsafe fn put(p: *mut u8, room: *mut usize, data: Option<Vec<u8>>) -> bool {
    match data {
        Some(d) if d.len() <= unsafe { *room } => unsafe {
            std::ptr::copy_nonoverlapping(d.as_ptr(), p, d.len());
            *room = d.len();
            true
        },
        _ => false,
    }
}

#[no_mangle]
extern "C" fn fake_open() -> bool {
    now(|e| !e.broken)
}

#[no_mangle]
unsafe extern "C" fn fake_random(p: *mut u8, len: usize) -> bool {
    if len > 0 {
        OsRng.fill_bytes(unsafe { std::slice::from_raw_parts_mut(p, len) });
    }
    now(|e| {
        e.noise = true;
        !e.broken
    })
}

#[no_mangle]
unsafe extern "C" fn fake_lifecycle(out: *mut u32) -> bool {
    unsafe { *out = now(|e| e.lifecycle) };
    now(|e| !e.broken)
}

#[no_mangle]
unsafe extern "C" fn fake_allocate(id: *mut u32, part: u32, cipher: u32, len: u32, p: u32) -> bool {
    match now(|e| e.allocate(part, cipher, len as usize, p)) {
        Some(n) => {
            unsafe { *id = n };
            true
        }
        None => false,
    }
}

#[no_mangle]
extern "C" fn fake_free(id: u32) -> bool {
    now(|e| e.keys.remove(&id).is_some())
}

#[no_mangle]
unsafe extern "C" fn fake_set(id: u32, p: *const u8, len: usize) -> bool {
    let data = unsafe { bytes(p, len) }.to_vec();
    now(|e| match e.keys.get_mut(&id) {
        Some(k)
            if (k.cipher == SYMMETRIC
                || k.part == PART_PAIR && data.len() == k.slot - SLOT_EXTRA)
                && k.properties & NO_PLAIN_WRITE == 0
                && len <= k.slot - SLOT_EXTRA =>
        {
            k.data = data;
            true
        }
        _ => false,
    })
}

#[no_mangle]
unsafe extern "C" fn fake_get(id: u32, p: *mut u8, len: *mut usize, part: u32) -> bool {
    let data = now(|e| {
        let k = e.keys.get(&id)?;
        // NoPlainRead covers "symmetric key or private part".
        let (secret, _) = lengths(k.cipher)?;
        match part {
            _ if k.data.is_empty() => None,
            PART_PUBLIC => Some(k.data[secret..].to_vec()),
            PART_PAIR if k.properties & NO_PLAIN_READ == 0 => Some(k.data.clone()),
            _ => None,
        }
    });
    unsafe { put(p, len, data) }
}

#[no_mangle]
extern "C" fn fake_generate(id: u32) -> bool {
    now(|e| e.generate(id)).is_some()
}

#[no_mangle]
unsafe extern "C" fn fake_export(id: u32, p: *mut u8, len: *mut usize, kind: u32) -> bool {
    kind == 1 && unsafe { put(p, len, now(|e| e.export(id))) }
}

#[no_mangle]
unsafe extern "C" fn fake_import(id: u32, p: *const u8, len: usize, kind: u32) -> bool {
    let blob = unsafe { bytes(p, len) };
    kind == 1 && now(|e| e.import(id, blob)).is_some()
}

#[no_mangle]
extern "C" fn fake_set_properties(id: u32, p: u32) -> bool {
    now(|e| match e.keys.get_mut(&id) {
        Some(k) => {
            k.properties = p | k.properties & (STICKY | SECURE_PRIVILEGED | TRUSTED);
            true
        }
        None => false,
    })
}

#[no_mangle]
unsafe extern "C" fn fake_properties(id: u32, out: *mut u32) -> bool {
    match now(|e| e.keys.get(&id).map(|k| k.properties)) {
        Some(p) => {
            unsafe { *out = p };
            true
        }
        None => false,
    }
}

#[no_mangle]
unsafe extern "C" fn fake_hmac(id: u32, msg: *const u8, len: usize, mac: *mut u8) -> bool {
    let msg = unsafe { bytes(msg, len) };
    let out = now(|e| {
        let k = e.key(id, PART_DEFAULT, MAC, 0)?;
        let mut m = <Hmac<Sha256> as Mac>::new_from_slice(&k.data).ok()?;
        m.update(msg);
        Some(m.finalize().into_bytes().to_vec())
    });
    unsafe { put(mac, &mut 32, out) }
}

#[no_mangle]
unsafe extern "C" fn fake_gcm(
    id: u32,
    seal: bool,
    nonce: *const u8,
    aad: *const u8,
    aad_len: usize,
    input: *const u8,
    out: *mut u8,
    len: usize,
    tag: *mut u8,
) -> bool {
    let nonce = unsafe { bytes(nonce, 12) };
    let aad = unsafe { bytes(aad, aad_len) };
    let mut data = unsafe { bytes(input, len) }.to_vec();
    let denied = if seal { NO_ENCRYPT } else { NO_DECRYPT };
    let Some(gcm) = now(|e| {
        let k = e.key(id, PART_DEFAULT, AEAD, denied)?;
        Aes256Gcm::new_from_slice(&k.data).ok()
    }) else {
        return false;
    };
    if seal {
        let t = gcm.encrypt_in_place_detached(nonce.into(), aad, &mut data);
        unsafe {
            put(tag, &mut 16, t.ok().map(|t| t.to_vec())) && put(out, &mut { len }, Some(data))
        }
    } else {
        let t = unsafe { bytes(tag, 16) };
        let ok = gcm
            .decrypt_in_place_detached(nonce.into(), aad, &mut data, t.into())
            .is_ok();
        // Worst case: the chip leaves unchecked plaintext behind.
        unsafe { put(out, &mut { len }, Some(data)) && ok }
    }
}

#[no_mangle]
unsafe extern "C" fn fake_sign(
    id: u32,
    msg: *const u8,
    len: usize,
    ctx: *const u8,
    ctx_len: usize,
    sig: *mut u8,
    sig_len: *mut usize,
    work: bool,
) -> bool {
    let (msg, ctx) = unsafe { (bytes(msg, len), bytes(ctx, ctx_len)) };
    let out = now(|e| {
        let k = e.key(id, PART_PAIR, SIGN_VERIFY, NO_SIGN)?;
        if k.cipher == MLDSA87 && !work {
            return None;
        }
        sign(k.cipher, &k.data, msg, ctx)
    });
    unsafe { put(sig, sig_len, out) }
}

#[no_mangle]
unsafe extern "C" fn pairing_read(_: *mut core::ffi::c_void, blob: *mut u8) -> bool {
    unsafe { put(blob, &mut 56, now(|e| e.pairing.clone())) }
}

#[no_mangle]
unsafe extern "C" fn pairing_write(_: *mut core::ffi::c_void, blob: *const u8) -> bool {
    let b = unsafe { bytes(blob, 56) }.to_vec();
    now(|e| {
        if !e.flash_worn {
            e.pairing = Some(b);
        }
    });
    true
}

#[no_mangle]
unsafe extern "C" fn pairing_erase(_: *mut core::ffi::c_void) -> bool {
    now(|e| {
        if !e.flash_worn {
            e.pairing = None;
        }
    });
    true
}

/// ML-DSA signing is deterministic here, so checking is signing again.
#[no_mangle]
unsafe extern "C" fn fake_verify(
    id: u32,
    msg: *const u8,
    len: usize,
    sig: *const u8,
    sig_len: usize,
) -> bool {
    let (msg, sig) = unsafe { (bytes(msg, len), bytes(sig, sig_len)) };
    now(|e| {
        let k = e.key(id, PART_PAIR, SIGN_VERIFY, 0)?;
        sign(k.cipher, &k.data, msg, b"")
    })
    .as_deref()
        == Some(sig)
}
