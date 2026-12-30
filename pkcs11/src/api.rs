//! The PKCS#11 functions: slots, sessions, objects, signing.

#![allow(non_snake_case)]

use crate::card::{Device, MAX_MESSAGE};
use crate::{table, Rv};
use cryptoki_sys::*;
use pico2hsm_pqc::mldsa::{self, PK_LEN, SIG_LEN};
use sha2::{Digest, Sha256};
use std::collections::BTreeMap;
use std::ffi::{c_void, CString};
use std::io::IsTerminal;
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::sync::{Mutex, MutexGuard};

const PK_SIZE: CK_ULONG = PK_LEN as CK_ULONG;
/// AlgorithmIdentifier of ML-DSA-65 (RFC 9881: no parameters), as DER.
const ALGORITHM: [u8; 13] = [
    0x30, 0x0B, 0x06, 0x09, 0x60, 0x86, 0x48, 0x01, 0x65, 0x03, 0x04, 0x03, 0x12,
];

// --- State -----------------------------------------------------------------

struct Module {
    /// A child of fork() must not go on with its parent's connection.
    pid: u32,
    pcsc: pcsc::Context,
    slots: Vec<Slot>,
    sessions: BTreeMap<CK_SESSION_HANDLE, Session>,
    last_session: CK_SESSION_HANDLE,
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
    public: Box<[u8; PK_LEN]>,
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

/// `PICO2HSM_PROMPT`: 1 or 0; without it, only for somebody at a terminal.
fn tell_to_press() {
    let show = match option("PICO2HSM_PROMPT").as_deref() {
        Some("0") => false,
        Some(_) => true,
        None => std::io::stderr().is_terminal(),
    };
    if show {
        eprintln!("press APPROVE on the device");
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
                self.sessions.retain(|_, x| x.slot != slot);
            }
            Err(CKR_USER_NOT_LOGGED_IN) if s.logged_in => {
                s.forget();
                s.device = None; // connect and select again next time
            }
            _ => {}
        }
        r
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
            for number in c.keys()? {
                if let Some(k) = known.iter().find(|k| k.number == number) {
                    keys.push(k.clone());
                } else if let Some(public) = c.public_key(number)? {
                    seen += 2;
                    let (id, label) = c
                        .read_name(number)
                        .and_then(|f| parse_name(&f, &public))
                        .unwrap_or_else(|| (vec![number], format!("ML-DSA key {number}")));
                    keys.push(Key {
                        number,
                        handle: seen,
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

// --- The name file: "P2N1" | SHA-256 of the public key, 16 bytes | ID length
// | ID | label.  The hash ties it to the key: after `mldsa-ca.py keygen` in
// the same place, the old name no longer counts.

const NAME_MAGIC: &[u8; 4] = b"P2N1";

fn name_file(public: &[u8; PK_LEN], id: &[u8], label: &str) -> Rv<Vec<u8>> {
    if id.is_empty() || id.len() > 64 || label.len() > 128 {
        return Err(CKR_ATTRIBUTE_VALUE_INVALID);
    }
    let hash = Sha256::digest(public);
    Ok([NAME_MAGIC, &hash[..16], &[id.len() as u8], id, label.as_bytes()].concat())
}

fn parse_name(file: &[u8], public: &[u8; PK_LEN]) -> Option<(Vec<u8>, String)> {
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

fn public_key_info(public: &[u8; PK_LEN]) -> Vec<u8> {
    let bits = (PK_LEN + 1) as u16;
    let all = ALGORITHM.len() as u16 + 4 + bits;
    let mut d = vec![0x30, 0x82];
    d.extend(all.to_be_bytes());
    d.extend(ALGORITHM);
    d.extend([0x03, 0x82]);
    d.extend(bits.to_be_bytes());
    d.push(0);
    d.extend(public.iter());
    d
}

/// The value of an attribute of one of a key's two objects.
fn attribute(k: &Key, private: bool, t: CK_ATTRIBUTE_TYPE) -> Rv<Vec<u8>> {
    let class = if private { CKO_PRIVATE_KEY } else { CKO_PUBLIC_KEY };
    Ok(match t {
        CKA_CLASS => number(class),
        CKA_KEY_TYPE => number(CKK_ML_DSA),
        CKA_PARAMETER_SET => number(CKP_ML_DSA_65 as CK_ULONG),
        CKA_ID => k.id.clone(),
        CKA_LABEL => k.label.clone().into_bytes(),
        // Both objects need a login (see `Slot::look`).
        CKA_TOKEN | CKA_PRIVATE | CKA_MODIFIABLE | CKA_DESTROYABLE => flag(true),
        CKA_COPYABLE | CKA_DERIVE => flag(false),
        // The device doesn't say where a key was made: it can come from a backup.
        CKA_LOCAL => flag(false),
        CKA_KEY_GEN_MECHANISM => number(CK_UNAVAILABLE_INFORMATION),
        CKA_ALLOWED_MECHANISMS => number(CKM_ML_DSA),
        CKA_PUBLIC_KEY_INFO => public_key_info(&k.public),
        CKA_START_DATE | CKA_END_DATE | CKA_SUBJECT => Vec::new(),
        CKA_VALUE | CKA_SEED if private => return Err(CKR_ATTRIBUTE_SENSITIVE),
        CKA_VALUE => k.public.to_vec(),
        CKA_SIGN | CKA_SENSITIVE | CKA_ALWAYS_SENSITIVE if private => flag(true),
        CKA_SIGN_RECOVER | CKA_DECRYPT | CKA_UNWRAP | CKA_DECAPSULATE | CKA_EXTRACTABLE
        | CKA_WRAP_WITH_TRUSTED | CKA_ALWAYS_AUTHENTICATE
            if private =>
        {
            flag(false)
        }
        // A key of the main chip leaves it in an encrypted backup.
        CKA_NEVER_EXTRACTABLE if private => flag(false),
        CKA_VERIFY if !private => flag(true),
        CKA_VERIFY_RECOVER | CKA_ENCRYPT | CKA_WRAP | CKA_ENCAPSULATE | CKA_TRUSTED
            if !private =>
        {
            flag(false)
        }
        _ => return Err(CKR_ATTRIBUTE_TYPE_INVALID),
    })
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
        .map(|a| Ok((a.type_, unsafe { slice(a.pValue.cast::<u8>(), a.ulValueLen) }?)))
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
                libraryDescription: text("ML-DSA keys of a pico2hsm"),
                libraryVersion: version(0, 1),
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
            s.device()?.run(|c| Ok((c.label(), c.attempts()?)))
        });
        m.release(i);
        let (label, attempts) = r?;
        let mut flags = CKF_RNG | CKF_LOGIN_REQUIRED | CKF_TOKEN_INITIALIZED;
        flags |= match attempts {
            None => 0,
            Some(0) => CKF_USER_PIN_INITIALIZED | CKF_USER_PIN_LOCKED,
            Some(1) => CKF_USER_PIN_INITIALIZED | CKF_USER_PIN_FINAL_TRY,
            Some(2) => CKF_USER_PIN_INITIALIZED | CKF_USER_PIN_COUNT_LOW,
            Some(_) => CKF_USER_PIN_INITIALIZED,
        };
        let mut token: CK_TOKEN_INFO = CK_TOKEN_INFO {
            label: text(label.as_deref().unwrap_or("pico2hsm")),
            manufacturerID: text("pico2hsm"),
            model: text("ML-DSA-65"),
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
        give(&[CKM_ML_DSA_KEY_PAIR_GEN, CKM_ML_DSA], list, count)
    })
}

pub unsafe extern "C" fn C_GetMechanismInfo(
    id: CK_SLOT_ID,
    mechanism: CK_MECHANISM_TYPE,
    info: *mut CK_MECHANISM_INFO,
) -> CK_RV {
    call(|m| {
        m.slot(id)?;
        let flags = match mechanism {
            CKM_ML_DSA_KEY_PAIR_GEN => CKF_HW | CKF_GENERATE_KEY_PAIR,
            CKM_ML_DSA => CKF_HW | CKF_SIGN | CKF_VERIFY,
            _ => return Err(CKR_MECHANISM_INVALID),
        };
        write(
            info,
            CK_MECHANISM_INFO {
                ulMinKeySize: PK_SIZE,
                ulMaxKeySize: PK_SIZE,
                flags,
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
        m.release(s.slot);
        Ok(())
    })
}

pub unsafe extern "C" fn C_CloseAllSessions(id: CK_SLOT_ID) -> CK_RV {
    call(|m| {
        m.slot(id)?;
        m.sessions.retain(|_, s| s.slot != id as usize);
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
        let pin = unsafe { slice(pin, len) }?;
        // The device would count a wrong length only as an error, but an
        // empty PIN asks for the attempts left.
        if !(6..=16).contains(&pin.len()) {
            return Err(CKR_PIN_LEN_RANGE);
        }
        m.device(slot, |s| {
            let d = s.device()?;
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
        let (_, key) = m.object(h, object)?;
        if attributes.is_null() {
            return Err(CKR_ARGUMENTS_BAD);
        }
        // All that can be answered is, and the last trouble is reported.
        let mut result = Ok(());
        for i in 0..usize::try_from(n).map_err(|_| CKR_ARGUMENTS_BAD)? {
            // SAFETY: the caller's template has n entries.
            let a = unsafe { &mut *attributes.add(i) };
            let r = attribute(&key, object & 1 == 0, a.type_)
                .and_then(|v| give(&v, a.pValue.cast::<u8>(), &mut a.ulValueLen));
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
                    Some(p) if p == key.public => c.delete(key.number),
                    _ => Err(CKR_OBJECT_HANDLE_INVALID),
                }
            })?;
            s.keys.retain(|k| k.handle != key.handle);
            Ok(())
        })
    })
}

/// What a new key's template may say, and the ID and label in it.
fn new_key_template(list: &[(CK_ATTRIBUTE_TYPE, &[u8])], names: &mut Names) -> Rv<()> {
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
                names.set = true;
                v == number(CKP_ML_DSA_65 as CK_ULONG)
            }
            CKA_KEY_TYPE => v == number(CKK_ML_DSA),
            CKA_TOKEN => {
                names.token |= yes(v)?;
                yes(v)?
            }
            CKA_SENSITIVE => yes(v)?,
            CKA_EXTRACTABLE | CKA_DECRYPT | CKA_ENCRYPT | CKA_UNWRAP | CKA_WRAP | CKA_DERIVE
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
    set: bool,
}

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
        if unsafe { (*mechanism).mechanism } != CKM_ML_DSA_KEY_PAIR_GEN {
            return Err(CKR_MECHANISM_INVALID);
        }
        let mut names = Names::default();
        new_key_template(&unsafe { template(public, n_public) }?, &mut names)?;
        new_key_template(&unsafe { template(private, n_private) }?, &mut names)?;
        if !names.set {
            return Err(CKR_TEMPLATE_INCOMPLETE);
        }
        if !names.token {
            return Err(CKR_TEMPLATE_INCONSISTENT); // the device has no temporary keys
        }
        // PKCS#11 has no attribute for these two.
        let algorithm = match option("PICO2HSM_NEW_KEYS").as_deref() {
            None | Some("main") => 0xD5,
            Some("w72") => 0xD7,
            Some(_) => return Err(CKR_ARGUMENTS_BAD),
        };
        let allow_hash = option("PICO2HSM_ALLOW_HASH").is_some_and(|v| v != "0");
        if allow_hash && algorithm == 0xD7 {
            return Err(CKR_TEMPLATE_INCONSISTENT); // the W72 signs no hash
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
                let label = names
                    .label
                    .unwrap_or_else(|| format!("ML-DSA key {number}"));
                name_file(&[0; PK_LEN], &id, &label)?; // refuse before making the key
                let public = c.generate(number, algorithm, allow_hash)?;
                let key = Key {
                    number,
                    handle,
                    id,
                    label,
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

fn begin(m: &mut Module, h: CK_SESSION_HANDLE, object: CK_OBJECT_HANDLE) -> Rv<Operation> {
    let (_, key) = m.object(h, object).map_err(|e| match e {
        CKR_OBJECT_HANDLE_INVALID => CKR_KEY_HANDLE_INVALID,
        e => e,
    })?;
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
fn representative(public: &[u8; PK_LEN], message: &[u8]) -> [u8; 64] {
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
    // Asking for the size, or too little room, leaves the operation as it was.
    // SAFETY: not null.
    let room = unsafe { len.read() };
    if out.is_null() || room < SIG_LEN as CK_ULONG {
        write(len, SIG_LEN as CK_ULONG)?;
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
            d.run(|c| c.sign(key.number, &data, false))
        } else {
            let mu = representative(&key.public, &data);
            d.run(|c| c.sign(key.number, &mu, true))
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
    let message = mldsa::Message::Pure { msg: data, ctx: &[] };
    sig.try_into()
        .is_ok_and(|sig| mldsa::verify(&key.public, message, sig))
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
    if sig.len() != SIG_LEN {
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
    call(|m| finish_verify(m, h, unsafe { slice(data, n) }?, unsafe { slice(sig, sig_len) }?))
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

    fn key() -> Key {
        Key {
            number: 3,
            handle: 2,
            public: Box::new([7; PK_LEN]),
            id: vec![3],
            label: "ca".into(),
        }
    }

    #[test]
    fn a_name_counts_only_for_its_own_key() {
        let file = name_file(&[7; PK_LEN], &[1, 2], "Lab Issuing CA é").unwrap();
        let (id, label) = parse_name(&file, &[7; PK_LEN]).unwrap();
        assert_eq!((&id[..], &label[..]), (&[1, 2][..], "Lab Issuing CA é"));
        assert!(parse_name(&file, &[8; PK_LEN]).is_none());
        for n in 0..file.len() - "Lab Issuing CA é".len() {
            assert!(parse_name(&file[..n], &[7; PK_LEN]).is_none());
        }
        assert!(name_file(&[7; PK_LEN], &[], "x").is_err());
        assert!(name_file(&[7; PK_LEN], &[0; 65], "x").is_err());
    }

    #[test]
    fn private_values_are_never_given() {
        for t in [CKA_VALUE, CKA_SEED] {
            assert_eq!(attribute(&key(), true, t), Err(CKR_ATTRIBUTE_SENSITIVE));
        }
        assert_eq!(attribute(&key(), false, CKA_VALUE).unwrap(), [7; PK_LEN]);
    }

    #[test]
    fn a_public_key_info_has_right_lengths() {
        let d = public_key_info(&[7; PK_LEN]);
        let (0x30, body, []) = crate::card::tlv(&d).unwrap() else {
            panic!()
        };
        let (0x30, _, rest) = crate::card::tlv(body).unwrap() else {
            panic!()
        };
        let (0x03, bits, []) = crate::card::tlv(rest).unwrap() else {
            panic!()
        };
        assert_eq!(bits.len(), 1 + PK_LEN);
    }

    #[test]
    fn a_reader_name_holds_the_serial() {
        assert_eq!(serial("pico2hsm HSM (E6614C775B5E3C2B) 00 00"), "E6614C775B5E3C2B");
        assert_eq!(serial("Virtual PCD 00 00"), "0");
    }

    #[test]
    fn only_a_65_token_key_can_be_made() {
        let set = number(CKP_ML_DSA_65 as CK_ULONG);
        let wrong = number(CKP_ML_DSA_87 as CK_ULONG);
        let t = |list: &[(CK_ATTRIBUTE_TYPE, &[u8])]| new_key_template(list, &mut Names::default());
        assert!(t(&[(CKA_PARAMETER_SET, &set), (CKA_TOKEN, &[1])]).is_ok());
        assert!(t(&[(CKA_PARAMETER_SET, &wrong)]).is_err());
        assert!(t(&[(CKA_EXTRACTABLE, &[1])]).is_err());
        assert!(t(&[(CKA_SENSITIVE, &[0])]).is_err());
        assert!(t(&[(CKA_TOKEN, &[0])]).is_err());
    }
}
