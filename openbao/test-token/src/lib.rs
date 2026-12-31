//! A PKCS#11 3.2 token in software with ML-DSA and ML-KEM keys, to test
//! OpenBao without the HSM. NOT an HSM: private keys are in a plain file,
//! `TEST_TOKEN_FILE`, and the PIN is always 123456.
//!
//! It behaves like the project's driver where that matters to OpenBao: keys
//! show only after login, only one process can be logged in at a time, and
//! C_DecapsulateKey is reached through C_GetInterface alone.
#![allow(non_snake_case, clippy::missing_safety_doc)]

use cryptoki_sys::*;
use ml_dsa::{Keypair, MlDsa44, MlDsa65, MlDsa87, SigningKey};
use ml_kem::{kem::Decapsulate, KeyExport, MlKem1024, MlKem768};
use std::fs::{File, OpenOptions, TryLockError};
use std::sync::Mutex;

type Rv<T> = Result<T, CK_RV>;
const PIN: &[u8] = b"123456";

#[derive(Clone)]
struct Key {
    kem: bool,
    set: CK_ULONG,
    id: Vec<u8>,
    label: Vec<u8>,
    seed: Vec<u8>,
    public: Vec<u8>,
}

#[derive(Default)]
struct State {
    up: bool,
    /// Holding the lock on this file is being logged in.
    login: Option<File>,
    sessions: Vec<CK_SESSION_HANDLE>,
    last: CK_ULONG,
    keys: Vec<Key>,
    found: Option<Vec<CK_OBJECT_HANDLE>>,
    sign: Vec<(CK_SESSION_HANDLE, usize)>,
    secrets: Vec<(CK_OBJECT_HANDLE, Vec<u8>)>,
}

static STATE: Mutex<Option<State>> = Mutex::new(None);
/// Handles of decapsulated secrets start here; below it, key number * 2 + 2
/// is a private key and the next number its public key.
const SECRETS: CK_ULONG = 1 << 20;

fn call(f: impl FnOnce(&mut State) -> Rv<()>) -> CK_RV {
    let mut guard = STATE.lock().unwrap_or_else(|e| e.into_inner());
    let s = guard.get_or_insert_with(State::default);
    if !s.up {
        return CKR_CRYPTOKI_NOT_INITIALIZED;
    }
    f(s).err().unwrap_or(CKR_OK)
}

/// As `call`, for a function that takes a session.
fn with(h: CK_SESSION_HANDLE, f: impl FnOnce(&mut State) -> Rv<()>) -> CK_RV {
    call(|s| if s.sessions.contains(&h) { f(s) } else { Err(CKR_SESSION_HANDLE_INVALID) })
}

macro_rules! dsa { ($p:ty, $s:expr, |$k:ident| $e:expr) => {{
    let $k = SigningKey::<$p>::from_seed(&$s.try_into().map_err(|_| CKR_GENERAL_ERROR)?); $e
}}; }
macro_rules! kem { ($p:ty, $s:expr, |$k:ident| $e:expr) => {{
    let $k = ml_kem::DecapsulationKey::<$p>::from_seed($s.try_into().map_err(|_| CKR_GENERAL_ERROR)?); $e
}}; }

fn public(kem: bool, set: CK_ULONG, seed: &[u8]) -> Rv<Vec<u8>> {
    Ok(match (kem, set) {
        (false, 1) => dsa!(MlDsa44, seed, |k| k.verifying_key().encode().to_vec()),
        (false, 2) => dsa!(MlDsa65, seed, |k| k.verifying_key().encode().to_vec()),
        (false, 3) => dsa!(MlDsa87, seed, |k| k.verifying_key().encode().to_vec()),
        (true, 2) => kem!(MlKem768, seed, |k| k.encapsulation_key().to_bytes().to_vec()),
        (true, 3) => kem!(MlKem1024, seed, |k| k.encapsulation_key().to_bytes().to_vec()),
        _ => return Err(CKR_ATTRIBUTE_VALUE_INVALID),
    })
}

fn sign(k: &Key, m: &[u8]) -> Rv<Vec<u8>> {
    let s = k.seed.as_slice();
    macro_rules! go { ($p:ty) => {
        dsa!($p, s, |k| k.expanded_key().sign_deterministic(m, b"").map_err(|_| CKR_GENERAL_ERROR)?.encode().to_vec())
    }; }
    Ok(match k.set { 1 => go!(MlDsa44), 2 => go!(MlDsa65), _ => go!(MlDsa87) })
}

fn decapsulate(k: &Key, ct: &[u8]) -> Rv<Vec<u8>> {
    let s = k.seed.as_slice();
    let bad = |_| CKR_WRAPPED_KEY_LEN_RANGE;
    Ok(match k.set {
        2 => kem!(MlKem768, s, |k| k.decapsulate(&ct.try_into().map_err(bad)?).to_vec()),
        _ => kem!(MlKem1024, s, |k| k.decapsulate(&ct.try_into().map_err(bad)?).to_vec()),
    })
}

// --- The file: one key a line, "dsa|kem set id label seed", all in hex ------

fn path() -> Rv<String> {
    std::env::var("TEST_TOKEN_FILE").map_err(|_| CKR_DEVICE_ERROR)
}

fn hex(b: &[u8]) -> String {
    b.iter().map(|b| format!("{b:02x}")).collect()
}

fn unhex(s: &str) -> Vec<u8> {
    (1..s.len()).step_by(2).filter_map(|i| u8::from_str_radix(&s[i - 1..=i], 16).ok()).collect()
}

fn load() -> Rv<Vec<Key>> {
    let text = std::fs::read_to_string(path()?).map_err(|_| CKR_DEVICE_ERROR)?;
    text.lines()
        .map(|l| {
            let p: Vec<&str> = l.split(' ').collect();
            let [kind, set, id, label, seed] = p[..] else { return Err(CKR_DEVICE_ERROR) };
            let (kem, set, seed) = (kind == "kem", unhex(set)[0].into(), unhex(seed));
            let public = public(kem, set, &seed)?;
            Ok(Key { kem, set, id: unhex(id), label: unhex(label), seed, public })
        })
        .collect()
}

fn save(keys: &[Key]) -> Rv<()> {
    let line = |k: &Key| {
        let kind = if k.kem { "kem" } else { "dsa" };
        format!("{kind} {:02x} {} {} {}\n", k.set, hex(&k.id), hex(&k.label), hex(&k.seed))
    };
    std::fs::write(path()?, keys.iter().map(line).collect::<String>()).map_err(|_| CKR_DEVICE_ERROR)
}

// --- PKCS#11 ----------------------------------------------------------------

unsafe fn bytes<'a>(p: *const CK_BYTE, n: CK_ULONG) -> &'a [u8] {
    if p.is_null() { &[] } else { unsafe { std::slice::from_raw_parts(p, n as usize) } }
}

unsafe fn template<'a>(p: *const CK_ATTRIBUTE, n: CK_ULONG) -> Vec<(CK_ATTRIBUTE_TYPE, &'a [u8])> {
    let list = if n == 0 { &[] } else { unsafe { std::slice::from_raw_parts(p, n as usize) } };
    list.iter().map(|a| (a.type_, unsafe { bytes(a.pValue.cast(), a.ulValueLen) })).collect()
}

fn text<const N: usize>(s: &str) -> [u8; N] {
    std::array::from_fn(|i| *s.as_bytes().get(i).unwrap_or(&b' '))
}

/// PKCS#11's way to return bytes: only the length when `out` is null.
unsafe fn give(from: &[u8], out: *mut CK_BYTE, len: *mut CK_ULONG) -> Rv<bool> {
    let room = unsafe { len.replace(from.len() as CK_ULONG) };
    if out.is_null() {
        return Ok(false);
    }
    if room < from.len() as CK_ULONG {
        return Err(CKR_BUFFER_TOO_SMALL);
    }
    unsafe { out.copy_from(from.as_ptr(), from.len()) };
    Ok(true)
}

fn attribute(s: &State, h: CK_OBJECT_HANDLE, t: CK_ATTRIBUTE_TYPE) -> Rv<Vec<u8>> {
    let num = |v: CK_ULONG| v.to_ne_bytes().to_vec();
    if let Some((_, v)) = s.secrets.iter().find(|x| x.0 == h) {
        return Ok(match t {
            CKA_CLASS => num(CKO_SECRET_KEY),
            CKA_KEY_TYPE => num(CKK_GENERIC_SECRET),
            CKA_VALUE => v.clone(),
            CKA_VALUE_LEN => num(32),
            _ => return Err(CKR_ATTRIBUTE_TYPE_INVALID),
        });
    }
    let k = s.keys.get((h / 2).wrapping_sub(1) as usize).ok_or(CKR_OBJECT_HANDLE_INVALID)?;
    let private = h % 2 == 0;
    Ok(match t {
        CKA_CLASS => num(if private { CKO_PRIVATE_KEY } else { CKO_PUBLIC_KEY }),
        CKA_KEY_TYPE => num(if k.kem { CKK_ML_KEM } else { CKK_ML_DSA }),
        CKA_PARAMETER_SET => num(k.set),
        CKA_ID => k.id.clone(),
        CKA_LABEL => k.label.clone(),
        CKA_VALUE if private => return Err(CKR_ATTRIBUTE_SENSITIVE),
        CKA_VALUE => k.public.clone(),
        CKA_SIGN => vec![(private && !k.kem).into()],
        CKA_DECAPSULATE => vec![(private && k.kem).into()],
        _ => return Err(CKR_ATTRIBUTE_TYPE_INVALID),
    })
}

unsafe extern "C" fn initialize(_: *mut std::ffi::c_void) -> CK_RV {
    let mut s = STATE.lock().unwrap_or_else(|e| e.into_inner());
    if s.as_ref().is_some_and(|s| s.up) {
        return CKR_CRYPTOKI_ALREADY_INITIALIZED;
    }
    *s = Some(State { up: true, last: SECRETS, ..Default::default() });
    CKR_OK
}

unsafe extern "C" fn finalize(_: *mut std::ffi::c_void) -> CK_RV {
    call(|s| {
        *s = State::default();
        Ok(())
    })
}

unsafe extern "C" fn get_slot_list(_: CK_BBOOL, list: *mut CK_SLOT_ID, n: *mut CK_ULONG) -> CK_RV {
    call(|_| unsafe {
        let room = n.replace(1);
        if !list.is_null() {
            if room < 1 {
                return Err(CKR_BUFFER_TOO_SMALL);
            }
            *list = 0;
        }
        Ok(())
    })
}

unsafe extern "C" fn get_token_info(_: CK_SLOT_ID, info: *mut CK_TOKEN_INFO) -> CK_RV {
    call(|_| unsafe {
        *info = CK_TOKEN_INFO {
            label: text("test"),
            manufacturerID: text("software, for testing"),
            model: text("test-token"),
            serialNumber: text::<16>("1").map(|b| b as _),
            flags: CKF_LOGIN_REQUIRED | CKF_USER_PIN_INITIALIZED | CKF_TOKEN_INITIALIZED,
            ulMaxPinLen: 6,
            ulMinPinLen: 6,
            ..Default::default()
        };
        Ok(())
    })
}

unsafe extern "C" fn open_session(_: CK_SLOT_ID, _: CK_FLAGS, _: *mut std::ffi::c_void, _: CK_NOTIFY, out: *mut CK_SESSION_HANDLE) -> CK_RV {
    call(|s| {
        s.last += 1;
        s.sessions.push(s.last);
        unsafe { *out = s.last };
        Ok(())
    })
}

unsafe extern "C" fn close_session(h: CK_SESSION_HANDLE) -> CK_RV {
    call(|s| {
        let i = s.sessions.iter().position(|x| *x == h).ok_or(CKR_SESSION_HANDLE_INVALID)?;
        s.sessions.remove(i);
        if s.sessions.is_empty() {
            (s.login, s.keys) = (None, Vec::new());
        }
        Ok(())
    })
}

unsafe extern "C" fn close_all_sessions(_: CK_SLOT_ID) -> CK_RV {
    call(|s| {
        s.sessions.clear();
        (s.login, s.keys) = (None, Vec::new());
        Ok(())
    })
}

unsafe extern "C" fn login(session: CK_SESSION_HANDLE, _: CK_USER_TYPE, pin: *mut CK_UTF8CHAR, n: CK_ULONG) -> CK_RV {
    with(session, |s| {
        if s.login.is_some() {
            return Err(CKR_USER_ALREADY_LOGGED_IN);
        }
        if unsafe { bytes(pin, n) } != PIN {
            return Err(CKR_PIN_INCORRECT);
        }
        let f = OpenOptions::new().append(true).create(true).open(path()?).map_err(|_| CKR_DEVICE_ERROR)?;
        match f.try_lock() {
            Ok(()) => {}
            Err(TryLockError::WouldBlock) => return Err(CKR_DEVICE_ERROR), // another process
            Err(_) => return Err(CKR_GENERAL_ERROR),
        }
        s.keys = load()?;
        s.login = Some(f);
        Ok(())
    })
}

unsafe extern "C" fn logout(session: CK_SESSION_HANDLE) -> CK_RV {
    with(session, |s| {
        (s.login, s.keys) = (None, Vec::new());
        Ok(())
    })
}

unsafe extern "C" fn find_init(session: CK_SESSION_HANDLE, t: *mut CK_ATTRIBUTE, n: CK_ULONG) -> CK_RV {
    with(session, |s| {
        if s.found.is_some() {
            return Err(CKR_OPERATION_ACTIVE);
        }
        let want = unsafe { template(t, n) };
        let all = 2..(s.keys.len() as CK_ULONG + 1) * 2;
        let fits = |h: &CK_ULONG| want.iter().all(|(t, v)| attribute(s, *h, *t).is_ok_and(|a| a == *v));
        s.found = Some(all.filter(fits).collect());
        Ok(())
    })
}

unsafe extern "C" fn find(session: CK_SESSION_HANDLE, out: *mut CK_OBJECT_HANDLE, max: CK_ULONG, n: *mut CK_ULONG) -> CK_RV {
    with(session, |s| {
        let f = s.found.as_mut().ok_or(CKR_OPERATION_NOT_INITIALIZED)?;
        let take = f.len().min(max as usize);
        for (i, h) in f.drain(..take).enumerate() {
            unsafe { *out.add(i) = h };
        }
        unsafe { *n = take as CK_ULONG };
        Ok(())
    })
}

unsafe extern "C" fn find_final(session: CK_SESSION_HANDLE) -> CK_RV {
    with(session, |s| s.found.take().map(drop).ok_or(CKR_OPERATION_NOT_INITIALIZED))
}

unsafe extern "C" fn get_attributes(session: CK_SESSION_HANDLE, h: CK_OBJECT_HANDLE, t: *mut CK_ATTRIBUTE, n: CK_ULONG) -> CK_RV {
    with(session, |s| {
        let mut result = Ok(());
        for i in 0..n as usize {
            let a = unsafe { &mut *t.add(i) };
            let r = attribute(s, h, a.type_)
                .and_then(|v| unsafe { give(&v, a.pValue.cast(), &mut a.ulValueLen) });
            if let Err(e) = r {
                a.ulValueLen = CK_UNAVAILABLE_INFORMATION;
                result = Err(e);
            }
        }
        result
    })
}

unsafe extern "C" fn generate(session: CK_SESSION_HANDLE, m: *mut CK_MECHANISM, pt: *mut CK_ATTRIBUTE, pn: CK_ULONG, st: *mut CK_ATTRIBUTE, sn: CK_ULONG, ph: *mut CK_OBJECT_HANDLE, sh: *mut CK_OBJECT_HANDLE) -> CK_RV {
    with(session, |s| {
        if s.login.is_none() {
            return Err(CKR_USER_NOT_LOGGED_IN);
        }
        let kem = match unsafe { (*m).mechanism } {
            CKM_ML_KEM_KEY_PAIR_GEN => true,
            CKM_ML_DSA_KEY_PAIR_GEN => false,
            _ => return Err(CKR_MECHANISM_INVALID),
        };
        let mut all = unsafe { template(pt, pn) };
        all.extend(unsafe { template(st, sn) });
        let get = |t| all.iter().find(|a| a.0 == t).map(|a| a.1.to_vec());
        let set = get(CKA_PARAMETER_SET).ok_or(CKR_TEMPLATE_INCOMPLETE)?;
        let set = CK_ULONG::from_ne_bytes(set.try_into().map_err(|_| CKR_ATTRIBUTE_VALUE_INVALID)?);
        let mut seed = vec![0; if kem { 64 } else { 32 }];
        getrandom::fill(&mut seed).map_err(|_| CKR_GENERAL_ERROR)?;
        let n = s.keys.len() as CK_ULONG + 1;
        s.keys.push(Key {
            kem, set,
            id: get(CKA_ID).unwrap_or(vec![n as u8]),
            label: get(CKA_LABEL).unwrap_or_default(),
            public: public(kem, set, &seed)?,
            seed,
        });
        save(&s.keys)?;
        unsafe { (*sh, *ph) = (n * 2, n * 2 + 1) };
        Ok(())
    })
}

fn private(s: &State, h: CK_OBJECT_HANDLE, kem: bool) -> Rv<usize> {
    let i = (h / 2).wrapping_sub(1) as usize;
    match s.keys.get(i) {
        Some(k) if h % 2 == 0 && k.kem == kem => Ok(i),
        Some(_) => Err(CKR_KEY_FUNCTION_NOT_PERMITTED),
        None => Err(CKR_KEY_HANDLE_INVALID),
    }
}

unsafe extern "C" fn sign_init(session: CK_SESSION_HANDLE, m: *mut CK_MECHANISM, key: CK_OBJECT_HANDLE) -> CK_RV {
    with(session, |s| {
        if unsafe { (*m).mechanism } != CKM_ML_DSA {
            return Err(CKR_MECHANISM_INVALID);
        }
        let k = private(s, key, false)?;
        s.sign.push((session, k));
        Ok(())
    })
}

unsafe extern "C" fn sign_data(session: CK_SESSION_HANDLE, m: *mut CK_BYTE, n: CK_ULONG, out: *mut CK_BYTE, len: *mut CK_ULONG) -> CK_RV {
    with(session, |s| {
        let i = s.sign.iter().position(|x| x.0 == session).ok_or(CKR_OPERATION_NOT_INITIALIZED)?;
        let k = &s.keys[s.sign[i].1];
        let sig = if out.is_null() {
            vec![0; match k.set { 1 => 2420, 2 => 3309, _ => 4627 }]
        } else {
            sign(k, unsafe { bytes(m, n) })?
        };
        if unsafe { give(&sig, out, len) }? {
            s.sign.remove(i);
        }
        Ok(())
    })
}

unsafe extern "C" fn decapsulate_key(session: CK_SESSION_HANDLE, m: *mut CK_MECHANISM, key: CK_OBJECT_HANDLE, _: *mut CK_ATTRIBUTE, _: CK_ULONG, ct: *mut CK_BYTE, n: CK_ULONG, out: *mut CK_OBJECT_HANDLE) -> CK_RV {
    with(session, |s| {
        if unsafe { (*m).mechanism } != CKM_ML_KEM {
            return Err(CKR_MECHANISM_INVALID);
        }
        let v = decapsulate(&s.keys[private(s, key, true)?], unsafe { bytes(ct, n) })?;
        s.last += 1;
        s.secrets.push((s.last, v));
        unsafe { *out = s.last };
        Ok(())
    })
}

unsafe extern "C" fn destroy_object(session: CK_SESSION_HANDLE, h: CK_OBJECT_HANDLE) -> CK_RV {
    with(session, |s| {
        let i = s.secrets.iter().position(|x| x.0 == h).ok_or(CKR_OBJECT_HANDLE_INVALID)?;
        s.secrets.remove(i);
        Ok(())
    })
}

unsafe extern "C" fn random(session: CK_SESSION_HANDLE, p: *mut CK_BYTE, n: CK_ULONG) -> CK_RV {
    with(session, |_| {
        let out = unsafe { std::slice::from_raw_parts_mut(p, n as usize) };
        getrandom::fill(out).map_err(|_| CKR_GENERAL_ERROR)
    })
}

macro_rules! table { ($t:ident, $major:expr, $minor:expr $(, $extra:ident = $f:expr)*) => {
    $t {
        version: CK_VERSION { major: $major, minor: $minor },
        C_Initialize: Some(initialize),
        C_Finalize: Some(finalize),
        C_GetFunctionList: Some(C_GetFunctionList),
        C_GetSlotList: Some(get_slot_list),
        C_GetTokenInfo: Some(get_token_info),
        C_OpenSession: Some(open_session),
        C_CloseSession: Some(close_session),
        C_CloseAllSessions: Some(close_all_sessions),
        C_Login: Some(login),
        C_Logout: Some(logout),
        C_FindObjectsInit: Some(find_init),
        C_FindObjects: Some(find),
        C_FindObjectsFinal: Some(find_final),
        C_GetAttributeValue: Some(get_attributes),
        C_GenerateKeyPair: Some(generate),
        C_SignInit: Some(sign_init),
        C_Sign: Some(sign_data),
        C_DestroyObject: Some(destroy_object),
        C_GenerateRandom: Some(random),
        $($extra: Some($f),)*
        ..unsafe { std::mem::zeroed() }
    }
}; }

static V2: CK_FUNCTION_LIST = table!(CK_FUNCTION_LIST, 2, 40);
static V3_2: CK_FUNCTION_LIST_3_2 = table!(CK_FUNCTION_LIST_3_2, 3, 2,
    C_GetInterface = C_GetInterface, C_DecapsulateKey = decapsulate_key);

#[no_mangle]
pub unsafe extern "C" fn C_GetFunctionList(list: *mut *mut CK_FUNCTION_LIST) -> CK_RV {
    unsafe { *list = (&raw const V2).cast_mut() };
    CKR_OK
}

struct Interface(CK_INTERFACE);
unsafe impl Sync for Interface {}
static INTERFACE: Interface = Interface(CK_INTERFACE {
    pInterfaceName: c"PKCS 11".as_ptr() as *mut _,
    pFunctionList: (&raw const V3_2) as *mut _,
    flags: 0,
});

/// Knows one interface: "PKCS 11" 3.2.
#[no_mangle]
pub unsafe extern "C" fn C_GetInterface(_: *mut CK_UTF8CHAR, v: *mut CK_VERSION, out: *mut *mut CK_INTERFACE, _: CK_FLAGS) -> CK_RV {
    if unsafe { v.as_ref() }.is_some_and(|v| (v.major, v.minor) != (3, 2)) {
        return CKR_FUNCTION_FAILED;
    }
    unsafe { *out = (&raw const INTERFACE.0).cast_mut() };
    CKR_OK
}
