//! The PKCS#11 functions: slots, sessions, objects, signing.

#![allow(non_snake_case)]

use crate::card::{Device, Kind, PinEntry, MAX_MESSAGE};
use crate::{table, Rv};
use cryptoki_sys::*;
use pico2hsm_pqc::mldsa::{self, Set::*};
use pico2hsm_pqc::mlkem::{self, Set::*};
use sha2::{Digest, Sha256};
use std::collections::BTreeMap;
use std::ffi::{c_void, CString};
use std::io::IsTerminal;
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::sync::{Mutex, MutexGuard};
use zeroize::Zeroizing;

// --- State -----------------------------------------------------------------

struct Module {
    /// A child of fork() must not go on with its parent's connection.
    pid: u32,
    pcsc: pcsc::Context,
    slots: Vec<Slot>,
    sessions: BTreeMap<CK_SESSION_HANDLE, Session>,
    last_session: CK_SESSION_HANDLE,
    secrets: Vec<Secret>,
}

/// What ML-KEM gave: a session object, here and not on the device.
struct Secret {
    session: CK_SESSION_HANDLE,
    handle: CK_OBJECT_HANDLE,
    key_type: CK_KEY_TYPE,
    id: Vec<u8>,
    label: String,
    value: Zeroizing<Vec<u8>>,
}

/// A reader.  Slot ID = place in the list, for as long as the module lives.
struct Slot {
    reader: CString,
    device: Option<Device>,
    logged_in: bool,
    keys: Vec<Key>,
    /// Counts the keys seen, so that a handle is never used twice.
    seen: CK_OBJECT_HANDLE,
}

/// One key pair: two PKCS#11 objects, with handles `handle` (private) and
/// `handle + 1` (public).
#[derive(Clone)]
struct Key {
    number: u8,
    handle: CK_OBJECT_HANDLE,
    kind: Kind,
    public: Vec<u8>,
    id: Vec<u8>,
    label: String,
}

#[derive(Default)]
struct Session {
    slot: usize,
    writable: bool,
    found: Option<Vec<CK_OBJECT_HANDLE>>,
    sign: Option<Operation>,
    verify: Option<Operation>,
}

struct Operation {
    key: Key,
    data: Vec<u8>,
    /// Update was called, so only Final may end it.
    parts: bool,
}

static STATE: Mutex<Option<Module>> = Mutex::new(None);

fn lock() -> MutexGuard<'static, Option<Module>> {
    STATE.lock().unwrap_or_else(|e| e.into_inner())
}

/// Every call: no panic crosses into C, and no use before C_Initialize.
fn call(f: impl FnOnce(&mut Module) -> Rv<()>) -> CK_RV {
    guard(|| {
        let mut state = lock();
        match state.as_mut() {
            Some(m) if m.pid == std::process::id() => f(m),
            _ => Err(CKR_CRYPTOKI_NOT_INITIALIZED),
        }
    })
}

fn guard(f: impl FnOnce() -> Rv<()>) -> CK_RV {
    match catch_unwind(AssertUnwindSafe(f)) {
        Ok(Ok(())) => CKR_OK,
        Ok(Err(e)) => e,
        Err(_) => CKR_GENERAL_ERROR,
    }
}

fn option(name: &str) -> Option<String> {
    std::env::var(name).ok().filter(|v| !v.is_empty())
}

fn tell_to_press() {
    tell("press APPROVE on the device");
}

/// `PICO2HSM_PROMPT`: 1 or 0; without it, only for somebody at a terminal.
fn tell(what: &str) {
    let show = match option("PICO2HSM_PROMPT").as_deref() {
        Some("0") => false,
        Some(_) => true,
        None => std::io::stderr().is_terminal(),
    };
    if show {
        eprintln!("{what}");
    }
}

impl Module {
    /// Add readers that appeared since the last look.
    fn find_readers(&mut self) -> Rv<()> {
        let mut buf = vec![0u8; 16384];
        let names = match self.pcsc.list_readers(&mut buf) {
            Ok(names) => names,
            Err(pcsc::Error::NoReadersAvailable) => return Ok(()),
            Err(_) => return Err(CKR_DEVICE_ERROR),
        };
        for name in names {
            if !self.slots.iter().any(|s| *s.reader == *name) {
                self.slots.push(Slot {
                    reader: name.to_owned(),
                    device: None,
                    logged_in: false,
                    keys: Vec::new(),
                    seen: 0,
                });
            }
        }
        Ok(())
    }

    fn slot(&mut self, id: CK_SLOT_ID) -> Rv<&mut Slot> {
        let i = usize::try_from(id).map_err(|_| CKR_SLOT_ID_INVALID)?;
        self.slots.get_mut(i).ok_or(CKR_SLOT_ID_INVALID)
    }

    fn has_sessions(&self, slot: usize) -> bool {
        self.sessions.values().any(|s| s.slot == slot)
    }

    /// Run `f` on the slot's device.  A device that went away takes its
    /// sessions with it; one that forgot the login is logged out here too.
    fn device<R>(&mut self, slot: usize, f: impl FnOnce(&mut Slot) -> Rv<R>) -> Rv<R> {
        let s = &mut self.slots[slot];
        if s.device.is_none() {
            s.device = Some(Device::open(&self.pcsc, &s.reader)?);
        }
        let r = f(s);
        match r {
            Err(CKR_DEVICE_REMOVED) => {
                s.forget();
                s.device = None;
                self.end_sessions(slot);
            }
            Err(CKR_USER_NOT_LOGGED_IN) if s.logged_in => {
                s.forget();
                s.device = None; // connect and select again next time
            }
            _ => {}
        }
        r
    }

    fn end_sessions(&mut self, slot: usize) {
        self.sessions.retain(|_, s| s.slot != slot);
        let sessions = &self.sessions;
        self.secrets.retain(|x| sessions.contains_key(&x.session));
    }

    /// Without a session there is no reason to hold the device.
    fn release(&mut self, slot: usize) {
        if !self.has_sessions(slot) {
            let s = &mut self.slots[slot];
            s.logout();
            s.device = None;
        }
    }

    fn session(&mut self, h: CK_SESSION_HANDLE) -> Rv<&mut Session> {
        self.sessions.get_mut(&h).ok_or(CKR_SESSION_HANDLE_INVALID)
    }

    /// A secret of the session's slot, by its handle.
    fn secret(&mut self, h: CK_SESSION_HANDLE, object: CK_OBJECT_HANDLE) -> Rv<Option<usize>> {
        let slot = self.session(h)?.slot;
        let here = |s: &Secret| {
            self.sessions
                .get(&s.session)
                .is_some_and(|x| x.slot == slot)
        };
        Ok(self
            .secrets
            .iter()
            .position(|s| s.handle == object && here(s)))
    }

    /// The session's slot and the key an object handle means.
    fn object(&mut self, h: CK_SESSION_HANDLE, object: CK_OBJECT_HANDLE) -> Rv<(usize, Key)> {
        let slot = self.session(h)?.slot;
        let key = self.slots[slot]
            .keys
            .iter()
            .find(|k| k.handle == object & !1)
            .ok_or(CKR_OBJECT_HANDLE_INVALID)?;
        Ok((slot, key.clone()))
    }
}

impl Slot {
    fn forget(&mut self) {
        self.logged_in = false;
        self.keys.clear();
    }

    fn logout(&mut self) {
        if self.logged_in {
            if let Some(d) = &mut self.device {
                let _ = d.run(|c| c.select());
                d.exclusive(false);
            }
        }
        self.forget();
    }

    fn device(&mut self) -> Rv<&mut Device> {
        self.device.as_mut().ok_or(CKR_DEVICE_REMOVED)
    }

    /// Bring `keys` up to date.  The device gives out public keys only after
    /// a login, so before it there are no objects.
    fn look(&mut self) -> Rv<()> {
        if !self.logged_in {
            return Ok(());
        }
        let known = std::mem::take(&mut self.keys);
        let mut seen = self.seen;
        let keys = self.device()?.run(|c| {
            let mut keys = Vec::new();
            for number in c.open_keys()? {
                if let Some(k) = known.iter().find(|k| k.number == number) {
                    keys.push(k.clone());
                } else if let Some((kind, public)) = c.public_key(number)? {
                    seen += 2;
                    let (id, label) = c
                        .read_name(number)
                        .and_then(|f| parse_name(&f, &public))
                        .unwrap_or_else(|| (vec![number], default_label(kind, number)));
                    keys.push(Key {
                        number,
                        handle: seen,
                        kind,
                        public,
                        id,
                        label,
                    });
                }
            }
            Ok(keys)
        });
        self.seen = seen;
        self.keys = keys?;
        Ok(())
    }
}

fn default_label(kind: Kind, number: u8) -> String {
    match kind {
        Kind::Sign(_) => format!("ML-DSA key {number}"),
        Kind::Kem(_) => format!("ML-KEM key {number}"),
    }
}

// --- The name file: "P2N1" | SHA-256 of the public key, 16 bytes | ID length
// | ID | label.  The hash ties it to the key: after `mldsa-ca.py keygen` in
// the same place, the old name no longer counts.

const NAME_MAGIC: &[u8; 4] = b"P2N1";

fn name_file(public: &[u8], id: &[u8], label: &str) -> Rv<Vec<u8>> {
    if id.is_empty() || id.len() > 64 || label.len() > 128 {
        return Err(CKR_ATTRIBUTE_VALUE_INVALID);
    }
    let hash = Sha256::digest(public);
    Ok([
        NAME_MAGIC,
        &hash[..16],
        &[id.len() as u8],
        id,
        label.as_bytes(),
    ]
    .concat())
}

fn parse_name(file: &[u8], public: &[u8]) -> Option<(Vec<u8>, String)> {
    let rest = file.strip_prefix(NAME_MAGIC)?;
    let rest = rest.strip_prefix(&Sha256::digest(public)[..16])?;
    let (&n, rest) = rest.split_first()?;
    let id = rest.get(..usize::from(n)).filter(|id| !id.is_empty())?;
    let label = std::str::from_utf8(&rest[id.len()..]).ok()?;
    Some((id.to_vec(), label.into()))
}

// --- C values --------------------------------------------------------------

fn write<T>(p: *mut T, v: T) -> Rv<()> {
    if p.is_null() {
        return Err(CKR_ARGUMENTS_BAD);
    }
    // SAFETY: not null; PKCS#11 has the caller point it at a T.
    unsafe { p.write(v) };
    Ok(())
}

/// # Safety
/// `p` points at `n` readable values, or `n` is 0.
unsafe fn slice<'a, T>(p: *const T, n: CK_ULONG) -> Rv<&'a [T]> {
    if n == 0 {
        return Ok(&[]);
    }
    if p.is_null() {
        return Err(CKR_ARGUMENTS_BAD);
    }
    let n = usize::try_from(n).map_err(|_| CKR_ARGUMENTS_BAD)?;
    // SAFETY: by the caller's promise.
    Ok(unsafe { std::slice::from_raw_parts(p, n) })
}

/// PKCS#11's way to return a list: its length alone when `out` is null, and
/// CKR_BUFFER_TOO_SMALL with the length when it doesn't fit.
fn give<T: Copy>(from: &[T], out: *mut T, len: *mut CK_ULONG) -> Rv<()> {
    if len.is_null() {
        return Err(CKR_ARGUMENTS_BAD);
    }
    // SAFETY: not null; the caller says how much room `out` has.
    let room = unsafe { len.read() };
    write(len, from.len() as CK_ULONG)?;
    if out.is_null() {
        return Ok(());
    }
    if (room as u128) < from.len() as u128 {
        return Err(CKR_BUFFER_TOO_SMALL);
    }
    // SAFETY: `out` has room for that many.
    unsafe { std::ptr::copy_nonoverlapping(from.as_ptr(), out, from.len()) };
    Ok(())
}

/// Text in a fixed field, padded with spaces, cut between characters.
fn text<const N: usize>(s: &str) -> [u8; N] {
    let mut out = [b' '; N];
    let mut n = s.len().min(N);
    while !s.is_char_boundary(n) {
        n -= 1;
    }
    out[..n].copy_from_slice(&s.as_bytes()[..n]);
    out
}

fn number(v: CK_ULONG) -> Vec<u8> {
    v.to_ne_bytes().to_vec()
}

fn flag(v: bool) -> Vec<u8> {
    vec![if v { CK_TRUE } else { CK_FALSE }]
}

fn version(major: u8, minor: u8) -> CK_VERSION {
    CK_VERSION { major, minor }
}

// --- Attributes ------------------------------------------------------------

/// SubjectPublicKeyInfo (RFC 9881, RFC 9935: an algorithm without parameters).
fn public_key_info(kind: Kind, public: &[u8]) -> Vec<u8> {
    let oid = match kind {
        Kind::Sign(s) => s.oid(),
        Kind::Kem(s) => s.oid(),
    };
    let n = oid.len() as u8;
    let bits = (public.len() + 1) as u16;
    let all = u16::from(n) + 4 + 4 + bits;
    let mut d = vec![0x30, 0x82];
    d.extend(all.to_be_bytes());
    d.extend([0x30, n + 2, 0x06, n]);
    d.extend(oid);
    d.extend([0x03, 0x82]);
    d.extend(bits.to_be_bytes());
    d.push(0);
    d.extend(public);
    d
}

/// CKA_KEY_TYPE, the mechanism, and CKA_PARAMETER_SET.
fn numbers(kind: Kind) -> (CK_KEY_TYPE, CK_MECHANISM_TYPE, CK_ULONG) {
    let (key_type, mechanism, set) = match kind {
        Kind::Sign(MlDsa65) => (CKK_ML_DSA, CKM_ML_DSA, CKP_ML_DSA_65),
        Kind::Sign(MlDsa87) => (CKK_ML_DSA, CKM_ML_DSA, CKP_ML_DSA_87),
        Kind::Kem(MlKem768) => (CKK_ML_KEM, CKM_ML_KEM, CKP_ML_KEM_768),
        Kind::Kem(MlKem1024) => (CKK_ML_KEM, CKM_ML_KEM, CKP_ML_KEM_1024),
    };
    (key_type, mechanism, set as CK_ULONG)
}

/// The value of an attribute of one of a key's two objects.
fn attribute(k: &Key, private: bool, t: CK_ATTRIBUTE_TYPE) -> Rv<Vec<u8>> {
    let class = if private {
        CKO_PRIVATE_KEY
    } else {
        CKO_PUBLIC_KEY
    };
    let (key_type, mechanism, set) = numbers(k.kind);
    let signs = matches!(k.kind, Kind::Sign(_));
    Ok(match t {
        CKA_CLASS => number(class),
        CKA_KEY_TYPE => number(key_type),
        CKA_PARAMETER_SET => number(set),
        CKA_ID => k.id.clone(),
        CKA_LABEL => k.label.clone().into_bytes(),
        // Both objects need a login (see `Slot::look`).
        CKA_TOKEN | CKA_PRIVATE | CKA_MODIFIABLE | CKA_DESTROYABLE => flag(true),
        CKA_COPYABLE | CKA_DERIVE => flag(false),
        // The device doesn't say where a key was made: it can come from a backup.
        CKA_LOCAL => flag(false),
        CKA_KEY_GEN_MECHANISM => number(CK_UNAVAILABLE_INFORMATION),
        CKA_ALLOWED_MECHANISMS => number(mechanism),
        CKA_PUBLIC_KEY_INFO => public_key_info(k.kind, &k.public),
        CKA_START_DATE | CKA_END_DATE | CKA_SUBJECT => Vec::new(),
        CKA_VALUE | CKA_SEED if private => return Err(CKR_ATTRIBUTE_SENSITIVE),
        CKA_VALUE => k.public.clone(),
        CKA_SENSITIVE | CKA_ALWAYS_SENSITIVE if private => flag(true),
        CKA_SIGN if private => flag(signs),
        CKA_DECAPSULATE if private => flag(!signs),
        CKA_SIGN_RECOVER
        | CKA_DECRYPT
        | CKA_UNWRAP
        | CKA_EXTRACTABLE
        | CKA_WRAP_WITH_TRUSTED
        | CKA_ALWAYS_AUTHENTICATE
            if private =>
        {
            flag(false)
        }
        // A key of the main chip leaves it in an encrypted backup.
        CKA_NEVER_EXTRACTABLE if private => flag(false),
        CKA_VERIFY if !private => flag(signs),
        CKA_ENCAPSULATE if !private => flag(!signs),
        CKA_VERIFY_RECOVER | CKA_ENCRYPT | CKA_WRAP | CKA_TRUSTED if !private => flag(false),
        _ => return Err(CKR_ATTRIBUTE_TYPE_INVALID),
    })
}

fn secret_attribute(s: &Secret, t: CK_ATTRIBUTE_TYPE) -> Rv<Zeroizing<Vec<u8>>> {
    Ok(Zeroizing::new(match t {
        CKA_CLASS => number(CKO_SECRET_KEY),
        CKA_KEY_TYPE => number(s.key_type),
        CKA_ID => s.id.clone(),
        CKA_LABEL => s.label.clone().into_bytes(),
        CKA_VALUE => s.value.to_vec(),
        CKA_VALUE_LEN => number(s.value.len() as CK_ULONG),
        CKA_PRIVATE | CKA_DESTROYABLE | CKA_EXTRACTABLE => flag(true),
        CKA_KEY_GEN_MECHANISM => number(CK_UNAVAILABLE_INFORMATION),
        CKA_START_DATE | CKA_END_DATE => Vec::new(),
        // The program uses the value itself: this module has nothing to do with it.
        CKA_TOKEN
        | CKA_MODIFIABLE
        | CKA_COPYABLE
        | CKA_LOCAL
        | CKA_SENSITIVE
        | CKA_ALWAYS_SENSITIVE
        | CKA_NEVER_EXTRACTABLE
        | CKA_ENCRYPT
        | CKA_DECRYPT
        | CKA_SIGN
        | CKA_VERIFY
        | CKA_WRAP
        | CKA_UNWRAP
        | CKA_DERIVE
        | CKA_TRUSTED
        | CKA_WRAP_WITH_TRUSTED => flag(false),
        _ => return Err(CKR_ATTRIBUTE_TYPE_INVALID),
    }))
}

/// A template as (type, value) pairs.
///
/// # Safety
/// `p` points at `n` attributes whose pointers and lengths are right.
unsafe fn template<'a>(
    p: *const CK_ATTRIBUTE,
    n: CK_ULONG,
) -> Rv<Vec<(CK_ATTRIBUTE_TYPE, &'a [u8])>> {
    // SAFETY: by the caller's promise, here and below.
    let list = unsafe { slice(p, n) }?;
    list.iter()
        .map(|a| {
            Ok((a.type_, unsafe {
                slice(a.pValue.cast::<u8>(), a.ulValueLen)
            }?))
        })
        .collect()
}

fn as_text(v: &[u8]) -> Rv<String> {
    String::from_utf8(v.to_vec()).map_err(|_| CKR_ATTRIBUTE_VALUE_INVALID)
}

// --- General ---------------------------------------------------------------

pub unsafe extern "C" fn C_Initialize(args: *mut c_void) -> CK_RV {
    guard(|| {
        if !args.is_null() {
            // SAFETY: not null, so it is a CK_C_INITIALIZE_ARGS.
            let a = unsafe { &*args.cast::<CK_C_INITIALIZE_ARGS>() };
            if !a.pReserved.is_null() {
                return Err(CKR_ARGUMENTS_BAD);
            }
        }
        let mut state = lock();
        let pid = std::process::id();
        if state.as_ref().is_some_and(|m| m.pid == pid) {
            return Err(CKR_CRYPTOKI_ALREADY_INITIALIZED);
        }
        // Closing what belongs to the parent of a fork() would close it
        // for the parent too.
        std::mem::forget(state.take());
        let pcsc = pcsc::Context::establish(pcsc::Scope::User).map_err(|_| CKR_DEVICE_ERROR)?;
        *state = Some(Module {
            pid,
            pcsc,
            slots: Vec::new(),
            sessions: BTreeMap::new(),
            last_session: 0,
            secrets: Vec::new(),
        });
        Ok(())
    })
}

pub unsafe extern "C" fn C_Finalize(reserved: *mut c_void) -> CK_RV {
    if !reserved.is_null() {
        return CKR_ARGUMENTS_BAD;
    }
    guard(|| {
        let mut state = lock();
        match state.as_mut() {
            Some(m) if m.pid == std::process::id() => {
                m.sessions.clear();
                m.slots.iter_mut().for_each(Slot::logout);
                *state = None;
                Ok(())
            }
            _ => Err(CKR_CRYPTOKI_NOT_INITIALIZED),
        }
    })
}

pub unsafe extern "C" fn C_GetInfo(info: *mut CK_INFO) -> CK_RV {
    call(|_| {
        write(
            info,
            CK_INFO {
                cryptokiVersion: version(3, 2),
                manufacturerID: text("pico2hsm"),
                flags: 0,
                libraryDescription: text("Post-quantum keys of a pico2hsm"),
                libraryVersion: version(0, 2),
            },
        )
    })
}

/// # Safety
/// As PKCS#11 describes: `list` points at a pointer.
#[no_mangle]
pub unsafe extern "C" fn C_GetFunctionList(list: *mut *mut CK_FUNCTION_LIST) -> CK_RV {
    guard(|| write(list, std::ptr::addr_of!(table::V2_40).cast_mut()))
}

const NAME: &[u8] = b"PKCS 11\0";

fn interfaces() -> [CK_INTERFACE; 3] {
    // Newest first: the first is what a caller gets who asks for any.
    [
        std::ptr::addr_of!(table::V3_2).cast::<c_void>(),
        std::ptr::addr_of!(table::V3_0).cast(),
        std::ptr::addr_of!(table::V2_40).cast(),
    ]
    .map(|p| CK_INTERFACE {
        pInterfaceName: NAME.as_ptr().cast_mut(),
        pFunctionList: p.cast_mut(),
        flags: 0,
    })
}

/// # Safety
/// As PKCS#11 describes.
#[no_mangle]
pub unsafe extern "C" fn C_GetInterfaceList(
    list: *mut CK_INTERFACE,
    count: *mut CK_ULONG,
) -> CK_RV {
    guard(|| give(&interfaces(), list, count))
}

struct Interfaces([CK_INTERFACE; 3]);
// SAFETY: they point only at constants.
unsafe impl Send for Interfaces {}
unsafe impl Sync for Interfaces {}
static INTERFACES: std::sync::OnceLock<Interfaces> = std::sync::OnceLock::new();

/// # Safety
/// As PKCS#11 describes: `name` is null or ends with a 0, `wanted` is null
/// or a version.
#[no_mangle]
pub unsafe extern "C" fn C_GetInterface(
    name: *mut CK_UTF8CHAR,
    wanted: *mut CK_VERSION,
    out: *mut *mut CK_INTERFACE,
    flags: CK_FLAGS,
) -> CK_RV {
    guard(|| {
        // SAFETY: by the caller's promise.
        let known = name.is_null()
            || unsafe { std::ffi::CStr::from_ptr(name.cast()) }.to_bytes_with_nul() == NAME;
        if !known || flags != 0 {
            return Err(CKR_FUNCTION_FAILED);
        }
        let all = INTERFACES.get_or_init(|| Interfaces(interfaces()));
        let found = all.0.iter().find(|i| {
            // SAFETY: every table starts with its version; `wanted` as above.
            wanted.is_null()
                || unsafe {
                    let v = &*i.pFunctionList.cast::<CK_VERSION>();
                    (v.major, v.minor) == ((*wanted).major, (*wanted).minor)
                }
        });
        let found = found.ok_or(CKR_FUNCTION_FAILED)?;
        write(out, std::ptr::from_ref(found).cast_mut())
    })
}

pub unsafe extern "C" fn C_GetFunctionStatus(_: CK_SESSION_HANDLE) -> CK_RV {
    CKR_FUNCTION_NOT_PARALLEL
}

pub unsafe extern "C" fn C_CancelFunction(_: CK_SESSION_HANDLE) -> CK_RV {
    CKR_FUNCTION_NOT_PARALLEL
}

// --- Slots and tokens ------------------------------------------------------

pub unsafe extern "C" fn C_GetSlotList(
    with_token: CK_BBOOL,
    list: *mut CK_SLOT_ID,
    count: *mut CK_ULONG,
) -> CK_RV {
    call(|m| {
        if list.is_null() || m.slots.is_empty() {
            m.find_readers()?;
        }
        let mut ids = Vec::new();
        for i in 0..m.slots.len() {
            // Busy counts as present: another program is logged in.
            let present = !matches!(
                m.device(i, |_| Ok(())),
                Err(CKR_TOKEN_NOT_PRESENT | CKR_TOKEN_NOT_RECOGNIZED | CKR_DEVICE_REMOVED)
            );
            m.release(i);
            if present || with_token == CK_FALSE {
                ids.push(i as CK_SLOT_ID);
            }
        }
        give(&ids, list, count)
    })
}

pub unsafe extern "C" fn C_GetSlotInfo(id: CK_SLOT_ID, info: *mut CK_SLOT_INFO) -> CK_RV {
    call(|m| {
        let reader = m.slot(id)?.reader.to_string_lossy().into_owned();
        let i = id as usize;
        let absent = matches!(
            m.device(i, |_| Ok(())),
            Err(CKR_TOKEN_NOT_PRESENT | CKR_TOKEN_NOT_RECOGNIZED | CKR_DEVICE_REMOVED)
        );
        m.release(i);
        write(
            info,
            CK_SLOT_INFO {
                slotDescription: text(&reader),
                manufacturerID: text("PC/SC"),
                flags: CKF_HW_SLOT
                    | CKF_REMOVABLE_DEVICE
                    | if absent { 0 } else { CKF_TOKEN_PRESENT },
                hardwareVersion: version(0, 0),
                firmwareVersion: version(0, 0),
            },
        )
    })
}

/// The board's serial number, which its USB name has in brackets.
fn serial(reader: &str) -> &str {
    let inside = reader.split(['(', ')', '[', ']']);
    inside
        .filter(|s| s.len() >= 8 && s.bytes().all(|b| b.is_ascii_hexdigit()))
        .last()
        .unwrap_or("0")
}

pub unsafe extern "C" fn C_GetTokenInfo(id: CK_SLOT_ID, info: *mut CK_TOKEN_INFO) -> CK_RV {
    call(|m| {
        let reader = m.slot(id)?.reader.to_string_lossy().into_owned();
        let i = id as usize;
        let open = m.sessions.values().filter(|s| s.slot == i).count();
        let writable = m.sessions.values().filter(|s| s.slot == i && s.writable);
        let writable = writable.count();
        let r = m.device(i, |s| {
            s.device()?
                .run(|c| Ok((c.label(), c.attempts()?, c.pin_entry()?)))
        });
        m.release(i);
        let (label, attempts, entry) = r?;
        let mut flags = CKF_RNG | CKF_LOGIN_REQUIRED | CKF_TOKEN_INITIALIZED;
        flags |= match attempts {
            None => 0,
            Some(0) => CKF_USER_PIN_INITIALIZED | CKF_USER_PIN_LOCKED,
            Some(1) => CKF_USER_PIN_INITIALIZED | CKF_USER_PIN_FINAL_TRY,
            Some(2) => CKF_USER_PIN_INITIALIZED | CKF_USER_PIN_COUNT_LOW,
            Some(_) => CKF_USER_PIN_INITIALIZED,
        };
        if entry == PinEntry::Box {
            flags |= CKF_PROTECTED_AUTHENTICATION_PATH;
        }
        let mut token: CK_TOKEN_INFO = CK_TOKEN_INFO {
            label: text(label.as_deref().unwrap_or("pico2hsm")),
            manufacturerID: text("pico2hsm"),
            model: text("ML-DSA ML-KEM"),
            flags,
            ulMaxSessionCount: CK_EFFECTIVELY_INFINITE as CK_ULONG,
            ulSessionCount: open as CK_ULONG,
            ulMaxRwSessionCount: CK_EFFECTIVELY_INFINITE as CK_ULONG,
            ulRwSessionCount: writable as CK_ULONG,
            ulMaxPinLen: 16,
            ulMinPinLen: 6,
            ulTotalPublicMemory: CK_UNAVAILABLE_INFORMATION,
            ulFreePublicMemory: CK_UNAVAILABLE_INFORMATION,
            ulTotalPrivateMemory: CK_UNAVAILABLE_INFORMATION,
            ulFreePrivateMemory: CK_UNAVAILABLE_INFORMATION,
            hardwareVersion: version(0, 0),
            firmwareVersion: version(0, 0),
            ..Default::default()
        };
        let number: [u8; 16] = text(serial(&reader));
        for (to, from) in token.serialNumber.iter_mut().zip(number) {
            *to = from as _;
        }
        write(info, token)
    })
}

pub unsafe extern "C" fn C_GetMechanismList(
    id: CK_SLOT_ID,
    list: *mut CK_MECHANISM_TYPE,
    count: *mut CK_ULONG,
) -> CK_RV {
    call(|m| {
        m.slot(id)?;
        give(
            &[
                CKM_ML_DSA_KEY_PAIR_GEN,
                CKM_ML_DSA,
                CKM_ML_KEM_KEY_PAIR_GEN,
                CKM_ML_KEM,
            ],
            list,
            count,
        )
    })
}

pub unsafe extern "C" fn C_GetMechanismInfo(
    id: CK_SLOT_ID,
    mechanism: CK_MECHANISM_TYPE,
    info: *mut CK_MECHANISM_INFO,
) -> CK_RV {
    call(|m| {
        m.slot(id)?;
        let (small, large) = (MlDsa65.pk_len(), MlDsa87.pk_len());
        let (kem_small, kem_large) = (MlKem768.ek_len(), MlKem1024.ek_len());
        let (flags, min, max) = match mechanism {
            CKM_ML_DSA_KEY_PAIR_GEN => (CKF_GENERATE_KEY_PAIR, small, large),
            CKM_ML_DSA => (CKF_SIGN | CKF_VERIFY, small, large),
            CKM_ML_KEM_KEY_PAIR_GEN => (CKF_GENERATE_KEY_PAIR, kem_small, kem_large),
            CKM_ML_KEM => (CKF_ENCAPSULATE | CKF_DECAPSULATE, kem_small, kem_large),
            _ => return Err(CKR_MECHANISM_INVALID),
        };
        write(
            info,
            CK_MECHANISM_INFO {
                ulMinKeySize: min as CK_ULONG,
                ulMaxKeySize: max as CK_ULONG,
                flags: CKF_HW | flags,
            },
        )
    })
}

// --- Sessions --------------------------------------------------------------

pub unsafe extern "C" fn C_OpenSession(
    id: CK_SLOT_ID,
    flags: CK_FLAGS,
    _app: *mut c_void,
    _notify: CK_NOTIFY,
    out: *mut CK_SESSION_HANDLE,
) -> CK_RV {
    call(|m| {
        if flags & CKF_SERIAL_SESSION == 0 {
            return Err(CKR_SESSION_PARALLEL_NOT_SUPPORTED);
        }
        m.slot(id)?;
        let slot = id as usize;
        m.device(slot, |_| Ok(()))?;
        m.last_session += 1;
        write(out, m.last_session)?;
        let session = Session {
            slot,
            writable: flags & CKF_RW_SESSION != 0,
            ..Default::default()
        };
        m.sessions.insert(m.last_session, session);
        Ok(())
    })
}

pub unsafe extern "C" fn C_CloseSession(h: CK_SESSION_HANDLE) -> CK_RV {
    call(|m| {
        let s = m.sessions.remove(&h).ok_or(CKR_SESSION_HANDLE_INVALID)?;
        m.secrets.retain(|x| x.session != h);
        m.release(s.slot);
        Ok(())
    })
}

pub unsafe extern "C" fn C_CloseAllSessions(id: CK_SLOT_ID) -> CK_RV {
    call(|m| {
        m.slot(id)?;
        m.end_sessions(id as usize);
        m.release(id as usize);
        Ok(())
    })
}

pub unsafe extern "C" fn C_GetSessionInfo(
    h: CK_SESSION_HANDLE,
    info: *mut CK_SESSION_INFO,
) -> CK_RV {
    call(|m| {
        let (slot, writable) = {
            let s = m.session(h)?;
            (s.slot, s.writable)
        };
        let state = match (m.slots[slot].logged_in, writable) {
            (false, false) => CKS_RO_PUBLIC_SESSION,
            (false, true) => CKS_RW_PUBLIC_SESSION,
            (true, false) => CKS_RO_USER_FUNCTIONS,
            (true, true) => CKS_RW_USER_FUNCTIONS,
        };
        write(
            info,
            CK_SESSION_INFO {
                slotID: slot as CK_SLOT_ID,
                state,
                flags: CKF_SERIAL_SESSION | if writable { CKF_RW_SESSION } else { 0 },
                ulDeviceError: 0,
            },
        )
    })
}

pub unsafe extern "C" fn C_SessionCancel(h: CK_SESSION_HANDLE, flags: CK_FLAGS) -> CK_RV {
    call(|m| {
        let s = m.session(h)?;
        if flags & CKF_FIND_OBJECTS != 0 {
            s.found = None;
        }
        if flags & CKF_SIGN != 0 {
            s.sign = None;
        }
        if flags & CKF_VERIFY != 0 {
            s.verify = None;
        }
        Ok(())
    })
}

pub unsafe extern "C" fn C_Login(
    h: CK_SESSION_HANDLE,
    user: CK_USER_TYPE,
    pin: *mut CK_UTF8CHAR,
    len: CK_ULONG,
) -> CK_RV {
    call(|m| {
        let slot = m.session(h)?.slot;
        if user != CKU_USER {
            // The security officer's work is sc-hsm-tool's and mldsa-ca.py's.
            return Err(CKR_USER_TYPE_INVALID);
        }
        if m.slots[slot].logged_in {
            return Err(CKR_USER_ALREADY_LOGGED_IN);
        }
        // SAFETY: the caller's PIN and its length.
        // None, or an empty one: to be typed on the box.
        let pin = match len {
            0 => None,
            _ => Some(unsafe { slice(pin, len) }?),
        };
        m.device(slot, |s| {
            let d = s.device()?;
            let entry = d.run(|c| c.pin_entry())?;
            match pin {
                None if entry == PinEntry::Pc => return Err(CKR_PIN_LEN_RANGE),
                None => tell("type the user PIN on the box"),
                // It would refuse it, so don't let it cross USB.
                Some(_) if entry == PinEntry::Box => {
                    tell("this box takes its PIN from its own keys only: log in without one");
                    return Err(CKR_PIN_INVALID);
                }
                // An empty PIN asks for the attempts left.
                Some(p) if !(6..=16).contains(&p.len()) => return Err(CKR_PIN_LEN_RANGE),
                Some(_) => {}
            }
            d.exclusive(true);
            let r = d.run(|c| c.login(pin));
            if r.is_err() {
                d.exclusive(false);
            }
            r?;
            s.logged_in = true;
            Ok(())
        })
    })
}

pub unsafe extern "C" fn C_LoginUser(
    h: CK_SESSION_HANDLE,
    user: CK_USER_TYPE,
    pin: *mut CK_UTF8CHAR,
    len: CK_ULONG,
    _name: *mut CK_UTF8CHAR,
    name_len: CK_ULONG,
) -> CK_RV {
    if name_len != 0 {
        return CKR_ARGUMENTS_BAD; // the device has one user
    }
    // SAFETY: the same arguments.
    unsafe { C_Login(h, user, pin, len) }
}

pub unsafe extern "C" fn C_Logout(h: CK_SESSION_HANDLE) -> CK_RV {
    call(|m| {
        let slot = m.session(h)?.slot;
        if !m.slots[slot].logged_in {
            return Err(CKR_USER_NOT_LOGGED_IN);
        }
        m.slots[slot].logout();
        for s in m.sessions.values_mut().filter(|s| s.slot == slot) {
            (s.found, s.sign, s.verify) = (None, None, None);
        }
        let sessions = &m.sessions;
        m.secrets
            .retain(|x| sessions.get(&x.session).is_some_and(|s| s.slot != slot));
        Ok(())
    })
}

// --- Objects ---------------------------------------------------------------

pub unsafe extern "C" fn C_FindObjectsInit(
    h: CK_SESSION_HANDLE,
    attributes: *mut CK_ATTRIBUTE,
    n: CK_ULONG,
) -> CK_RV {
    call(|m| {
        let s = m.session(h)?;
        if s.found.is_some() {
            return Err(CKR_OPERATION_ACTIVE);
        }
        let slot = s.slot;
        // SAFETY: the caller's template.
        let wanted = unsafe { template(attributes, n) }?;
        m.device(slot, Slot::look)?;
        let mut found = Vec::new();
        for k in &m.slots[slot].keys {
            for private in [true, false] {
                let fits = |&(t, v): &(_, &[u8])| attribute(k, private, t).is_ok_and(|x| x == v);
                if wanted.iter().all(fits) {
                    found.push(k.handle + CK_OBJECT_HANDLE::from(!private));
                }
            }
        }
        for x in &m.secrets {
            let here = m.sessions.get(&x.session).is_some_and(|s| s.slot == slot);
            let fits = |&(t, v): &(_, &[u8])| secret_attribute(x, t).is_ok_and(|x| **x == *v);
            if here && wanted.iter().all(fits) {
                found.push(x.handle);
            }
        }
        m.session(h)?.found = Some(found);
        Ok(())
    })
}

pub unsafe extern "C" fn C_FindObjects(
    h: CK_SESSION_HANDLE,
    out: *mut CK_OBJECT_HANDLE,
    room: CK_ULONG,
    count: *mut CK_ULONG,
) -> CK_RV {
    call(|m| {
        let s = m.session(h)?;
        let found = s.found.as_mut().ok_or(CKR_OPERATION_NOT_INITIALIZED)?;
        if out.is_null() || count.is_null() {
            return Err(CKR_ARGUMENTS_BAD);
        }
        let n = found.len().min(usize::try_from(room).unwrap_or(usize::MAX));
        for (i, o) in found.drain(..n).enumerate() {
            // SAFETY: `out` has room for `room` >= n handles.
            unsafe { out.add(i).write(o) };
        }
        write(count, n as CK_ULONG)
    })
}

pub unsafe extern "C" fn C_FindObjectsFinal(h: CK_SESSION_HANDLE) -> CK_RV {
    call(|m| match m.session(h)?.found.take() {
        Some(_) => Ok(()),
        None => Err(CKR_OPERATION_NOT_INITIALIZED),
    })
}

pub unsafe extern "C" fn C_GetAttributeValue(
    h: CK_SESSION_HANDLE,
    object: CK_OBJECT_HANDLE,
    attributes: *mut CK_ATTRIBUTE,
    n: CK_ULONG,
) -> CK_RV {
    call(|m| {
        let secret = m.secret(h, object)?;
        let key = match secret {
            Some(_) => None,
            None => Some(m.object(h, object)?.1),
        };
        if attributes.is_null() {
            return Err(CKR_ARGUMENTS_BAD);
        }
        // All that can be answered is, and the last trouble is reported.
        let mut result = Ok(());
        for i in 0..usize::try_from(n).map_err(|_| CKR_ARGUMENTS_BAD)? {
            // SAFETY: the caller's template has n entries.
            let a = unsafe { &mut *attributes.add(i) };
            let value = match (secret, &key) {
                (Some(i), _) => secret_attribute(&m.secrets[i], a.type_),
                (None, Some(k)) => attribute(k, object & 1 == 0, a.type_).map(Zeroizing::new),
                (None, None) => Err(CKR_OBJECT_HANDLE_INVALID),
            };
            let r = value.and_then(|v| give(&v, a.pValue.cast::<u8>(), &mut a.ulValueLen));
            if let Err(e) = r {
                a.ulValueLen = CK_UNAVAILABLE_INFORMATION;
                result = Err(e);
            }
        }
        result
    })
}

/// Checks on a session that is to change something.
fn may_write(m: &mut Module, h: CK_SESSION_HANDLE) -> Rv<usize> {
    let s = m.session(h)?;
    let (slot, writable) = (s.slot, s.writable);
    if !m.slots[slot].logged_in {
        return Err(CKR_USER_NOT_LOGGED_IN);
    }
    if !writable {
        return Err(CKR_SESSION_READ_ONLY);
    }
    Ok(slot)
}

/// Only the ID and the label can change.
pub unsafe extern "C" fn C_SetAttributeValue(
    h: CK_SESSION_HANDLE,
    object: CK_OBJECT_HANDLE,
    attributes: *mut CK_ATTRIBUTE,
    n: CK_ULONG,
) -> CK_RV {
    call(|m| {
        let slot = may_write(m, h)?;
        let (_, mut key) = m.object(h, object)?;
        // SAFETY: the caller's template.
        for (t, v) in unsafe { template(attributes, n) }? {
            match t {
                CKA_ID => key.id = v.to_vec(),
                CKA_LABEL => key.label = as_text(v)?,
                _ => return Err(CKR_ATTRIBUTE_READ_ONLY),
            }
        }
        let file = name_file(&key.public, &key.id, &key.label)?;
        m.device(slot, |s| {
            s.device()?.run(|c| c.write_name(key.number, &file))?;
            if let Some(k) = s.keys.iter_mut().find(|k| k.handle == key.handle) {
                *k = key;
            }
            Ok(())
        })
    })
}

/// Erases the key on the device, for good.
pub unsafe extern "C" fn C_DestroyObject(h: CK_SESSION_HANDLE, object: CK_OBJECT_HANDLE) -> CK_RV {
    call(|m| {
        if let Some(i) = m.secret(h, object)? {
            m.secrets.remove(i); // wiped as it goes
            return Ok(());
        }
        let slot = may_write(m, h)?;
        let (_, key) = m.object(h, object)?;
        if object & 1 == 1 {
            // The public key is not stored; it belongs to the private one.
            return Err(CKR_ACTION_PROHIBITED);
        }
        m.device(slot, |s| {
            s.device()?.run(|c| {
                // Never erase a key that took this one's place.
                match c.public_key(key.number)? {
                    Some((_, p)) if p == key.public => c.delete(key.number),
                    _ => Err(CKR_OBJECT_HANDLE_INVALID),
                }
            })?;
            s.keys.retain(|k| k.handle != key.handle);
            Ok(())
        })
    })
}

/// What a new key's template may say, and the ID and label in it.
fn new_key_template(
    key_type: CK_KEY_TYPE,
    list: &[(CK_ATTRIBUTE_TYPE, &[u8])],
    names: &mut Names,
) -> Rv<()> {
    let yes = |v: &[u8]| match v {
        [CK_FALSE] => Ok(false),
        [_] => Ok(true),
        _ => Err(CKR_ATTRIBUTE_VALUE_INVALID),
    };
    for &(t, v) in list {
        let fits = match t {
            CKA_ID => {
                if !v.is_empty() {
                    names.id = Some(v.to_vec());
                }
                true
            }
            CKA_LABEL => {
                names.label = Some(as_text(v)?);
                true
            }
            CKA_PARAMETER_SET => {
                let kind = KINDS.into_iter().find(|k| {
                    let (t, _, set) = numbers(*k);
                    t == key_type && v == number(set)
                });
                let same = names.kind.is_none() || names.kind == kind;
                names.kind = kind;
                same && kind.is_some()
            }
            CKA_KEY_TYPE => v == number(key_type),
            CKA_SIGN | CKA_VERIFY => key_type == CKK_ML_DSA || !yes(v)?,
            CKA_ENCAPSULATE | CKA_DECAPSULATE => key_type == CKK_ML_KEM || !yes(v)?,
            CKA_TOKEN => {
                names.token |= yes(v)?;
                yes(v)?
            }
            CKA_SENSITIVE => yes(v)?,
            CKA_EXTRACTABLE
            | CKA_DECRYPT
            | CKA_ENCRYPT
            | CKA_UNWRAP
            | CKA_WRAP
            | CKA_DERIVE
            | CKA_ALWAYS_AUTHENTICATE => !yes(v)?,
            // The rest has one value here and does no harm.
            _ => true,
        };
        if !fits {
            return Err(CKR_TEMPLATE_INCONSISTENT);
        }
    }
    Ok(())
}

#[derive(Default)]
struct Names {
    id: Option<Vec<u8>>,
    label: Option<String>,
    token: bool,
    kind: Option<Kind>,
}

const KINDS: [Kind; 4] = [
    Kind::Sign(MlDsa65),
    Kind::Sign(MlDsa87),
    Kind::Kem(MlKem768),
    Kind::Kem(MlKem1024),
];

pub unsafe extern "C" fn C_GenerateKeyPair(
    h: CK_SESSION_HANDLE,
    mechanism: *mut CK_MECHANISM,
    public: *mut CK_ATTRIBUTE,
    n_public: CK_ULONG,
    private: *mut CK_ATTRIBUTE,
    n_private: CK_ULONG,
    out_public: *mut CK_OBJECT_HANDLE,
    out_private: *mut CK_OBJECT_HANDLE,
) -> CK_RV {
    call(|m| {
        let slot = may_write(m, h)?;
        if mechanism.is_null() || out_public.is_null() || out_private.is_null() {
            return Err(CKR_ARGUMENTS_BAD);
        }
        // SAFETY: not null; the caller's templates.
        let key_type = match unsafe { (*mechanism).mechanism } {
            CKM_ML_DSA_KEY_PAIR_GEN => CKK_ML_DSA,
            CKM_ML_KEM_KEY_PAIR_GEN => CKK_ML_KEM,
            _ => return Err(CKR_MECHANISM_INVALID),
        };
        let mut names = Names::default();
        new_key_template(
            key_type,
            &unsafe { template(public, n_public) }?,
            &mut names,
        )?;
        new_key_template(
            key_type,
            &unsafe { template(private, n_private) }?,
            &mut names,
        )?;
        let kind = names.kind.ok_or(CKR_TEMPLATE_INCOMPLETE)?;
        if !names.token {
            return Err(CKR_TEMPLATE_INCONSISTENT); // the device has no temporary keys
        }
        // PKCS#11 has no attribute for these two.
        let w72 = match option("PICO2HSM_NEW_KEYS").as_deref() {
            None | Some("main") => false,
            Some("w72") => true,
            Some(_) => return Err(CKR_ARGUMENTS_BAD),
        };
        let signs = matches!(kind, Kind::Sign(_));
        let allow_hash = signs && option("PICO2HSM_ALLOW_HASH").is_some_and(|v| v != "0");
        if w72 && (allow_hash || kind != Kind::Sign(MlDsa87)) {
            return Err(CKR_TEMPLATE_INCONSISTENT); // the W72 makes ML-DSA-87, and signs no hash
        }
        m.device(slot, |s| {
            s.look()?;
            s.seen += 2;
            let handle = s.seen;
            let key = s.device()?.run(|c| {
                // In one transaction: a new key replaces one with its number.
                let taken = c.keys()?;
                let number = (1..0xF0)
                    .find(|k| !taken.contains(k))
                    .ok_or(CKR_DEVICE_MEMORY)?;
                let id = names.id.unwrap_or_else(|| vec![number]);
                let label = names.label.unwrap_or_else(|| default_label(kind, number));
                name_file(&[], &id, &label)?; // refuse before making the key
                let public = c.generate(number, kind, w72, allow_hash)?;
                let key = Key {
                    number,
                    handle,
                    id,
                    label,
                    kind,
                    public,
                };
                let file = name_file(&key.public, &key.id, &key.label)?;
                if let Err(e) = c.write_name(number, &file) {
                    let _ = c.delete(number);
                    return Err(e);
                }
                Ok(key)
            })?;
            s.keys.push(key);
            write(out_private, handle)?;
            write(out_public, handle + 1)
        })
    })
}

// --- Signing ---------------------------------------------------------------

/// Pure ML-DSA with an empty context, and hedged: what the device does.
///
/// # Safety
/// `mechanism` is null or a mechanism with a right parameter.
unsafe fn plain_mldsa(mechanism: *const CK_MECHANISM) -> Rv<()> {
    // SAFETY: by the caller's promise, here and below.
    let mech = unsafe { mechanism.as_ref() }.ok_or(CKR_ARGUMENTS_BAD)?;
    if mech.mechanism != CKM_ML_DSA {
        return Err(CKR_MECHANISM_INVALID);
    }
    if mech.pParameter.is_null() || mech.ulParameterLen == 0 {
        return Ok(());
    }
    if mech.ulParameterLen as usize != size_of::<CK_SIGN_ADDITIONAL_CONTEXT>() {
        return Err(CKR_MECHANISM_PARAM_INVALID);
    }
    // The caller's memory need not be aligned for it.
    let p = unsafe {
        mech.pParameter
            .cast::<CK_SIGN_ADDITIONAL_CONTEXT>()
            .read_unaligned()
    };
    if p.ulContextLen != 0 || p.hedgeVariant == CKH_DETERMINISTIC_REQUIRED {
        return Err(CKR_MECHANISM_PARAM_INVALID);
    }
    Ok(())
}

/// The key an operation names; `kem`: it has to be ML-KEM, or else ML-DSA.
fn key_for(
    m: &mut Module,
    h: CK_SESSION_HANDLE,
    object: CK_OBJECT_HANDLE,
    kem: bool,
) -> Rv<(usize, Key)> {
    let (slot, key) = m.object(h, object).map_err(|e| match e {
        CKR_OBJECT_HANDLE_INVALID => CKR_KEY_HANDLE_INVALID,
        e => e,
    })?;
    if matches!(key.kind, Kind::Kem(_)) != kem {
        return Err(CKR_KEY_TYPE_INCONSISTENT);
    }
    Ok((slot, key))
}

fn begin(m: &mut Module, h: CK_SESSION_HANDLE, object: CK_OBJECT_HANDLE) -> Rv<Operation> {
    let (_, key) = key_for(m, h, object, false)?;
    Ok(Operation {
        key,
        data: Vec::new(),
        parts: false,
    })
}

pub unsafe extern "C" fn C_SignInit(
    h: CK_SESSION_HANDLE,
    mechanism: *mut CK_MECHANISM,
    object: CK_OBJECT_HANDLE,
) -> CK_RV {
    call(|m| {
        let s = m.session(h)?;
        if mechanism.is_null() {
            s.sign = None; // PKCS#11 3.0: cancels
            return Ok(());
        }
        if s.sign.is_some() {
            return Err(CKR_OPERATION_ACTIVE);
        }
        // SAFETY: the caller's mechanism.
        unsafe { plain_mldsa(mechanism) }?;
        if object & 1 == 1 {
            return Err(CKR_KEY_FUNCTION_NOT_PERMITTED);
        }
        let op = begin(m, h, object)?;
        m.session(h)?.sign = Some(op);
        Ok(())
    })
}

/// FIPS 204 µ for pure ML-DSA with an empty context.
fn representative(public: &[u8], message: &[u8]) -> [u8; 64] {
    use sha3::digest::{ExtendableOutput, Update, XofReader};
    let mut tr = [0u8; 64];
    let mut mu = [0u8; 64];
    let mut x = sha3::Shake256::default();
    x.update(public);
    x.finalize_xof().read(&mut tr);
    let mut x = sha3::Shake256::default();
    x.update(&tr);
    x.update(&[0, 0]);
    x.update(message);
    x.finalize_xof().read(&mut mu);
    mu
}

fn finish_sign(
    m: &mut Module,
    h: CK_SESSION_HANDLE,
    more: &[u8],
    out: *mut CK_BYTE,
    len: *mut CK_ULONG,
) -> Rv<()> {
    let s = m.session(h)?;
    let slot = s.slot;
    let op = s.sign.as_mut().ok_or(CKR_OPERATION_NOT_INITIALIZED)?;
    if len.is_null() {
        s.sign = None;
        return Err(CKR_ARGUMENTS_BAD);
    }
    let Kind::Sign(set) = op.key.kind else {
        return Err(CKR_KEY_TYPE_INCONSISTENT);
    };
    let size = set.sig_len() as CK_ULONG;
    // Asking for the size, or too little room, leaves the operation as it was.
    // SAFETY: not null.
    let room = unsafe { len.read() };
    if out.is_null() || room < size {
        write(len, size)?;
        return if out.is_null() {
            Ok(())
        } else {
            Err(CKR_BUFFER_TOO_SMALL)
        };
    }
    op.data.extend_from_slice(more);
    let Some(Operation { key, data, .. }) = s.sign.take() else {
        return Err(CKR_OPERATION_NOT_INITIALIZED);
    };
    if !m.slots[slot].logged_in {
        return Err(CKR_USER_NOT_LOGGED_IN);
    }
    let sig = m.device(slot, |s| {
        let d = s.device()?;
        tell_to_press();
        if data.len() <= MAX_MESSAGE {
            d.run(|c| c.sign(key.number, set, &data, false))
        } else {
            let mu = representative(&key.public, &data);
            d.run(|c| c.sign(key.number, set, &mu, true))
        }
    })?;
    // The key may have been replaced since it was listed.
    if !verify(&key, &data, &sig[..]) {
        m.slots[slot].keys.retain(|k| k.handle != key.handle);
        return Err(CKR_DEVICE_ERROR);
    }
    give(&sig[..], out, len)
}

pub unsafe extern "C" fn C_Sign(
    h: CK_SESSION_HANDLE,
    data: *mut CK_BYTE,
    n: CK_ULONG,
    out: *mut CK_BYTE,
    len: *mut CK_ULONG,
) -> CK_RV {
    call(|m| {
        if m.session(h)?.sign.as_ref().is_some_and(|o| o.parts) {
            return Err(CKR_OPERATION_ACTIVE);
        }
        // SAFETY: the caller's message.
        let data = unsafe { slice(data, n) }?;
        finish_sign(m, h, data, out, len)
    })
}

pub unsafe extern "C" fn C_SignUpdate(
    h: CK_SESSION_HANDLE,
    data: *mut CK_BYTE,
    n: CK_ULONG,
) -> CK_RV {
    call(|m| {
        let op = m.session(h)?.sign.as_mut();
        // SAFETY: the caller's message.
        update(op, unsafe { slice(data, n) }?)
    })
}

pub unsafe extern "C" fn C_SignFinal(
    h: CK_SESSION_HANDLE,
    out: *mut CK_BYTE,
    len: *mut CK_ULONG,
) -> CK_RV {
    call(|m| finish_sign(m, h, &[], out, len))
}

fn update(op: Option<&mut Operation>, data: &[u8]) -> Rv<()> {
    let op = op.ok_or(CKR_OPERATION_NOT_INITIALIZED)?;
    op.data.extend_from_slice(data);
    op.parts = true;
    Ok(())
}

// --- Verifying, on the PC --------------------------------------------------

fn verify(key: &Key, data: &[u8], sig: &[u8]) -> bool {
    let message = mldsa::Message::Pure {
        msg: data,
        ctx: &[],
    };
    matches!(key.kind, Kind::Sign(set) if mldsa::verify(set, &key.public, message, sig))
}

pub unsafe extern "C" fn C_VerifyInit(
    h: CK_SESSION_HANDLE,
    mechanism: *mut CK_MECHANISM,
    object: CK_OBJECT_HANDLE,
) -> CK_RV {
    call(|m| {
        let s = m.session(h)?;
        if mechanism.is_null() {
            s.verify = None;
            return Ok(());
        }
        if s.verify.is_some() {
            return Err(CKR_OPERATION_ACTIVE);
        }
        // SAFETY: the caller's mechanism.
        unsafe { plain_mldsa(mechanism) }?;
        if object & 1 == 0 {
            return Err(CKR_KEY_FUNCTION_NOT_PERMITTED);
        }
        let op = begin(m, h, object)?;
        m.session(h)?.verify = Some(op);
        Ok(())
    })
}

fn finish_verify(m: &mut Module, h: CK_SESSION_HANDLE, more: &[u8], sig: &[u8]) -> Rv<()> {
    let op = m.session(h)?.verify.take();
    let mut op = op.ok_or(CKR_OPERATION_NOT_INITIALIZED)?;
    op.data.extend_from_slice(more);
    if !matches!(op.key.kind, Kind::Sign(set) if sig.len() == set.sig_len()) {
        return Err(CKR_SIGNATURE_LEN_RANGE);
    }
    if !verify(&op.key, &op.data, sig) {
        return Err(CKR_SIGNATURE_INVALID);
    }
    Ok(())
}

pub unsafe extern "C" fn C_Verify(
    h: CK_SESSION_HANDLE,
    data: *mut CK_BYTE,
    n: CK_ULONG,
    sig: *mut CK_BYTE,
    sig_len: CK_ULONG,
) -> CK_RV {
    // SAFETY: the caller's message and signature.
    call(|m| {
        finish_verify(m, h, unsafe { slice(data, n) }?, unsafe {
            slice(sig, sig_len)
        }?)
    })
}

pub unsafe extern "C" fn C_VerifyUpdate(
    h: CK_SESSION_HANDLE,
    data: *mut CK_BYTE,
    n: CK_ULONG,
) -> CK_RV {
    call(|m| {
        let op = m.session(h)?.verify.as_mut();
        // SAFETY: the caller's message.
        update(op, unsafe { slice(data, n) }?)
    })
}

pub unsafe extern "C" fn C_VerifyFinal(
    h: CK_SESSION_HANDLE,
    sig: *mut CK_BYTE,
    sig_len: CK_ULONG,
) -> CK_RV {
    // SAFETY: the caller's signature.
    call(|m| finish_verify(m, h, &[], unsafe { slice(sig, sig_len) }?))
}

// --- ML-KEM ----------------------------------------------------------------

/// # Safety
/// `mechanism` is null or a mechanism.
unsafe fn plain_mlkem(mechanism: *const CK_MECHANISM) -> Rv<()> {
    // SAFETY: by the caller's promise.
    let mech = unsafe { mechanism.as_ref() }.ok_or(CKR_ARGUMENTS_BAD)?;
    match mech.mechanism {
        CKM_ML_KEM if mech.ulParameterLen == 0 => Ok(()),
        CKM_ML_KEM => Err(CKR_MECHANISM_PARAM_INVALID),
        _ => Err(CKR_MECHANISM_INVALID),
    }
}

/// What the template of a secret may say.  It is a session object whose value
/// the program reads: nothing on the device could use it.
fn secret_template(list: &[(CK_ATTRIBUTE_TYPE, &[u8])]) -> Rv<Secret> {
    let mut s = Secret {
        session: 0,
        handle: 0,
        key_type: CKK_GENERIC_SECRET,
        id: Vec::new(),
        label: String::new(),
        value: Zeroizing::new(Vec::new()),
    };
    for &(t, v) in list {
        let fits = match t {
            CKA_CLASS => v == number(CKO_SECRET_KEY),
            CKA_KEY_TYPE => {
                let known = [CKK_GENERIC_SECRET, CKK_AES, CKK_HKDF];
                let found = known.into_iter().find(|k| v == number(*k));
                s.key_type = found.unwrap_or(s.key_type);
                found.is_some()
            }
            CKA_VALUE_LEN => v == number(mlkem::SECRET_LEN as CK_ULONG),
            CKA_ID => {
                s.id = v.to_vec();
                true
            }
            CKA_LABEL => {
                s.label = as_text(v)?;
                true
            }
            CKA_TOKEN | CKA_SENSITIVE => v == [CK_FALSE],
            CKA_EXTRACTABLE => v != [CK_FALSE],
            CKA_VALUE => false,
            // What it may be used for is up to the program that reads it.
            _ => true,
        };
        if !fits {
            return Err(CKR_TEMPLATE_INCONSISTENT);
        }
    }
    Ok(s)
}

fn keep(
    m: &mut Module,
    h: CK_SESSION_HANDLE,
    slot: usize,
    s: Secret,
    out: *mut CK_ULONG,
) -> Rv<()> {
    m.slots[slot].seen += 2;
    let handle = m.slots[slot].seen;
    write(out, handle)?;
    m.secrets.push(Secret {
        session: h,
        handle,
        ..s
    });
    Ok(())
}

/// On the PC: it takes only the public key.
pub unsafe extern "C" fn C_EncapsulateKey(
    h: CK_SESSION_HANDLE,
    mechanism: *mut CK_MECHANISM,
    object: CK_OBJECT_HANDLE,
    attributes: *mut CK_ATTRIBUTE,
    n: CK_ULONG,
    out: *mut CK_BYTE,
    len: *mut CK_ULONG,
    secret: *mut CK_OBJECT_HANDLE,
) -> CK_RV {
    call(|m| {
        // SAFETY: the caller's mechanism and template.
        unsafe { plain_mlkem(mechanism) }?;
        let (slot, key) = key_for(m, h, object, true)?;
        if object & 1 == 0 {
            return Err(CKR_KEY_FUNCTION_NOT_PERMITTED);
        }
        let mut s = secret_template(&unsafe { template(attributes, n) }?)?;
        let Kind::Kem(set) = key.kind else {
            return Err(CKR_KEY_TYPE_INCONSISTENT);
        };
        let mut ct = vec![0u8; set.ct_len()];
        // SAFETY: `len` is null or the caller's.
        let room = unsafe { len.as_ref() }.copied().unwrap_or(0);
        if out.is_null() || room < ct.len() as CK_ULONG {
            return give(&ct, out, len); // the size, or CKR_BUFFER_TOO_SMALL
        }
        if secret.is_null() {
            return Err(CKR_ARGUMENTS_BAD);
        }
        let mut random = Zeroizing::new([0u8; mlkem::RND_LEN]);
        getrandom::fill(&mut random[..]).map_err(|_| CKR_FUNCTION_FAILED)?;
        let value = mlkem::encapsulate(set, &key.public, &random, &mut ct);
        let value = value.map_err(|_| CKR_FUNCTION_FAILED)?;
        s.value.extend_from_slice(&value[..]);
        give(&ct, out, len)?;
        keep(m, h, slot, s, secret)
    })
}

/// On the device, after APPROVE.  A damaged ciphertext gives another secret
/// and no error: ML-KEM works like that.
pub unsafe extern "C" fn C_DecapsulateKey(
    h: CK_SESSION_HANDLE,
    mechanism: *mut CK_MECHANISM,
    object: CK_OBJECT_HANDLE,
    attributes: *mut CK_ATTRIBUTE,
    n: CK_ULONG,
    ciphertext: *mut CK_BYTE,
    len: CK_ULONG,
    secret: *mut CK_OBJECT_HANDLE,
) -> CK_RV {
    call(|m| {
        // SAFETY: the caller's mechanism, template and ciphertext.
        unsafe { plain_mlkem(mechanism) }?;
        let (slot, key) = key_for(m, h, object, true)?;
        if object & 1 == 1 {
            return Err(CKR_KEY_FUNCTION_NOT_PERMITTED);
        }
        let mut s = secret_template(&unsafe { template(attributes, n) }?)?;
        let ct = unsafe { slice(ciphertext, len) }?;
        let Kind::Kem(set) = key.kind else {
            return Err(CKR_KEY_TYPE_INCONSISTENT);
        };
        if ct.len() != set.ct_len() {
            return Err(CKR_ENCRYPTED_DATA_LEN_RANGE);
        }
        if secret.is_null() {
            return Err(CKR_ARGUMENTS_BAD);
        }
        if !m.slots[slot].logged_in {
            return Err(CKR_USER_NOT_LOGGED_IN);
        }
        s.value = m.device(slot, |s| {
            let d = s.device()?;
            tell_to_press();
            d.run(|c| {
                // Never answer with a key that took this one's place.
                match c.public_key(key.number)? {
                    Some((_, p)) if p == key.public => c.decapsulate(key.number, set, ct),
                    _ => Err(CKR_KEY_HANDLE_INVALID),
                }
            })
        })?;
        keep(m, h, slot, s, secret)
    })
}

pub unsafe extern "C" fn C_GenerateRandom(
    h: CK_SESSION_HANDLE,
    out: *mut CK_BYTE,
    n: CK_ULONG,
) -> CK_RV {
    call(|m| {
        let slot = m.session(h)?.slot;
        if out.is_null() {
            return Err(CKR_ARGUMENTS_BAD);
        }
        let mut buf = vec![0u8; usize::try_from(n).map_err(|_| CKR_ARGUMENTS_BAD)?];
        m.device(slot, |s| s.device()?.run(|c| c.random(&mut buf)))?;
        // SAFETY: the caller's buffer has n bytes.
        unsafe { std::ptr::copy_nonoverlapping(buf.as_ptr(), out, buf.len()) };
        Ok(())
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn key(kind: Kind) -> Key {
        Key {
            number: 3,
            handle: 2,
            kind,
            public: vec![7; kind.public_key_len()],
            id: vec![3],
            label: "ca".into(),
        }
    }

    #[test]
    fn a_name_counts_only_for_its_own_key() {
        let file = name_file(&[7; 1952], &[1, 2], "Lab Issuing CA é").unwrap();
        let (id, label) = parse_name(&file, &[7; 1952]).unwrap();
        assert_eq!((&id[..], &label[..]), (&[1, 2][..], "Lab Issuing CA é"));
        assert!(parse_name(&file, &[8; 1952]).is_none());
        for n in 0..file.len() - "Lab Issuing CA é".len() {
            assert!(parse_name(&file[..n], &[7; 1952]).is_none());
        }
        assert!(name_file(&[7; 1952], &[], "x").is_err());
        assert!(name_file(&[7; 1952], &[0; 65], "x").is_err());
    }

    #[test]
    fn private_values_are_never_given() {
        for k in KINDS.map(key) {
            for t in [CKA_VALUE, CKA_SEED] {
                assert_eq!(attribute(&k, true, t), Err(CKR_ATTRIBUTE_SENSITIVE));
            }
            assert_eq!(attribute(&k, false, CKA_VALUE).unwrap(), k.public);
        }
    }

    #[test]
    fn a_key_does_only_what_its_kind_can() {
        for k in KINDS.map(key) {
            let signs = matches!(k.kind, Kind::Sign(_));
            assert_eq!(attribute(&k, true, CKA_SIGN).unwrap(), flag(signs));
            assert_eq!(attribute(&k, false, CKA_VERIFY).unwrap(), flag(signs));
            assert_eq!(attribute(&k, true, CKA_DECAPSULATE).unwrap(), flag(!signs));
            assert_eq!(attribute(&k, false, CKA_ENCAPSULATE).unwrap(), flag(!signs));
            assert_eq!(Kind::of_public_key(k.public.len()), Some(k.kind));
        }
    }

    #[test]
    fn a_public_key_info_has_right_lengths() {
        for k in KINDS.map(key) {
            let d = public_key_info(k.kind, &k.public);
            let (0x30, body, []) = crate::card::tlv(&d).unwrap() else {
                panic!()
            };
            let (0x30, _, rest) = crate::card::tlv(body).unwrap() else {
                panic!()
            };
            let (0x03, bits, []) = crate::card::tlv(rest).unwrap() else {
                panic!()
            };
            assert_eq!(bits.len(), 1 + k.public.len());
        }
    }

    #[test]
    fn a_reader_name_holds_the_serial() {
        assert_eq!(
            serial("pico2hsm HSM (E6614C775B5E3C2B) 00 00"),
            "E6614C775B5E3C2B"
        );
        assert_eq!(serial("Virtual PCD 00 00"), "0");
    }

    #[test]
    fn only_token_keys_of_a_known_set_can_be_made() {
        let try_it = |key_type, list: &[(CK_ATTRIBUTE_TYPE, &[u8])]| {
            let mut names = Names::default();
            new_key_template(key_type, list, &mut names).map(|()| names.kind)
        };
        for k in KINDS {
            let (key_type, _, set) = numbers(k);
            let set = number(set);
            let list: [(_, &[u8]); 2] = [(CKA_PARAMETER_SET, &set), (CKA_TOKEN, &[1])];
            assert_eq!(try_it(key_type, &list), Ok(Some(k)));
        }
        let (dsa, set_44) = (CKK_ML_DSA, number(CKP_ML_DSA_44 as CK_ULONG));
        assert!(try_it(dsa, &[(CKA_PARAMETER_SET, &set_44)]).is_err());
        assert!(try_it(dsa, &[(CKA_EXTRACTABLE, &[1])]).is_err());
        assert!(try_it(dsa, &[(CKA_SENSITIVE, &[0])]).is_err());
        assert!(try_it(dsa, &[(CKA_TOKEN, &[0])]).is_err());
        assert!(try_it(dsa, &[(CKA_DECAPSULATE, &[1])]).is_err());
        assert!(try_it(CKK_ML_KEM, &[(CKA_SIGN, &[1])]).is_err());
        let two: [&[u8]; 2] = [&number(2), &number(3)];
        let list = two.map(|v| (CKA_PARAMETER_SET, v));
        assert!(try_it(dsa, &list).is_err(), "public and private differ");
    }

    #[test]
    fn a_secret_is_a_readable_session_object() {
        let (class, kind, len) = (
            number(CKO_SECRET_KEY),
            number(CKK_GENERIC_SECRET),
            number(32),
        );
        let mut s = secret_template(&[
            (CKA_CLASS, &class),
            (CKA_KEY_TYPE, &kind),
            (CKA_TOKEN, &[0]),
            (CKA_SENSITIVE, &[0]),
            (CKA_EXTRACTABLE, &[1]),
            (CKA_VALUE_LEN, &len),
        ])
        .unwrap();
        s.value.extend([9; 32]);
        assert_eq!(**secret_attribute(&s, CKA_VALUE).unwrap(), [9; 32]);
        assert_eq!(**secret_attribute(&s, CKA_VALUE_LEN).unwrap(), len);
        for bad in [
            (CKA_TOKEN, &[1][..]),
            (CKA_SENSITIVE, &[1]),
            (CKA_EXTRACTABLE, &[0]),
        ] {
            assert!(secret_template(&[bad]).is_err());
        }
        assert!(secret_template(&[(CKA_VALUE_LEN, &number(16))]).is_err());
    }
}
