//! The certificate authority: RC MR SR IS IC XC VW DC RV RL.

use super::der::{self, Writer};
use super::records::{self, Issued, KeyCode, NO_END, URL};
use super::status::{in_w72, kind_name};
use super::term::{say, send, Hex, Out};
use super::time::{DAY, LIMIT};
use super::x509::{
    self, day, AltName, Certificate, Kind, List, Name, New, PublicKey, Purpose, Purposes, Request,
    Safe, SIGNS_CERTIFICATES, SIGNS_LISTS,
};
use super::{line16, question, Buf, Cli, Env, No, Port, Yes};
use crate::protocol::sc_hsm::KeyMeta;
use crate::security::pq;
use core::fmt::Write;
use heapless::Vec;
use pico2hsm_core::key::KeyType;
use pico2hsm_pqc::mldsa;

const CERTIFICATE: &str = "CERTIFICATE";
const REQUEST: &str = "CERTIFICATE REQUEST";
const LIST: &str = "X509 CRL";

/// The applet takes this much to sign at once.
const MOST_SIGNED: usize = 4000;
/// New certificates start a little early, for clocks that are behind.
const EARLY: u64 = 300;

const REASONS: [(&str, u8); 6] = [
    ("UNKNOWN", 0),
    ("KEY", 1),
    ("CA", 2),
    ("MOVED", 3),
    ("REPLACED", 4),
    ("CLOSED", 5),
];

fn reason(n: u8) -> &'static str {
    REASONS.iter().find(|r| r.1 == n).map_or("other", |r| r.0)
}

/// A certificate's serial number as the register has it.
fn pad(serial: &[u8]) -> Option<[u8; 16]> {
    let mut s = [0; 16];
    s.get_mut(16usize.checked_sub(serial.len())?..)?
        .copy_from_slice(serial);
    Some(s)
}

fn unpadded(serial: &[u8; 16]) -> &[u8] {
    let zeros = serial.iter().take_while(|b| **b == 0).count();
    &serial[zeros.min(15)..]
}

/// Whether hex digits typed by a person start this serial number.
fn starts(serial: &[u8], digits: &str) -> bool {
    let mut n = 0;
    for c in digits.chars().filter(|c| !matches!(c, ':' | ' ')) {
        let have = serial
            .get(n / 2)
            .map(|b| if n % 2 == 0 { b >> 4 } else { b & 15 });
        if c.to_digit(16) != have.map(u32::from) {
            return false;
        }
        n += 1;
    }
    n > 0
}

fn show_certificate(env: &mut Env<'_>, c: &Certificate<'_>) {
    say!(env, "  name      {}", c.subject);
    say!(env, "  issued by {}", c.issuer);
    say!(env, "  serial    {}", Hex(c.serial, 0));
    say!(env, "  valid     {} to {}", day(c.from), day(c.to));
    say!(
        env,
        "  key       {}, code {}",
        c.key.kind,
        Hex(&c.key.code(), 0)
    );
    match (c.ca, c.path) {
        (false, _) => {}
        (true, Some(0)) => say!(env, "  CA        no CAs below it"),
        (true, Some(n)) => say!(env, "  CA        {n} levels of CAs below it"),
        (true, None) => say!(env, "  CA        any CAs below it"),
    }
    if let Some(p) = c.purposes {
        say!(env, "  for       {}", Purposes(p));
    }
    show_names(env, c.names);
    if c.unknown {
        say!(env, "  It has a critical part that this box doesn't know.");
    }
    say!(env, "  SHA-256   {}", Hex(&c.print(), 2));
}

/// `false`: there is a name that this box can't show.
fn show_names(env: &mut Env<'_>, names: Option<&[u8]>) -> bool {
    let show = |n: AltName<'_>| say!(env, "  also      {n}");
    let all = names.map_or(true, |n| x509::each_name(n, show).is_some());
    if !all {
        say!(env, "  also      a name of a kind that this box can't show");
    }
    all
}

/// `out` has something to be signed.  Have `key` sign it, and put the whole
/// together there.  `sig` is for the signature.
#[allow(clippy::too_many_arguments)]
fn sign(
    link: &mut super::Link,
    env: &mut Env<'_>,
    key: u8,
    set: mldsa::Set,
    text: &crate::port::screen::Lines,
    out: &mut Buf,
    sig: &mut Buf,
) -> Yes {
    if out.len() > MOST_SIGNED {
        return Err(No::Full);
    }
    sig.clear();
    let algo = pq::Kind::Sign(set).algo();
    link.ask(env, text, [0x80, 0x68, key, algo], out, Some(sig))?;
    let mut w = Writer(out);
    x509::write_algorithm(&mut w, set)?;
    w.bits(sig)?;
    w.wrap(0, der::SEQUENCE)?;
    Ok(())
}

const BROKEN: No = No::Say("the box made something that doesn't check out. Nothing was kept");

fn random_serial() -> [u8; 16] {
    use rand_core::RngCore;
    let mut s = [0; 16];
    crate::protocol::sc_hsm::FwRng.fill_bytes(&mut s);
    // Always 16 bytes, and positive.
    s[0] = s[0] & 0x3F | 0x40;
    s
}

/// The start of a name for the register.
fn short(name: &[u8]) -> [u8; 16] {
    let mut s = [0; 16];
    let n = name.len().min(16);
    s[..n].copy_from_slice(&name[..n]);
    s
}

fn until(key: u8, to: u64) -> crate::port::screen::Line {
    line16(format_args!("K{key} to {}", day(to)))
}

/// What a key's code looks like on the screen.
fn code16(code: &KeyCode) -> crate::port::screen::Line {
    line16(format_args!("{}", Hex(code, 0)))
}

/// What a post-quantum key does, in whichever chip it is.
fn kind(m: &KeyMeta) -> Option<pq::Kind> {
    if in_w72(m.algo) {
        return Some(pq::Kind::Sign(mldsa::Set::MlDsa87));
    }
    pq::Kind::from_algo(m.algo).filter(|_| KeyType::is_post_quantum(m.key_type))
}

/// A CA on this box: its key, and the certificate in [`Cli::issuer`].
#[derive(Clone, Copy)]
struct Ca {
    key: u8,
    set: mldsa::Set,
    code: KeyCode,
}

impl Cli {
    /// A key that signs.
    fn signing_key(&mut self, env: &mut Env<'_>, question: &str) -> Yes<(u8, mldsa::Set)> {
        let usual = self
            .keys(env)
            .find(|m| matches!(kind(m), Some(pq::Kind::Sign(_))) && in_w72(m.algo) == env.w72())
            .map(|m| m.key_id & 0xFF);
        let n = self.input.number(env, question, usual, 1..=251)? as u8;
        self.note.0 = n;
        let m = self.key(env, n)?;
        match kind(&m) {
            Some(pq::Kind::Sign(set)) => self.right_chip(env, &m).map(|()| (n, set)),
            _ => {
                say!(env, "Key {n} is {}.", kind_name(m.key_type, m.algo));
                Err(No::Say("only ML-DSA keys sign certificates here"))
            }
        }
    }

    /// The CA that signs, with its certificate in `issuer`.
    fn ca(&mut self, env: &mut Env<'_>, may: u16) -> Yes<Ca> {
        let (key, set) = self.signing_key(env, "CA key")?;
        if !records::load_cert(env.ks, key, &mut self.issuer)? {
            return Err(No::Say(
                "that key has no certificate yet: RC makes a root, MR and IC a sub CA",
            ));
        }
        let now = env.now()?;
        let c = Certificate::read(&self.issuer).ok_or(BROKEN)?;
        if c.unknown || !c.may(may) {
            return Err(No::Say("that key's certificate doesn't allow this"));
        }
        if now > c.to || now + EARLY < c.from {
            say!(env, "It is valid from {} to {}.", day(c.from), day(c.to));
            return Err(No::Say("that CA's certificate isn't valid today"));
        }
        say!(env, "CA: {}", c.subject);
        Ok(Ca {
            key,
            set,
            code: c.key.code(),
        })
    }

    /// Where `out`'s certificate goes: into the store as `key`'s own.
    fn keep(&mut self, env: &mut Env<'_>, key: u8) -> Yes {
        let (is_ca, code) = {
            let c = Certificate::read(&self.out).ok_or(BROKEN)?;
            self.note.1.copy_from_slice(&c.print()[..8]);
            (c.ca, c.key.code())
        };
        records::save_cert(env.ks, key, &self.out)?;
        say!(env, "The certificate is stored with key {key}.");
        if is_ca {
            self.addresses(env, &code)?;
        }
        Ok(())
    }

    /// The addresses that a CA puts into what it issues.
    fn addresses(&mut self, env: &mut Env<'_>, ca: &KeyCode) -> Yes {
        let mut s = records::settings(env.ks, ca)?;
        let before = s.clone();
        for (question, at) in [
            (
                "Web address of its revocation list, or NONE",
                &mut s.crl_url,
            ),
            ("Web address of its certificate, or NONE", &mut s.ca_url),
        ] {
            let usual = if at.is_empty() { "NONE" } else { at.as_str() };
            let text = self.input.ask(env, question, Some(usual))?;
            if text.eq_ignore_ascii_case("NONE") {
                at.clear();
                continue;
            }
            let good = text.starts_with("http://") || text.starts_with("https://");
            if !good || text.len() > URL || !text.bytes().all(|b| b.is_ascii_graphic()) {
                return Err(No::Say(
                    "it starts with http:// and has up to 100 characters. IC asks again",
                ));
            }
            *at = records::Url::try_from(text.as_str()).unwrap_or_default();
        }
        if s != before {
            records::save_settings(env.ks, &s)?;
        }
        Ok(())
    }

    /// Ask before a key's certificate is replaced.
    fn may_replace(&mut self, env: &mut Env<'_>, key: u8) -> Yes {
        if !records::load_cert(env.ks, key, &mut self.issuer).unwrap_or(false) {
            return Ok(());
        }
        if let Some(c) = Certificate::read(&self.issuer) {
            say!(
                env,
                "Key {key} has a certificate already: {}, to {}.",
                c.subject,
                day(c.to)
            );
        }
        self.input.confirm(env, "REPLACE")
    }

    /// The name that somebody types.
    fn name(&mut self, env: &mut Env<'_>) -> Yes<Vec<u8, 512>> {
        let text = self.input.ask(
            env,
            "Name, such as Lab root or CN=Lab root,O=Home,C=AU",
            None,
        )?;
        let mut name = Vec::new();
        x509::write_name(&mut Writer(&mut name), &text).map_err(|e| {
            e.map_or(
                No::Say("write it like CN=Lab root,O=Home,C=AU; 64 characters a part"),
                No::from,
            )
        })?;
        Ok(name)
    }

    fn end(&mut self, env: &mut Env<'_>, usual: u32, now: u64) -> Yes<u64> {
        let days = self
            .input
            .number(env, "Days it is valid", Some(usual), 1..=36_500)?;
        let to = now + u64::from(days) * DAY;
        if to >= LIMIT {
            return Err(No::Say("this box counts only to the end of 2105"));
        }
        Ok(to)
    }

    /// `public` in DER, in `issuer`.
    fn own_key(&mut self, env: &mut Env<'_>, key: u8, set: mldsa::Set) -> Yes {
        self.link.public(env, key, &mut self.pasted)?;
        self.issuer.clear();
        x509::write_key(&mut Writer(&mut self.issuer), set.oid(), &self.pasted)?;
        Ok(())
    }

    pub(super) fn root(&mut self, env: &mut Env<'_>) -> Yes {
        let now = env.now()?;
        let (key, set) = self.signing_key(env, "Key")?;
        if env.w72() {
            return Err(No::Say(
                "never a root in the W72, as it has no backup: MR makes a request",
            ));
        }
        self.may_replace(env, key)?;
        let name = self.name(env)?;
        let to = self.end(env, 3650, now)?;
        let path = self
            .input
            .ask(env, "Levels of CAs below it: 0 to 9, or ANY", Some("ANY"))?;
        let path = match path.parse::<u8>() {
            Ok(n @ 0..=9) => Some(n),
            _ if path.eq_ignore_ascii_case("ANY") => None,
            _ => return Err(No::Say("that is none of the choices")),
        };
        self.forget_last();
        self.own_key(env, key, set)?;
        let public = PublicKey::read(&self.issuer).ok_or(BROKEN)?;
        New {
            set,
            serial: &random_serial(),
            issuer: Name(&name),
            issuer_id: &public.id(),
            subject: Name(&name),
            from: now - EARLY,
            to,
            key: &public,
            ca: Some(path),
            names: None,
            purposes: None,
            crl_url: "",
            ca_url: "",
        }
        .write(&mut Writer(&mut self.out))?;
        let l = question(
            "MAKE ROOT CA?",
            Name(&name).short(),
            &until(key, to),
            &code16(&public.code()),
        );
        sign(
            &mut self.link,
            env,
            key,
            set,
            &l,
            &mut self.out,
            &mut self.pasted,
        )?;
        let c = Certificate::read(&self.out).filter(Certificate::self_signed);
        show_certificate(env, &c.ok_or(BROKEN)?);
        self.label = Some(CERTIFICATE);
        send(env, CERTIFICATE, &self.out);
        self.keep(env, key)
    }

    pub(super) fn request(&mut self, env: &mut Env<'_>) -> Yes {
        let (key, set) = self.signing_key(env, "Key")?;
        let name = self.name(env)?;
        self.forget_last();
        self.own_key(env, key, set)?;
        x509::write_request(&mut Writer(&mut self.out), Name(&name), &self.issuer)?;
        let code = PublicKey::read(&self.issuer).ok_or(BROKEN)?.code();
        let l = question(
            "MAKE REQUEST?",
            Name(&name).short(),
            &line16(format_args!("Key {key}")),
            &code16(&code),
        );
        sign(
            &mut self.link,
            env,
            key,
            set,
            &l,
            &mut self.out,
            &mut self.pasted,
        )?;
        if !Request::read(&self.out).is_some_and(|r| r.proven()) {
            return Err(BROKEN);
        }
        say!(
            env,
            "Key code {}. Give this to the CA above, and its answer to IC.",
            Hex(&code, 0)
        );
        self.label = Some(REQUEST);
        send(env, REQUEST, &self.out);
        Ok(())
    }

    pub(super) fn sign_ca(&mut self, env: &mut Env<'_>) -> Yes {
        let ca = self.ca(env, SIGNS_CERTIFICATES)?;
        let most = Certificate::read(&self.issuer).ok_or(BROKEN)?.path;
        if most == Some(0) {
            return Err(No::Say("that CA may not have other CAs below it"));
        }
        let now = env.now()?;
        let to = self.end(env, 1825, now)?;
        let most = most.map_or(9, |n| n - 1);
        let path = self.input.number(
            env,
            "Levels of CAs below the new one",
            Some(0),
            0..=most.into(),
        )?;
        self.certify(env, ca, now, to, Some(path as u8), Purpose::Any)
    }

    pub(super) fn issue(&mut self, env: &mut Env<'_>) -> Yes {
        let ca = self.ca(env, SIGNS_CERTIFICATES)?;
        let purpose = self.input.choose(
            env,
            "For a SERVER, USER, MAIL, CODE or ANY",
            Some("SERVER"),
            &Purpose::ALL,
        )?;
        if !Certificate::read(&self.issuer)
            .ok_or(BROKEN)?
            .allows(purpose)
        {
            return Err(No::Say(
                "that CA's own certificate doesn't allow that purpose",
            ));
        }
        let now = env.now()?;
        let to = self.end(env, 365, now)?;
        self.certify(env, ca, now, to, None, purpose)
    }

    /// Sign the certificate for a request.  `sub`: a CA's, with so many
    /// levels below it.
    fn certify(
        &mut self,
        env: &mut Env<'_>,
        ca: Ca,
        now: u64,
        to: u64,
        sub: Option<u8>,
        purpose: Purpose,
    ) -> Yes {
        self.input.paste(
            env,
            "the certificate request",
            &[REQUEST, "NEW CERTIFICATE REQUEST"],
            &mut self.pasted,
        )?;
        let issuer = Certificate::read(&self.issuer).ok_or(BROKEN)?;
        let request = Request::read(&self.pasted).ok_or(No::Say("that isn't a request"))?;
        say!(env, "The request:");
        say!(env, "  name      {}", request.subject);
        say!(
            env,
            "  key       {}, code {}",
            request.key.kind,
            Hex(&request.key.code(), 0)
        );
        let all_shown = show_names(env, request.names);
        if request.others > 0 {
            say!(
                env,
                "  It asks for {} more things, which it won't get.",
                request.others
            );
        }
        if !request.proven() {
            return Err(No::Say(
                "its signature is wrong, or from a kind of key that this box can't check",
            ));
        }
        if !all_shown {
            return Err(No::Say("the box signs only what it can show"));
        }
        if request.subject == issuer.subject {
            return Err(No::Say("it has the CA's own name"));
        }
        if request.key.code() == ca.code {
            return Err(No::Say("it is for the CA's own key"));
        }
        // Names for a server that forgot to ask: nothing reads the CN today.
        let mut typed: Vec<u8, 1024> = Vec::new();
        let mut names = request.names;
        if sub.is_none() && names.is_none() && purpose == Purpose::Server {
            let text = self.input.ask(
                env,
                "It has no host names. Type them, with commas, or NONE",
                Some("NONE"),
            )?;
            if !text.eq_ignore_ascii_case("NONE") {
                x509::write_names(&mut Writer(&mut typed), &text).map_err(|e| {
                    e.map_or(
                        No::Say("that is no host name, address or mail address"),
                        No::from,
                    )
                })?;
                names = Some(&typed);
            }
        }
        if request.subject.is_empty() && (sub.is_some() || names.is_none()) {
            return Err(No::Say("it has no name"));
        }
        let to = if to > issuer.to {
            say!(env, "Cut to the CA's own end, {}.", day(issuer.to));
            issuer.to
        } else {
            to
        };
        let settings = records::settings(env.ks, &ca.code)?;
        let serial = random_serial();
        let mut oid: Vec<u8, 16> = Vec::new();
        let purposes = match (sub, purpose.oid()) {
            // Whatever limits the CA limits the one below.
            (Some(_), _) => issuer.limits(),
            (None, Some(o)) => {
                Writer(&mut oid).bytes(der::OID, o)?;
                Some(&oid[..])
            }
            (None, None) => None,
        };
        self.label = None;
        self.out.clear();
        New {
            set: ca.set,
            serial: &serial,
            issuer: issuer.subject,
            issuer_id: &x509::authority_id(&issuer),
            subject: request.subject,
            from: (now - EARLY).max(issuer.from),
            to,
            key: &request.key,
            ca: sub.map(Some),
            names,
            purposes,
            crl_url: &settings.crl_url,
            ca_url: &settings.ca_url,
        }
        .write(&mut Writer(&mut self.out))?;
        // The first host name, for a request without a common name.
        let mut who: Vec<u8, 64> = Vec::new();
        let _ = who.extend_from_slice(
            request
                .subject
                .short()
                .get(..64)
                .unwrap_or(request.subject.short()),
        );
        if let (true, Some(n)) = (who.is_empty(), names) {
            let mut text: heapless::String<64> = heapless::String::new();
            x509::each_name(n, |a| {
                if text.is_empty() && write!(text, "{a}").is_err() {
                    let _ = text.push_str("?");
                }
            });
            let _ = who.extend_from_slice(text.as_bytes());
        }
        let l = question(
            if sub.is_some() {
                "APPROVE SUB CA?"
            } else {
                "APPROVE CERT?"
            },
            &who,
            &until(ca.key, to),
            &code16(&request.key.code()),
        );
        sign(
            &mut self.link,
            env,
            ca.key,
            ca.set,
            &l,
            &mut self.out,
            &mut self.pasted,
        )?;
        let c = Certificate::read(&self.out)
            .filter(|c| c.signed_by(&issuer))
            .ok_or(BROKEN)?;
        self.note.1.copy_from_slice(&c.print()[..8]);
        // Before it leaves the box: one that isn't in the register can't be
        // revoked by name.
        let entry = Issued {
            ca: ca.code,
            serial,
            end: to as u32,
            revoked: 0,
            reason: 0,
            name: short(&who),
        };
        records::record(env.ks, &entry, now)?;
        say!(env, "The certificate:");
        show_certificate(env, &c);
        self.label = Some(CERTIFICATE);
        send(env, CERTIFICATE, &self.out);
        Ok(())
    }

    pub(super) fn import_certificate(&mut self, env: &mut Env<'_>) -> Yes {
        self.input
            .paste(env, "the certificate", &[CERTIFICATE], &mut self.pasted)?;
        let c = Certificate::read(&self.pasted)
            .ok_or(No::Say("that isn't a certificate of version 3"))?;
        show_certificate(env, &c);
        // Whose is it?
        self.label = None;
        let mut owner = None;
        for m in self.keys(env) {
            if in_w72(m.algo) != env.w72() {
                continue;
            }
            let same = match (kind(&m), c.key.kind) {
                (Some(pq::Kind::Sign(a)), Kind::MlDsa(b)) => a == b,
                (Some(pq::Kind::Kem(a)), Kind::MlKem(b)) => a == b,
                _ => false,
            };
            if same {
                self.link.public(env, m.key_id as u8, &mut self.out)?;
                if self.out[..] == *c.key.bits {
                    owner = Some(m.key_id as u8);
                    break;
                }
            }
        }
        let key = owner.ok_or(No::Say(
            "it isn't for a post-quantum key of this login (switch 7: whose PIN)",
        ))?;
        self.note.0 = key;
        if c.issuer == c.subject && !c.self_signed() {
            return Err(No::Say("its signature is wrong"));
        }
        let same = records::load_cert(env.ks, key, &mut self.issuer).unwrap_or(false)
            && self.issuer == self.pasted;
        if !same {
            self.may_replace(env, key)?;
        }
        self.out.clear();
        self.out
            .extend_from_slice(&self.pasted)
            .map_err(|_| No::Full)?;
        self.label = Some(CERTIFICATE);
        self.keep(env, key)
    }

    /// A key's stored certificate, in `issuer`.
    fn stored(&mut self, env: &mut Env<'_>, n: &str) -> Yes<u8> {
        let key = n
            .parse::<u8>()
            .ok()
            .filter(|n| *n != 0)
            .ok_or(No::Say("that is none of the choices"))?;
        self.note.0 = key;
        if records::load_cert(env.ks, key, &mut self.issuer)? {
            Ok(key)
        } else {
            Err(No::Say("no certificate is stored for that key (LK)"))
        }
    }

    pub(super) fn export_certificate(&mut self, env: &mut Env<'_>) -> Yes {
        let what = self.input.ask(env, "Key number, or LAST", Some("LAST"))?;
        if what.eq_ignore_ascii_case("LAST") {
            let label = self
                .label
                .ok_or(No::Say("nothing has gone out since power-up"))?;
            send(env, label, &self.out);
        } else {
            self.stored(env, &what)?;
            send(env, CERTIFICATE, &self.issuer);
        }
        Ok(())
    }

    pub(super) fn delete_certificate(&mut self, env: &mut Env<'_>) -> Yes {
        let what = self.input.ask(env, "Key number", None)?;
        let key = self.stored(env, &what)?;
        if let Some(c) = Certificate::read(&self.issuer) {
            show_certificate(env, &c);
        }
        say!(
            env,
            "The key stays. XC saves a copy of the certificate first."
        );
        self.input.confirm(env, "DELETE")?;
        records::delete_cert(env.ks, key).map(|_| ())
    }

    pub(super) fn view(&mut self, env: &mut Env<'_>) -> Yes {
        let what = self.input.ask(
            env,
            "Key number, LAST, ISSUED (by this box) or PASTE",
            Some("LAST"),
        )?;
        let der: &Buf = if what.eq_ignore_ascii_case("ISSUED") {
            return show_register(env);
        } else if what.eq_ignore_ascii_case("PASTE") {
            self.input.paste(
                env,
                "a certificate, request or revocation list",
                &[CERTIFICATE, REQUEST, "NEW CERTIFICATE REQUEST", LIST],
                &mut self.pasted,
            )?;
            &self.pasted
        } else if what.eq_ignore_ascii_case("LAST") {
            if matches!(self.label, None | Some(super::keys::BACKUP)) {
                return Err(No::Say("no certificate has gone out since power-up"));
            }
            &self.out
        } else {
            self.stored(env, &what)?;
            &self.issuer
        };
        if let Some(c) = Certificate::read(der) {
            show_certificate(env, &c);
            if c.issuer == c.subject {
                let good = c.self_signed();
                say!(
                    env,
                    "  signature {}",
                    if good { "its own, good" } else { "WRONG" }
                );
            }
        } else if let Some(r) = Request::read(der) {
            say!(env, "  a request");
            say!(env, "  name      {}", r.subject);
            say!(
                env,
                "  key       {}, code {}",
                r.key.kind,
                Hex(&r.key.code(), 0)
            );
            show_names(env, r.names);
            say!(
                env,
                "  signature {}",
                if r.proven() {
                    "good"
                } else {
                    "WRONG, or not one this box can check"
                }
            );
        } else if let Some(l) = List::read(der) {
            say!(env, "  a revocation list, number {}", l.number);
            say!(env, "  issued by {}", l.issuer);
            l.each(|serial, when, why| {
                say!(env, "  {}  {}  {}", Hex(serial, 0), day(when), reason(why));
                Some(())
            })
            .ok_or(No::Say("the list is damaged"))?;
        } else {
            return Err(No::Say("the box can't read that"));
        }
        Ok(())
    }

    pub(super) fn revoke(&mut self, env: &mut Env<'_>) -> Yes {
        let ca = self.ca(env, SIGNS_LISTS)?;
        let what = self.input.ask(
            env,
            "Serial number, or how it starts (VW ISSUED), or CRL to read in a list",
            None,
        )?;
        let now = env.now()?;
        if what.eq_ignore_ascii_case("CRL") {
            return self.read_list(env, ca, now);
        }
        let (mut found, mut more) = (None, false);
        records::each_issued(env.ks, |e| {
            if e.ca == ca.code && starts(unpadded(&e.serial), &what) {
                more |= found.replace(*e).is_some();
            }
            true
        })?;
        if more {
            return Err(No::Say("more than one starts like that: type more of it"));
        }
        let mut entry = match found {
            Some(e) => e,
            None => {
                let serial =
                    whole_number(&what).ok_or(No::Say("this CA has issued none like that"))?;
                say!(
                    env,
                    "This box has no certificate with that number in its register."
                );
                self.input.confirm(env, "ADD")?;
                Issued {
                    ca: ca.code,
                    serial,
                    end: NO_END,
                    revoked: 0,
                    reason: 0,
                    name: [0; 16],
                }
            }
        };
        show_entry(env.port, &entry);
        if entry.revoked != 0 {
            return Err(No::Say("it is revoked already"));
        }
        entry.reason = self.input.choose(
            env,
            "Why: KEY stolen, CA stolen, MOVED, REPLACED, CLOSED or UNKNOWN",
            Some("UNKNOWN"),
            &REASONS,
        )?;
        self.input.confirm(env, "REVOKE")?;
        entry.revoked = now as u32;
        records::record(env.ks, &entry, now)?;
        say!(
            env,
            "Nobody knows before the next list is out: RL {} signs it.",
            ca.key
        );
        Ok(())
    }

    /// Take over what an earlier list of this CA has on it.
    fn read_list(&mut self, env: &mut Env<'_>, ca: Ca, now: u64) -> Yes {
        self.input
            .paste(env, "the CA's last list", &[LIST], &mut self.pasted)?;
        let issuer = Certificate::read(&self.issuer).ok_or(BROKEN)?;
        let list = List::read(&self.pasted)
            .filter(|l| l.from(&issuer))
            .ok_or(No::Say("that isn't a list that this CA signed"))?;
        let (mut n, mut done) = (0, Ok(()));
        let read = list.each(|serial, when, reason| {
            let Some(serial) = pad(serial) else {
                done = Err(No::Say("a serial number on it is longer than 16 bytes"));
                return None;
            };
            // What the register knows of it stays.
            let mut entry = Issued {
                ca: ca.code,
                serial,
                end: NO_END,
                revoked: 0,
                reason: 0,
                name: [0; 16],
            };
            done = records::each_issued(env.ks, |e| {
                let same = e.ca == ca.code && e.serial == serial;
                if same {
                    entry = *e;
                }
                !same
            });
            if done.is_ok() && entry.revoked == 0 {
                entry.revoked = when.clamp(1, LIMIT) as u32;
                entry.reason = reason;
                done = records::record(env.ks, &entry, now);
                n += 1;
            }
            done.is_ok().then_some(())
        });
        done?;
        read.ok_or(No::Say("the list is damaged"))?;
        let mut s = records::settings(env.ks, &ca.code)?;
        if list.number > s.crl_number {
            s.crl_number = list.number;
            records::save_settings(env.ks, &s)?;
        }
        say!(env, "{n} new entries, from list number {}.", list.number);
        Ok(())
    }

    pub(super) fn list(&mut self, env: &mut Env<'_>) -> Yes {
        let ca = self.ca(env, SIGNS_LISTS)?;
        let now = env.now()?;
        let to = self.end(env, 30, now)?;
        let mut settings = records::settings(env.ks, &ca.code)?;
        // Goes up even after a new set-up, which forgets the last one.
        let number = settings.crl_number.saturating_add(1).max(now);
        let issuer = Certificate::read(&self.issuer).ok_or(BROKEN)?;
        self.label = None;
        self.out.clear();
        let (mut n, mut read) = (0, Ok(()));
        x509::write_list(
            &mut Writer(&mut self.out),
            ca.set,
            &issuer,
            (now, to),
            number,
            |w| {
                let mut put = Ok(());
                read = records::each_issued(env.ks, |e| {
                    if e.ca == ca.code && e.revoked != 0 && !e.over(now) {
                        n += 1;
                        put =
                            x509::write_revoked(w, unpadded(&e.serial), e.revoked.into(), e.reason);
                    }
                    put.is_ok()
                });
                put
            },
        )?;
        // A list with one missing would be worse than none.
        read?;
        if self.out.len() > MOST_SIGNED {
            say!(
                env,
                "{n} certificates are revoked, and about 80 fit on a list."
            );
            return Err(No::Full);
        }
        say!(env, "{n} revoked, next list by {}.", day(to));
        let l = question(
            "SIGN REVOCATIONS",
            issuer.subject.short(),
            &until(ca.key, to),
            &line16(format_args!("{n} revoked")),
        );
        sign(
            &mut self.link,
            env,
            ca.key,
            ca.set,
            &l,
            &mut self.out,
            &mut self.pasted,
        )?;
        if !List::read(&self.out).is_some_and(|l| l.from(&issuer)) {
            return Err(BROKEN);
        }
        settings.crl_number = number;
        records::save_settings(env.ks, &settings)?;
        self.label = Some(LIST);
        send(env, LIST, &self.out);
        if settings.crl_url.is_empty() {
            say!(env, "Give it to whoever checks this CA's certificates.");
        } else {
            say!(env, "Put it at {}", settings.crl_url);
        }
        Ok(())
    }
}

/// A serial number in full, typed as hex digits.
fn whole_number(text: &str) -> Option<[u8; 16]> {
    let mut s = [0u8; 16];
    let mut n = 0;
    for c in text.chars().filter(|c| !matches!(c, ':' | ' ')) {
        let d = c.to_digit(16)? as u8;
        let next = s.iter().fold(0u128, |a, &b| a << 8 | u128::from(b));
        s = (next << 4 | u128::from(d)).to_be_bytes();
        n += 1;
    }
    (n % 2 == 0 && (2..=32).contains(&n) && s != [0; 16]).then_some(s)
}

fn show_entry(port: &mut dyn Port, e: &Issued) {
    let end = e.name.iter().position(|b| *b == 0).unwrap_or(16);
    let mut out = Out(port);
    let serial = Hex(unpadded(&e.serial), 0);
    let _ = write!(out, "{serial}  {}", Safe(&e.name[..end]));
    if e.end != NO_END {
        let _ = write!(out, ", to {}", day(e.end.into()));
    }
    if e.revoked != 0 {
        let _ = write!(
            out,
            ", REVOKED {} ({})",
            day(e.revoked.into()),
            reason(e.reason)
        );
    }
    let _ = writeln!(out);
}

fn show_register(env: &mut Env<'_>) -> Yes {
    let mut n = 0;
    let Env { port, ks, .. } = env;
    records::each_issued(*ks, |e| {
        n += 1;
        show_entry(&mut **port, e);
        !port.cancelled()
    })?;
    say!(env, "{n} of {} places used.", records::REGISTER_SIZE);
    Ok(())
}
