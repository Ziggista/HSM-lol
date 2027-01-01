//! Certificates (X.509 v3), requests (PKCS #10) and revocation lists (CRL
//! v2), read and written.  The profiles are those of
//! `tools/python/mldsa-ca.py`.

use super::der::{self, Put, Reader, Writer};
use super::time::Date;
use core::fmt::{self, Write};
use heapless::Vec;
use pico2hsm_pqc::{mldsa, mlkem};
use sha2::{Digest, Sha256, Sha384, Sha512};

// ─── Object identifiers ──────────────────────────────────────────────────────

const COMMON_NAME: &[u8] = &[0x55, 4, 3];
const COUNTRY: &[u8] = &[0x55, 4, 6];
const SUBJECT_KEY_ID: &[u8] = &[0x55, 0x1D, 14];
const KEY_USAGE: &[u8] = &[0x55, 0x1D, 15];
const ALT_NAME: &[u8] = &[0x55, 0x1D, 17];
const BASIC: &[u8] = &[0x55, 0x1D, 19];
const CRL_NUMBER: &[u8] = &[0x55, 0x1D, 20];
const REASON: &[u8] = &[0x55, 0x1D, 21];
const CRL_POINTS: &[u8] = &[0x55, 0x1D, 31];
const AUTHORITY_KEY_ID: &[u8] = &[0x55, 0x1D, 35];
const EXTENDED_USAGE: &[u8] = &[0x55, 0x1D, 37];
const ANY_USAGE: &[u8] = &[0x55, 0x1D, 37, 0];
const AUTHORITY_INFO: &[u8] = &[0x2B, 6, 1, 5, 5, 7, 1, 1];
const CA_ISSUERS: &[u8] = &[0x2B, 6, 1, 5, 5, 7, 48, 2];
const EXTENSION_REQUEST: &[u8] = &[0x2A, 0x86, 0x48, 0x86, 0xF7, 13, 1, 9, 14];
const EC_KEY: &[u8] = &[0x2A, 0x86, 0x48, 0xCE, 0x3D, 2, 1];
const P256: &[u8] = &[0x2A, 0x86, 0x48, 0xCE, 0x3D, 3, 1, 7];
const P384: &[u8] = &[0x2B, 0x81, 4, 0, 34];
const P521: &[u8] = &[0x2B, 0x81, 4, 0, 35];
/// ecdsa-with-SHA256 to -SHA512 are this and 2, 3, 4.
const ECDSA_SHA2: &[u8] = &[0x2A, 0x86, 0x48, 0xCE, 0x3D, 4, 3];
/// RSA's own, rsaEncryption and sha*WithRSAEncryption are this and one more.
const PKCS1: &[u8] = &[0x2A, 0x86, 0x48, 0x86, 0xF7, 13, 1, 1];

/// Attributes of names that have a short form.
const ATTRIBUTES: [(&str, &[u8]); 7] = [
    ("CN", COMMON_NAME),
    ("C", COUNTRY),
    ("L", &[0x55, 4, 7]),
    ("ST", &[0x55, 4, 8]),
    ("O", &[0x55, 4, 10]),
    ("OU", &[0x55, 4, 11]),
    (
        "DC",
        &[0x09, 0x92, 0x26, 0x89, 0x93, 0xF2, 0x2C, 0x64, 1, 25],
    ),
];

/// What a certificate that isn't a CA's is for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Purpose {
    Server,
    User,
    Mail,
    Code,
    Any,
}

impl Purpose {
    pub const ALL: [(&'static str, Self); 5] = [
        ("SERVER", Self::Server),
        ("USER", Self::User),
        ("MAIL", Self::Mail),
        ("CODE", Self::Code),
        ("ANY", Self::Any),
    ];

    pub const fn oid(self) -> Option<&'static [u8]> {
        Some(match self {
            Self::Server => &[0x2B, 6, 1, 5, 5, 7, 3, 1],
            Self::User => &[0x2B, 6, 1, 5, 5, 7, 3, 2],
            Self::Code => &[0x2B, 6, 1, 5, 5, 7, 3, 3],
            Self::Mail => &[0x2B, 6, 1, 5, 5, 7, 3, 4],
            Self::Any => return None,
        })
    }
}

/// Text from outside, safe for a terminal: everything but printable ASCII
/// as `\xx`, so nothing can move the cursor or look like another letter.
pub struct Safe<'a>(pub &'a [u8]);

impl fmt::Display for Safe<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        for &b in self.0 {
            match b {
                b'\\' => f.write_str("\\\\")?,
                b' '..=b'~' => f.write_char(b.into())?,
                _ => write!(f, "\\{b:02X}")?,
            }
        }
        Ok(())
    }
}

/// An object identifier as numbers.
struct Dotted<'a>(&'a [u8]);

impl fmt::Display for Dotted<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let mut n = 0u64;
        let mut first = true;
        for &b in self.0 {
            n = n.checked_mul(128).ok_or(fmt::Error)? | u64::from(b & 0x7F);
            if b & 0x80 == 0 {
                if first {
                    let top = (n / 40).min(2);
                    write!(f, "{top}.{}", n - 40 * top)?;
                    first = false;
                } else {
                    write!(f, ".{n}")?;
                }
                n = 0;
            }
        }
        Ok(())
    }
}

// ─── Names ───────────────────────────────────────────────────────────────────

/// A distinguished name (its contents, or all of its DER).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Name<'a>(pub &'a [u8]);

/// `f(attribute, tag, value)` for each part.
fn parts<'a>(name: &'a [u8], f: &mut dyn FnMut(&'a [u8], der::Value<'a>)) -> Option<()> {
    let mut all = Reader(name);
    let mut set = all.inside(der::SEQUENCE)?;
    all.end()?;
    while !set.is_empty() {
        let mut one = set.inside(der::SET)?;
        loop {
            let mut pair = one.inside(der::SEQUENCE)?;
            f(pair.tagged(der::OID)?.body, pair.any()?);
            pair.end()?;
            if one.is_empty() {
                break;
            }
        }
    }
    Some(())
}

impl<'a> Name<'a> {
    /// The common name, or else the first part.
    pub fn short(&self) -> &'a [u8] {
        let (mut cn, mut first) = (None, None);
        parts(self.0, &mut |oid, v| {
            if oid == COMMON_NAME {
                cn = Some(v.body);
            }
            first = first.or(Some(v.body));
        });
        cn.or(first).unwrap_or(b"")
    }

    pub fn is_empty(&self) -> bool {
        self.0 == [der::SEQUENCE, 0]
    }
}

impl fmt::Display for Name<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let mut result = Ok(());
        let mut first = true;
        parts(self.0, &mut |oid, v| {
            let mut one = || {
                if !core::mem::take(&mut first) {
                    f.write_str(", ")?;
                }
                match ATTRIBUTES.iter().find(|a| a.1 == oid) {
                    Some(a) => f.write_str(a.0)?,
                    None => write!(f, "{}", Dotted(oid))?,
                }
                write!(f, "={}", Safe(v.body))
            };
            if result.is_ok() {
                result = one();
            }
        });
        result?;
        if first {
            f.write_str("(no name)")?;
        }
        Ok(())
    }
}

/// Write the name that a person typed: `CN=Lab root, O=Home`, or only the
/// common name.  `Err(None)`: it isn't one.
pub fn write_name<const N: usize>(
    w: &mut Writer<'_, N>,
    text: &str,
) -> Result<(), Option<der::Full>> {
    let text = text.trim();
    fn attribute(t: &str) -> Option<(&'static [u8], &str)> {
        let (k, v) = t.split_once('=')?;
        let a = ATTRIBUTES
            .iter()
            .find(|a| a.0.eq_ignore_ascii_case(k.trim()))?;
        Some((a.1, v.trim()))
    }
    let with_parts = attribute(text).is_some();
    let at = w.0.len();
    let one = |w: &mut Writer<'_, N>, oid: &[u8], v: &str| -> Result<(), Option<der::Full>> {
        let fits = match oid {
            COUNTRY => v.len() == 2 && v.bytes().all(|b| b.is_ascii_uppercase()),
            _ => (1..=64).contains(&v.len()),
        };
        if !fits || !v.bytes().all(|b| (b' '..=b'~').contains(&b)) {
            return Err(None);
        }
        let tag = match oid {
            COUNTRY => der::PRINTABLE,
            // domainComponent, RFC 4519 2.4.
            [0x09, ..] => der::IA5,
            _ => der::UTF8,
        };
        w.value(der::SET, |w| {
            w.value(der::SEQUENCE, |w| {
                w.bytes(der::OID, oid)?;
                w.bytes(tag, v.as_bytes())
            })
        })
        .map_err(Some)
    };
    if with_parts {
        for p in text.split(',') {
            let (oid, v) = attribute(p).ok_or(None)?;
            one(w, oid, v)?;
        }
    } else {
        one(w, COMMON_NAME, text)?;
    }
    w.wrap(at, der::SEQUENCE).map_err(Some)
}

// ─── Keys ────────────────────────────────────────────────────────────────────

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    MlDsa(mldsa::Set),
    MlKem(mlkem::Set),
    P256,
    P384,
    P521,
    /// Bits.
    Rsa(u16),
    Other,
}

impl fmt::Display for Kind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Kind::MlDsa(s) => s.name(),
            Kind::MlKem(mlkem::Set::MlKem768) => "ML-KEM-768",
            Kind::MlKem(mlkem::Set::MlKem1024) => "ML-KEM-1024",
            Kind::P256 => "P-256",
            Kind::P384 => "P-384",
            Kind::P521 => "P-521",
            Kind::Rsa(bits) => return write!(f, "RSA-{bits}"),
            Kind::Other => "a kind this box doesn't know",
        })
    }
}

/// A public key as in a certificate (SubjectPublicKeyInfo).
#[derive(Clone, Copy, Debug)]
pub struct PublicKey<'a> {
    pub der: &'a [u8],
    pub kind: Kind,
    /// The bits of the bit string.
    pub bits: &'a [u8],
}

fn rsa_parts(bits: &[u8]) -> Option<(&[u8], &[u8])> {
    let mut r = Reader(bits);
    let mut both = r.inside(der::SEQUENCE)?;
    r.end()?;
    let (n, e) = (both.unsigned()?, both.unsigned()?);
    both.end()?;
    Some((n, e))
}

impl<'a> PublicKey<'a> {
    pub fn read(der: &'a [u8]) -> Option<Self> {
        let mut r = Reader(der);
        let mut info = r.inside(der::SEQUENCE)?;
        r.end()?;
        let mut alg = info.inside(der::SEQUENCE)?;
        let bits = info.bits()?;
        info.end()?;
        let oid = alg.tagged(der::OID)?.body;
        let more = alg.0;
        let kind = if let Some(s) = mldsa::Set::ALL.into_iter().find(|s| s.oid() == oid) {
            (bits.len() == s.pk_len() && more.is_empty()).then_some(Kind::MlDsa(s))?
        } else if let Some(s) = [mlkem::Set::MlKem768, mlkem::Set::MlKem1024]
            .into_iter()
            .find(|s| s.oid() == oid)
        {
            (bits.len() == s.ek_len() && more.is_empty()).then_some(Kind::MlKem(s))?
        } else if oid == EC_KEY {
            match alg.tagged(der::OID)?.body {
                P256 => Kind::P256,
                P384 if bits.len() == 97 && bits[0] == 4 => Kind::P384,
                P521 if bits.len() == 133 && bits[0] == 4 => Kind::P521,
                _ => Kind::Other,
            }
        } else if oid.split_last() == Some((&1, PKCS1)) {
            let (n, _) = rsa_parts(bits)?;
            Kind::Rsa((n.len() * 8 - n[0].leading_zeros() as usize).min(0xFFFF) as u16)
        } else {
            Kind::Other
        };
        Some(PublicKey { der, kind, bits })
    }

    /// RFC 5280 4.2.1.2 (1).  SHA-1 only names the key here.
    pub fn id(&self) -> [u8; 20] {
        sha1::Sha1::digest(self.bits).into()
    }

    pub fn code(&self) -> super::records::KeyCode {
        let mut c = [0; 8];
        c.copy_from_slice(&Sha256::digest(self.der)[..8]);
        c
    }

    /// Whether `sig` is this key's over `message`, by `alg` (the contents of
    /// the AlgorithmIdentifier).
    pub fn signed(&self, alg: &[u8], message: &[u8], sig: &[u8]) -> bool {
        let mut a = Reader(alg);
        let Some(oid) = a.tagged(der::OID).map(|v| v.body) else {
            return false;
        };
        match self.kind {
            Kind::MlDsa(s) => {
                oid == s.oid() && a.is_empty() && {
                    crate::watchdog::progress();
                    let m = mldsa::Message::Pure {
                        msg: message,
                        ctx: &[],
                    };
                    mldsa::verify(s, self.bits, m, sig)
                }
            }
            Kind::P384 | Kind::P521 => {
                let Some((&hash, ECDSA_SHA2)) = oid.split_last() else {
                    return false;
                };
                let curve = if self.kind == Kind::P384 {
                    pico2hsm_core::key::KeyType::EcPrivateP384
                } else {
                    pico2hsm_core::key::KeyType::EcPrivateP521
                };
                let Some(h) = digest(hash, 2, message) else {
                    return false;
                };
                a.is_empty()
                    && crate::crypto::asymmetric::ecdsa_verify(curve, self.bits, &h, sig)
                        == Ok(true)
            }
            #[cfg(feature = "rsa")]
            Kind::Rsa(2048..=4096) => rsa_signed(self.bits, oid, message, sig),
            _ => false,
        }
    }
}

/// SHA-256, -384 or -512, which is `id - first`.
fn digest(id: u8, first: u8, message: &[u8]) -> Option<Vec<u8, 64>> {
    match id.wrapping_sub(first) {
        0 => Vec::from_slice(&Sha256::digest(message)),
        1 => Vec::from_slice(&Sha384::digest(message)),
        2 => Vec::from_slice(&Sha512::digest(message)),
        _ => return None,
    }
    .ok()
}

#[cfg(feature = "rsa")]
#[inline(never)]
fn rsa_signed(key: &[u8], oid: &[u8], message: &[u8], sig: &[u8]) -> bool {
    use rsa::{BigUint, Pkcs1v15Sign, RsaPublicKey};
    let Some((&hash, PKCS1)) = oid.split_last() else {
        return false;
    };
    let (Some((n, e)), Some(h)) = (rsa_parts(key), digest(hash, 11, message)) else {
        return false;
    };
    let scheme = match hash {
        11 => Pkcs1v15Sign::new::<Sha256>(),
        12 => Pkcs1v15Sign::new::<Sha384>(),
        _ => Pkcs1v15Sign::new::<Sha512>(),
    };
    RsaPublicKey::new(BigUint::from_bytes_be(n), BigUint::from_bytes_be(e))
        .is_ok_and(|k| k.verify(scheme, &h, sig).is_ok())
}

// ─── Reading certificates, requests and lists ────────────────────────────────

/// The three parts that all of them have.
struct Signed<'a> {
    /// What is signed, and its contents.
    tbs: &'a [u8],
    body: Reader<'a>,
    /// The contents of the AlgorithmIdentifier.
    alg: &'a [u8],
    sig: &'a [u8],
}

fn signed(der: &[u8]) -> Option<Signed<'_>> {
    let mut r = Reader(der);
    let mut all = r.inside(der::SEQUENCE)?;
    r.end()?;
    let tbs = all.tagged(der::SEQUENCE)?;
    let alg = all.tagged(der::SEQUENCE)?.body;
    let sig = all.bits()?;
    all.end()?;
    Some(Signed {
        tbs: tbs.whole,
        body: Reader(tbs.body),
        alg,
        sig,
    })
}

#[derive(Clone, Copy, Debug)]
pub struct Certificate<'a> {
    pub der: &'a [u8],
    tbs: &'a [u8],
    alg: &'a [u8],
    sig: &'a [u8],
    pub serial: &'a [u8],
    pub issuer: Name<'a>,
    pub subject: Name<'a>,
    pub from: u64,
    pub to: u64,
    pub key: PublicKey<'a>,
    pub ca: bool,
    /// CAs allowed below it.
    pub path: Option<u8>,
    /// Key usage bits, digitalSignature in bit 15.
    usage: Option<u16>,
    key_id: Option<&'a [u8]>,
    /// The contents of the extension: all of GeneralNames.
    pub names: Option<&'a [u8]>,
    /// The contents of the list of purposes.
    pub purposes: Option<&'a [u8]>,
    /// It has a critical part that this box doesn't know.
    pub unknown: bool,
}

pub const SIGNS_CERTIFICATES: u16 = 0x0400;
pub const SIGNS_LISTS: u16 = 0x0200;

/// `f(oid, critical, value)` for each of some extensions.
fn extensions<'a>(
    list: &mut Reader<'a>,
    mut f: impl FnMut(&'a [u8], bool, &'a [u8]) -> Option<()>,
) -> Option<()> {
    while !list.is_empty() {
        let mut e = list.inside(der::SEQUENCE)?;
        let oid = e.tagged(der::OID)?.body;
        let critical = if e.0.first() == Some(&1) {
            e.boolean()?
        } else {
            false
        };
        let value = e.tagged(der::OCTETS)?.body;
        e.end()?;
        f(oid, critical, value)?;
    }
    Some(())
}

impl<'a> Certificate<'a> {
    pub fn read(der: &'a [u8]) -> Option<Self> {
        let s = signed(der)?;
        let mut t = s.body;
        let mut version = t.inside(0xA0)?;
        if version.small()? != 2 {
            return None;
        }
        version.end()?;
        let serial = t.unsigned()?;
        if t.tagged(der::SEQUENCE)?.body != s.alg {
            return None;
        }
        let issuer = Name(t.tagged(der::SEQUENCE)?.whole);
        let mut dates = t.inside(der::SEQUENCE)?;
        let (from, to) = (dates.time()?, dates.time()?);
        dates.end()?;
        let subject = Name(t.tagged(der::SEQUENCE)?.whole);
        parts(issuer.0, &mut |_, _| ())?;
        parts(subject.0, &mut |_, _| ())?;
        let key = PublicKey::read(t.tagged(der::SEQUENCE)?.whole)?;
        let mut c = Certificate {
            der,
            tbs: s.tbs,
            alg: s.alg,
            sig: s.sig,
            serial,
            issuer,
            subject,
            from,
            to,
            key,
            ca: false,
            path: None,
            usage: None,
            key_id: None,
            names: None,
            purposes: None,
            unknown: false,
        };
        let mut list = t.inside(0xA3)?;
        t.end()?;
        let mut all = list.inside(der::SEQUENCE)?;
        list.end()?;
        extensions(&mut all, |oid, critical, value| {
            let mut v = Reader(value);
            match oid {
                BASIC => {
                    let mut b = v.inside(der::SEQUENCE)?;
                    if b.0.first() == Some(&1) {
                        c.ca = b.boolean()?;
                    }
                    if !b.is_empty() {
                        c.path = Some(b.small()?);
                    }
                    b.end()?;
                }
                KEY_USAGE => {
                    let bits = v.tagged(der::BITS)?.body;
                    c.usage = Some(match bits {
                        [_, a] => u16::from(*a) << 8,
                        [_, a, b] => u16::from_be_bytes([*a, *b]),
                        _ => return None,
                    });
                }
                SUBJECT_KEY_ID => c.key_id = Some(v.tagged(der::OCTETS)?.body),
                ALT_NAME => {
                    c.names = Some(value);
                    return Some(());
                }
                EXTENDED_USAGE => c.purposes = Some(v.inside(der::SEQUENCE)?.0),
                AUTHORITY_KEY_ID | CRL_POINTS | AUTHORITY_INFO => return Some(()),
                _ => {
                    c.unknown |= critical;
                    return Some(());
                }
            }
            v.end()
        })?;
        Some(c)
    }

    pub fn self_signed(&self) -> bool {
        self.issuer == self.subject && self.key.signed(self.alg, self.tbs, self.sig)
    }

    pub fn signed_by(&self, ca: &Certificate<'_>) -> bool {
        self.issuer == ca.subject && ca.key.signed(self.alg, self.tbs, self.sig)
    }

    /// `usage`: [`SIGNS_CERTIFICATES`] or [`SIGNS_LISTS`].
    pub fn may(&self, usage: u16) -> bool {
        self.ca && self.usage.map_or(true, |u| u & usage != 0)
    }

    /// Whether its holders are limited to some purposes, as a CA's own.
    pub fn limits(&self) -> Option<&'a [u8]> {
        self.purposes
            .filter(|p| !each_oid(p).any(|o| o == ANY_USAGE))
    }

    pub fn allows(&self, purpose: Purpose) -> bool {
        match self.limits() {
            None => true,
            Some(l) => purpose.oid().is_some_and(|p| each_oid(l).any(|o| o == p)),
        }
    }

    pub fn print(&self) -> [u8; 32] {
        Sha256::digest(self.der).into()
    }
}

fn each_oid(list: &[u8]) -> impl Iterator<Item = &[u8]> {
    let mut r = Reader(list);
    core::iter::from_fn(move || Some(r.tagged(der::OID)?.body))
}

/// A list of purposes for people.
pub struct Purposes<'a>(pub &'a [u8]);

impl fmt::Display for Purposes<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        for (i, o) in each_oid(self.0).enumerate() {
            if i > 0 {
                f.write_str(", ")?;
            }
            match Purpose::ALL.iter().find(|p| p.1.oid() == Some(o)) {
                Some(p) => f.write_str(p.0)?,
                None if o == ANY_USAGE => f.write_str("ANY")?,
                None => write!(f, "{}", Dotted(o))?,
            }
        }
        Ok(())
    }
}

#[derive(Clone, Copy, Debug)]
pub struct Request<'a> {
    info: &'a [u8],
    alg: &'a [u8],
    sig: &'a [u8],
    pub subject: Name<'a>,
    pub key: PublicKey<'a>,
    /// The contents of the extension: all of GeneralNames.
    pub names: Option<&'a [u8]>,
    /// It asks for more, which isn't given.
    pub others: u8,
}

impl<'a> Request<'a> {
    pub fn read(der: &'a [u8]) -> Option<Self> {
        let s = signed(der)?;
        let mut t = s.body;
        if t.small()? != 0 {
            return None;
        }
        let subject = Name(t.tagged(der::SEQUENCE)?.whole);
        parts(subject.0, &mut |_, _| ())?;
        let key = PublicKey::read(t.tagged(der::SEQUENCE)?.whole)?;
        let mut r = Request {
            info: s.tbs,
            alg: s.alg,
            sig: s.sig,
            subject,
            key,
            names: None,
            others: 0,
        };
        let mut attributes = t.inside(0xA0)?;
        t.end()?;
        while !attributes.is_empty() {
            let mut a = attributes.inside(der::SEQUENCE)?;
            let oid = a.tagged(der::OID)?.body;
            let mut values = a.inside(der::SET)?;
            a.end()?;
            if oid != EXTENSION_REQUEST {
                r.others = r.others.saturating_add(1);
                continue;
            }
            let mut list = values.inside(der::SEQUENCE)?;
            values.end()?;
            extensions(&mut list, |oid, _, value| {
                if oid == ALT_NAME {
                    // Twice would leave it open which one is meant.
                    if r.names.replace(value).is_some() {
                        return None;
                    }
                } else {
                    r.others = r.others.saturating_add(1);
                }
                Some(())
            })?;
        }
        Some(r)
    }

    /// Whoever made the request has the key in it.
    pub fn proven(&self) -> bool {
        self.key.signed(self.alg, self.info, self.sig)
    }
}

/// Another name for a certificate's holder.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct AltName<'a> {
    tag: u8,
    body: &'a [u8],
}

impl fmt::Display for AltName<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match (self.tag, self.body) {
            (0x81, b) => write!(f, "mail {}", Safe(b)),
            (0x82, b) => write!(f, "DNS {}", Safe(b)),
            (0x86, b) => write!(f, "address {}", Safe(b)),
            (0x87, &[a, b, c, d]) => write!(f, "IP {a}.{b}.{c}.{d}"),
            (_, b) => {
                f.write_str("IP ")?;
                for (i, two) in b.chunks(2).enumerate() {
                    let colon = if i > 0 { ":" } else { "" };
                    write!(f, "{colon}{:x}", u16::from_be_bytes([two[0], two[1]]))?;
                }
                Ok(())
            }
        }
    }
}

/// Call `f` for each name.  `None`: there is one of a kind that this box
/// can't show, or none at all.
pub fn each_name<'a>(names: &'a [u8], mut f: impl FnMut(AltName<'a>)) -> Option<()> {
    let mut r = Reader(names);
    let mut list = r.inside(der::SEQUENCE)?;
    r.end()?;
    loop {
        let v = list.any()?;
        let known = match v.tag {
            0x81 | 0x82 | 0x86 => !v.body.is_empty(),
            0x87 => matches!(v.body.len(), 4 | 16),
            _ => false,
        };
        f(known.then_some(AltName {
            tag: v.tag,
            body: v.body,
        })?);
        if list.is_empty() {
            return Some(());
        }
    }
}

/// Write names typed by a person, with commas between them: IPv4 addresses,
/// mail addresses, and the rest host names.  `Err(None)`: one is none.
pub fn write_names<const N: usize>(
    w: &mut Writer<'_, N>,
    text: &str,
) -> Result<(), Option<der::Full>> {
    let at = w.0.len();
    for n in text.split(',').map(str::trim) {
        let host = |h: &str| {
            let h = h.strip_prefix("*.").unwrap_or(h);
            h.len() <= 253
                && h.split('.').all(|l| {
                    (1..=63).contains(&l.len())
                        && l.bytes()
                            .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
                })
        };
        let mut ip = [0u8; 4];
        let numbers = n.split('.').count() == 4
            && n.split('.').zip(&mut ip).all(|(p, b)| {
                p.parse().is_ok_and(|v| {
                    *b = v;
                    true
                })
            });
        if numbers {
            w.bytes(0x87, &ip).map_err(Some)?;
        } else if n.split_once('@').is_some_and(|(who, h)| {
            host(h) && !who.is_empty() && who.bytes().all(|b| b.is_ascii_graphic())
        }) {
            w.bytes(0x81, n.as_bytes()).map_err(Some)?;
        } else if host(n) {
            w.bytes(0x82, n.as_bytes()).map_err(Some)?;
        } else {
            return Err(None);
        }
    }
    w.wrap(at, der::SEQUENCE).map_err(Some)
}

/// A revocation list.
#[derive(Clone, Copy, Debug)]
pub struct List<'a> {
    tbs: &'a [u8],
    alg: &'a [u8],
    sig: &'a [u8],
    pub issuer: Name<'a>,
    entries: &'a [u8],
    pub number: u64,
}

impl<'a> List<'a> {
    pub fn read(der: &'a [u8]) -> Option<Self> {
        let s = signed(der)?;
        let mut t = s.body;
        if t.small()? != 1 || t.tagged(der::SEQUENCE)?.body != s.alg {
            return None;
        }
        let issuer = Name(t.tagged(der::SEQUENCE)?.whole);
        t.time()?;
        if matches!(t.0.first(), Some(&(der::UTC_TIME | der::TIME))) {
            t.time()?;
        }
        let entries = t.maybe(der::SEQUENCE)?.map_or(&[][..], |v| v.body);
        let mut number = 0;
        if let Some(e) = t.maybe(0xA0)? {
            let mut outer = Reader(e.body);
            let mut all = outer.inside(der::SEQUENCE)?;
            extensions(&mut all, |oid, _, value| {
                if oid == CRL_NUMBER {
                    let n = Reader(value).unsigned()?;
                    number =
                        (n.len() <= 8).then(|| n.iter().fold(0, |a, &b| a << 8 | u64::from(b)))?;
                }
                Some(())
            })?;
        }
        t.end()?;
        Some(List {
            tbs: s.tbs,
            alg: s.alg,
            sig: s.sig,
            issuer,
            entries,
            number,
        })
    }

    pub fn from(&self, ca: &Certificate<'_>) -> bool {
        self.issuer == ca.subject && ca.key.signed(self.alg, self.tbs, self.sig)
    }

    /// `f(serial number, when, reason)` for each certificate on it.
    pub fn each(&self, mut f: impl FnMut(&'a [u8], u64, u8) -> Option<()>) -> Option<()> {
        let mut r = Reader(self.entries);
        while !r.is_empty() {
            let mut e = r.inside(der::SEQUENCE)?;
            let (serial, when) = (e.unsigned()?, e.time()?);
            let mut reason = 0;
            if let Some(more) = e.maybe(der::SEQUENCE)? {
                extensions(&mut Reader(more.body), |oid, _, value| {
                    if oid == REASON {
                        match value {
                            [der::ENUMERATED, 1, n] => reason = *n,
                            _ => return None,
                        }
                    }
                    Some(())
                })?;
            }
            e.end()?;
            f(serial, when, reason)?;
        }
        Some(())
    }
}

// ─── Writing ─────────────────────────────────────────────────────────────────

pub fn write_algorithm<const N: usize>(w: &mut Writer<'_, N>, set: mldsa::Set) -> Put {
    w.value(der::SEQUENCE, |w| w.bytes(der::OID, set.oid()))
}

/// SubjectPublicKeyInfo of a key with no parameters (ML-DSA, ML-KEM).
pub fn write_key<const N: usize>(w: &mut Writer<'_, N>, oid: &[u8], key: &[u8]) -> Put {
    w.value(der::SEQUENCE, |w| {
        w.value(der::SEQUENCE, |w| w.bytes(der::OID, oid))?;
        w.bits(key)
    })
}

fn write_extension<const N: usize>(
    w: &mut Writer<'_, N>,
    oid: &[u8],
    critical: bool,
    value: impl FnOnce(&mut Writer<'_, N>) -> Put,
) -> Put {
    w.value(der::SEQUENCE, |w| {
        w.bytes(der::OID, oid)?;
        if critical {
            w.bytes(1, &[0xFF])?;
        }
        w.value(der::OCTETS, value)
    })
}

/// What goes into a certificate.
pub struct New<'a> {
    /// The signing key's parameter set.
    pub set: mldsa::Set,
    pub serial: &'a [u8; 16],
    pub issuer: Name<'a>,
    /// The CA's subject key identifier.
    pub issuer_id: &'a [u8],
    pub subject: Name<'a>,
    pub from: u64,
    pub to: u64,
    pub key: &'a PublicKey<'a>,
    /// `Some(CAs allowed below it)`: a CA's.
    pub ca: Option<Option<u8>>,
    pub names: Option<&'a [u8]>,
    /// The contents of the list of purposes.
    pub purposes: Option<&'a [u8]>,
    pub crl_url: &'a str,
    pub ca_url: &'a str,
}

impl New<'_> {
    /// What gets signed.
    pub fn write<const N: usize>(&self, w: &mut Writer<'_, N>) -> Put {
        w.value(der::SEQUENCE, |w| {
            w.value(0xA0, |w| w.unsigned(&[2]))?;
            w.unsigned(self.serial)?;
            write_algorithm(w, self.set)?;
            w.raw(self.issuer.0)?;
            w.value(der::SEQUENCE, |w| {
                w.time(self.from)?;
                w.time(self.to)
            })?;
            w.raw(self.subject.0)?;
            w.raw(self.key.der)?;
            w.value(0xA3, |w| w.value(der::SEQUENCE, |w| self.extensions(w)))
        })
    }

    fn extensions<const N: usize>(&self, w: &mut Writer<'_, N>) -> Put {
        write_extension(w, BASIC, true, |w| {
            w.value(der::SEQUENCE, |w| {
                if let Some(path) = self.ca {
                    w.bytes(1, &[0xFF])?;
                    if let Some(n) = path {
                        w.unsigned(&[n])?;
                    }
                }
                Ok(())
            })
        })?;
        write_extension(w, KEY_USAGE, true, |w| {
            w.bytes(
                der::BITS,
                match (self.ca, self.key.kind) {
                    (Some(_), _) => &[1, 0x06],
                    (_, Kind::MlKem(_)) => &[5, 0x20], // RFC 9935
                    _ => &[7, 0x80],
                },
            )
        })?;
        write_extension(w, SUBJECT_KEY_ID, false, |w| {
            w.bytes(der::OCTETS, &self.key.id())
        })?;
        write_authority(w, self.issuer_id)?;
        if let Some(names) = self.names {
            // RFC 5280 4.2.1.6.
            write_extension(w, ALT_NAME, self.subject.is_empty(), |w| w.raw(names))?;
        }
        if let Some(p) = self.purposes {
            write_extension(w, EXTENDED_USAGE, false, |w| w.bytes(der::SEQUENCE, p))?;
        }
        if !self.crl_url.is_empty() {
            write_extension(w, CRL_POINTS, false, |w| {
                w.value(der::SEQUENCE, |w| {
                    w.value(der::SEQUENCE, |w| {
                        w.value(0xA0, |w| {
                            w.value(0xA0, |w| w.bytes(0x86, self.crl_url.as_bytes()))
                        })
                    })
                })
            })?;
        }
        if !self.ca_url.is_empty() {
            write_extension(w, AUTHORITY_INFO, false, |w| {
                w.value(der::SEQUENCE, |w| {
                    w.value(der::SEQUENCE, |w| {
                        w.bytes(der::OID, CA_ISSUERS)?;
                        w.bytes(0x86, self.ca_url.as_bytes())
                    })
                })
            })?;
        }
        Ok(())
    }
}

fn write_authority<const N: usize>(w: &mut Writer<'_, N>, id: &[u8]) -> Put {
    write_extension(w, AUTHORITY_KEY_ID, false, |w| {
        w.value(der::SEQUENCE, |w| w.bytes(0x80, id))
    })
}

/// The identifier that a CA's own certificate gives its key, or the usual one.
pub fn authority_id(ca: &Certificate<'_>) -> Vec<u8, 32> {
    ca.key_id
        .and_then(|i| Vec::from_slice(i).ok())
        .unwrap_or_else(|| {
            let mut v = Vec::new();
            let _ = v.extend_from_slice(&ca.key.id());
            v
        })
}

/// The signed part of a request.
pub fn write_request<const N: usize>(w: &mut Writer<'_, N>, subject: Name<'_>, key: &[u8]) -> Put {
    w.value(der::SEQUENCE, |w| {
        w.unsigned(&[0])?;
        w.raw(subject.0)?;
        w.raw(key)?;
        w.value(0xA0, |_| Ok(()))
    })
}

/// The signed part of a revocation list.  `entries` writes its certificates
/// with [`write_revoked`].
pub fn write_list<const N: usize>(
    w: &mut Writer<'_, N>,
    set: mldsa::Set,
    ca: &Certificate<'_>,
    (from, to): (u64, u64),
    number: u64,
    entries: impl FnOnce(&mut Writer<'_, N>) -> Put,
) -> Put {
    w.value(der::SEQUENCE, |w| {
        w.unsigned(&[1])?;
        write_algorithm(w, set)?;
        w.raw(ca.subject.0)?;
        w.time(from)?;
        w.time(to)?;
        let at = w.0.len();
        entries(w)?;
        // RFC 5280 5.1.2.6: no empty list.
        if w.0.len() > at {
            w.wrap(at, der::SEQUENCE)?;
        }
        w.value(0xA0, |w| {
            w.value(der::SEQUENCE, |w| {
                write_authority(w, &authority_id(ca))?;
                write_extension(w, CRL_NUMBER, false, |w| w.unsigned(&number.to_be_bytes()))
            })
        })
    })
}

pub fn write_revoked<const N: usize>(
    w: &mut Writer<'_, N>,
    serial: &[u8],
    when: u64,
    reason: u8,
) -> Put {
    w.value(der::SEQUENCE, |w| {
        w.unsigned(serial)?;
        w.time(when)?;
        if reason != 0 {
            w.value(der::SEQUENCE, |w| {
                write_extension(w, REASON, false, |w| w.bytes(der::ENUMERATED, &[reason]))
            })?;
        }
        Ok(())
    })
}

/// `2027-01-31`, for a certificate's dates.
pub fn day(t: u64) -> Date {
    Date::of(t.min(super::time::LIMIT))
}
