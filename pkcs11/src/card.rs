//! The device: PC/SC, and the commands of the SC-HSM applet this module uses
//! (docs/SC_HSM_APDU_REFERENCE.md, w72/README.md).

use crate::Rv;
use cryptoki_sys::*;
use pcsc::{Card, Context, Disposition, Protocols, ShareMode};
use pico2hsm_pqc::{mldsa, mlkem};
use std::ffi::CStr;
use zeroize::Zeroizing;

const AID: [u8; 11] = [
    0xE8, 0x2B, 0x06, 0x01, 0x04, 0x01, 0x81, 0xC3, 0x1F, 0x02, 0x01,
];
/// Largest message one command can carry; longer ones go as a hash.
pub const MAX_MESSAGE: usize = 4000;
/// EF with a key's PKCS#11 label and ID: this high byte and the key's number.
/// OpenSC doesn't use it, and the device doesn't list it.
const NAME_FILE: u8 = 0xC5;

/// Status words to PKCS#11 errors, where the command gives them no other meaning.
fn refused(sw: u16) -> CK_RV {
    match sw {
        0x6600 => CKR_FUNCTION_REJECTED, // nobody pressed APPROVE
        0x6982 => CKR_USER_NOT_LOGGED_IN,
        // Another program selected another applet, which ends the login too.
        0x6D00 | 0x6E00 => CKR_USER_NOT_LOGGED_IN,
        0x6A82 => CKR_KEY_HANDLE_INVALID,
        0x6A84 => CKR_KEY_FUNCTION_NOT_PERMITTED, // use counter at zero
        0x6F5F => CKR_FIPS_SELF_TEST_FAILED,
        _ => CKR_DEVICE_ERROR,
    }
}

fn pcsc_error(e: pcsc::Error) -> CK_RV {
    use pcsc::Error as E;
    match e {
        E::RemovedCard | E::NoSmartcard | E::ReaderUnavailable | E::UnknownReader => {
            CKR_DEVICE_REMOVED
        }
        // Somebody else reset the card: the login is gone.
        E::ResetCard | E::UnpoweredCard => CKR_USER_NOT_LOGGED_IN,
        _ => CKR_DEVICE_ERROR,
    }
}

/// The kinds of key this module knows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Sign(mldsa::Set),
    Kem(mlkem::Set),
}

impl Kind {
    /// Every kind has a public key of its own length.
    pub fn of_public_key(len: usize) -> Option<Self> {
        let sign = mldsa::Set::of_public_key(len).map(Self::Sign);
        sign.or_else(|| mlkem::Set::of_public_key(len).map(Self::Kem))
    }

    pub fn public_key_len(self) -> usize {
        match self {
            Self::Sign(s) => s.pk_len(),
            Self::Kem(s) => s.ek_len(),
        }
    }

    /// The device's ID for making and using such a key.
    pub fn algorithm(self) -> u8 {
        match self {
            Self::Sign(mldsa::Set::MlDsa65) => 0xD5,
            Self::Sign(mldsa::Set::MlDsa87) => 0xD8,
            Self::Kem(mlkem::Set::MlKem768) => 0xDA,
            Self::Kem(mlkem::Set::MlKem1024) => 0xDB,
        }
    }
}

/// Where a box takes PINs from.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PinEntry {
    /// It has no keys.
    Pc,
    /// Only from its own keys.
    Box,
    Either,
}

pub struct Device {
    card: Card,
}

impl Device {
    /// `Err(CKR_TOKEN_NOT_PRESENT)`: nothing in the reader; `Err(CKR_TOKEN_NOT_RECOGNIZED)`:
    /// a card, but not this firmware.
    pub fn open(ctx: &Context, reader: &CStr) -> Rv<Self> {
        use pcsc::Error as E;
        // Wait up to two seconds for a program that is just finishing: pcscd
        // frees the reader a moment after one that ended without a goodbye.
        let mut tries = 20;
        let card = loop {
            match ctx.connect(reader, ShareMode::Shared, Protocols::ANY) {
                Err(E::SharingViolation) if tries > 0 => {
                    tries -= 1;
                    std::thread::sleep(std::time::Duration::from_millis(100));
                }
                r => break r,
            }
        };
        let card = card.map_err(|e| match e {
            E::SharingViolation => CKR_DEVICE_ERROR, // another program holds it
            E::NoSmartcard | E::RemovedCard | E::UnknownReader | E::ReaderUnavailable => {
                CKR_TOKEN_NOT_PRESENT
            }
            _ => CKR_TOKEN_NOT_RECOGNIZED,
        })?;
        let mut d = Device { card };
        d.run(|c| {
            c.select().map_err(|_| CKR_TOKEN_NOT_RECOGNIZED)?;
            // SELF-TEST STATUS: a SmartCard-HSM has no such command.
            match c.send(0x80, 0x54, 0x64, 0, &[])? {
                (0x9000, r) if r.len() >= 5 && r[0] == 1 => Ok(()),
                _ => Err(CKR_TOKEN_NOT_RECOGNIZED),
            }
        })?;
        Ok(d)
    }

    /// Keep other programs off the device while it is logged in: with a
    /// shared reader they could use the login, or end it.  If one is
    /// connected already, go on without.
    pub fn exclusive(&mut self, on: bool) {
        let mode = if on {
            ShareMode::Exclusive
        } else {
            ShareMode::Shared
        };
        let _ = self
            .card
            .reconnect(mode, Protocols::ANY, Disposition::LeaveCard);
    }

    /// Run commands with no other program's in between.
    pub fn run<R>(&mut self, f: impl FnOnce(&Commands<'_>) -> Rv<R>) -> Rv<R> {
        let t = self.card.transaction().map_err(pcsc_error)?;
        let r = f(&Commands(&t));
        let _ = t.end(Disposition::LeaveCard);
        r
    }
}

pub struct Commands<'a>(&'a Card);

impl Commands<'_> {
    fn send(&self, cla: u8, ins: u8, p1: u8, p2: u8, data: &[u8]) -> Rv<(u16, Vec<u8>)> {
        // Extended length throughout: signatures need it.
        let mut a = vec![cla, ins, p1, p2, 0];
        if !data.is_empty() {
            let n = u16::try_from(data.len()).map_err(|_| CKR_DATA_LEN_RANGE)?;
            a.extend(n.to_be_bytes());
            a.extend(data);
        }
        a.extend([0, 0]);
        // `buf` and `all` may hold a decapsulated secret, `a` the PIN.
        let mut buf = Zeroizing::new(vec![0u8; 8192]);
        let mut all = Zeroizing::new(Vec::with_capacity(8192));
        loop {
            let r = self.0.transmit(&a, &mut buf);
            a.fill(0);
            let r = r.map_err(pcsc_error)?;
            let (body, sw) = r.split_at(r.len().checked_sub(2).ok_or(CKR_DEVICE_ERROR)?);
            all.extend_from_slice(body);
            match sw {
                // An ML-DSA-87 signature comes in two parts: GET RESPONSE.
                [0x61, _] if all.len() < 8192 && !body.is_empty() => {
                    a = vec![0x00, 0xC0, 0x00, 0x00, 0x00, 0x00, 0x00];
                }
                [0x61, _] => return Err(CKR_DEVICE_ERROR),
                sw => {
                    return Ok((
                        u16::from_be_bytes([sw[0], sw[1]]),
                        std::mem::take(&mut *all),
                    ))
                }
            }
        }
    }

    fn command(&self, cla: u8, ins: u8, p1: u8, p2: u8, data: &[u8]) -> Rv<Vec<u8>> {
        match self.send(cla, ins, p1, p2, data)? {
            (0x9000, r) => Ok(r),
            (sw, _) => Err(refused(sw)),
        }
    }

    /// Also ends a login.
    pub fn select(&self) -> Rv<()> {
        self.command(0x00, 0xA4, 0x04, 0x00, &AID).map(drop)
    }

    /// Attempts left for the user PIN.
    pub fn attempts(&self) -> Rv<Option<u8>> {
        Ok(match self.send(0x00, 0x20, 0x00, 0x81, &[])?.0 {
            0x9000 => None,
            0x6983 => Some(0),
            sw if sw & 0xFFF0 == 0x63C0 => Some((sw & 0xF) as u8),
            _ => None,
        })
    }

    /// Where the box takes PINs from.
    pub fn pin_entry(&self) -> Rv<PinEntry> {
        Ok(match self.send(0x80, 0x5C, 0x01, 0x00, &[])? {
            (0x9000, r) if r.first() == Some(&1) => match r.get(1) {
                Some(1) => PinEntry::Either,
                _ => PinEntry::Box,
            },
            _ => PinEntry::Pc,
        })
    }

    /// `None`: typed on the box, which takes as long as the person does.
    pub fn login(&self, pin: Option<&[u8]>) -> Rv<()> {
        let r = match pin {
            Some(pin) => self.send(0x00, 0x20, 0x00, 0x81, pin)?,
            None => self.send(0x80, 0x5C, 0x00, 0x00, &[0x00, 0x20, 0x00, 0x81])?,
        };
        match r.0 {
            0x9000 => Ok(()),
            0x6983 | 0x63C0 => Err(CKR_PIN_LOCKED),
            sw if sw & 0xFFF0 == 0x63C0 => Err(CKR_PIN_INCORRECT),
            0x6700 => Err(CKR_PIN_LEN_RANGE),
            // On the box: cancelled, or nobody typed.
            0x6401 | 0x6408 => Err(CKR_FUNCTION_CANCELED),
            0x6982 | 0x6985 => Err(CKR_USER_PIN_NOT_INITIALIZED),
            sw => Err(refused(sw)),
        }
    }

    /// Numbers of all keys, of any type.
    pub fn keys(&self) -> Rv<Vec<u8>> {
        let r = self.command(0x80, 0x58, 0, 0, &[])?;
        let refs = r.chunks_exact(2).filter(|c| c[0] == 0xCC && c[1] != 0);
        Ok(refs.map(|c| c[1]).collect())
    }

    /// Those that the PIN opens.  A W72 has a PIN of its own for the keys in
    /// it, and DIP switch 7 says which of the two was asked for.
    pub fn open_keys(&self) -> Rv<Vec<u8>> {
        let mut keys = self.keys()?;
        // Firmware without a W72 refuses the question.
        if let (0x9000, r) = self.send(0x80, 0x54, 0x69, 2, &[])? {
            if let [_, _, _, open, in_w72 @ ..] = &r[..] {
                keys.retain(|k| in_w72.contains(k) == (*open != 0));
            }
        }
        Ok(keys)
    }

    /// The public key, or `None` for a key that is not post-quantum.
    pub fn public_key(&self, key: u8) -> Rv<Option<(Kind, Vec<u8>)>> {
        match self.send(0x80, 0x54, 0x60, key, &[])? {
            (0x9000, r) => Ok(Kind::of_public_key(r.len()).map(|kind| (kind, r))),
            (0x6985 | 0x6A82, _) => Ok(None),
            (sw, _) => Err(refused(sw)),
        }
    }

    /// `w72`: a key in the W72, which makes ML-DSA-87 only.
    pub fn generate(&self, key: u8, kind: Kind, w72: bool, allow_hash: bool) -> Rv<Vec<u8>> {
        let algorithm = kind.algorithm();
        let mut data = vec![0x5F, 0x29, 1, if w72 { 0xDC } else { algorithm }];
        if allow_hash {
            data.extend([0x91, 2, algorithm, algorithm + 1]);
        }
        let mut r = match self.send(0x00, 0x46, key, 0, &data)? {
            (0x9000, r) => r,
            (0x6581, _) => return Err(CKR_DEVICE_MEMORY),
            (0x6A80 | 0x6A81, _) => return Err(CKR_MECHANISM_INVALID), // firmware without it
            (sw, _) => return Err(refused(sw)),
        };
        let at = r.len().checked_sub(kind.public_key_len());
        Ok(r.split_off(at.ok_or(CKR_DEVICE_ERROR)?))
    }

    pub fn delete(&self, key: u8) -> Rv<()> {
        self.command(0x00, 0xE4, 0x02, 0x00, &[0xCC, key])?;
        // Most keys made with mldsa-ca.py have no name file.
        let _ = self.command(0x00, 0xE4, 0x02, 0x00, &[NAME_FILE, key]);
        Ok(())
    }

    /// Sign `message`, or with `hashed` its 64-byte representative µ.  Waits
    /// for APPROVE.
    pub fn sign(&self, key: u8, set: mldsa::Set, message: &[u8], hashed: bool) -> Rv<Vec<u8>> {
        let algorithm = Kind::Sign(set).algorithm() + u8::from(hashed);
        match self.send(0x80, 0x68, key, algorithm, message)? {
            (0x9000, r) if r.len() == set.sig_len() => Ok(r),
            (0x9000, _) => Err(CKR_DEVICE_ERROR),
            // The key may not sign a hash, so the message is too long for it.
            (0x6985, _) if hashed => Err(CKR_DATA_LEN_RANGE),
            (sw, _) => Err(refused(sw)),
        }
    }

    /// The secret in `ciphertext`.  Waits for APPROVE.
    pub fn decapsulate(
        &self,
        key: u8,
        set: mlkem::Set,
        ciphertext: &[u8],
    ) -> Rv<Zeroizing<Vec<u8>>> {
        let algorithm = Kind::Kem(set).algorithm();
        let secret = self.command(0x80, 0x62, key, algorithm, ciphertext)?;
        let secret = Zeroizing::new(secret);
        if secret.len() != mlkem::SECRET_LEN {
            return Err(CKR_DEVICE_ERROR);
        }
        Ok(secret)
    }

    pub fn random(&self, out: &mut [u8]) -> Rv<()> {
        for part in out.chunks_mut(128) {
            let le = part.len() as u8;
            let mut buf = [0u8; 300];
            let r = self
                .0
                .transmit(&[0x00, 0x84, 0x00, 0x00, le], &mut buf)
                .map_err(pcsc_error)?;
            if r.len() != part.len() + 2 || r[part.len()..] != [0x90, 0x00] {
                return Err(CKR_DEVICE_ERROR);
            }
            part.copy_from_slice(&r[..part.len()]);
        }
        Ok(())
    }

    fn read(&self, file: [u8; 2]) -> Option<Vec<u8>> {
        let at = [0x54, 0x04, file[0], file[1], 0, 0];
        self.command(0x00, 0xB1, 0, 0, &at).ok()
    }

    pub fn read_name(&self, key: u8) -> Option<Vec<u8>> {
        self.read([NAME_FILE, key])
    }

    pub fn write_name(&self, key: u8, content: &[u8]) -> Rv<()> {
        let mut data = vec![0x54, 2, 0, 0, 0x53, 0x82];
        data.extend((content.len() as u16).to_be_bytes());
        data.extend(content);
        self.command(0x00, 0xD7, NAME_FILE, key, &data).map(drop)
    }

    /// The label given to `sc-hsm-tool --initialize`, in EF.TokenInfo.
    pub fn label(&self) -> Option<String> {
        let t = self.read([0x2F, 0x03])?;
        // SEQUENCE { INTEGER version, OCTET STRING serial, .., [0] label, .. }
        let (0x30, body, _) = tlv(&t)? else {
            return None;
        };
        let mut rest = body;
        while let Some((tag, value, more)) = tlv(rest) {
            if tag == 0x80 {
                return String::from_utf8(value.to_vec()).ok();
            }
            rest = more;
        }
        None
    }
}

/// (tag, value, what follows) of a DER element with a one-byte tag.
pub fn tlv(d: &[u8]) -> Option<(u8, &[u8], &[u8])> {
    let (&tag, d) = d.split_first()?;
    let (&n, d) = d.split_first()?;
    let (n, d) = match n {
        0..=0x7F => (usize::from(n), d),
        0x81 => (usize::from(*d.first()?), &d[1..]),
        0x82 => (
            usize::from(*d.first()?) << 8 | usize::from(*d.get(1)?),
            &d[2..],
        ),
        _ => return None,
    };
    Some((tag, d.get(..n)?, &d[n..]))
}
