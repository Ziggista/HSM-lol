//! PINs typed on the box's own keys, so that they never cross USB.
//!
//! This sits in front of the dispatcher.  The host asks for a PIN command
//! without its PIN ([`INS_PIN_PAD`], or the reader's PC_to_RDR_Secure, which
//! [`from_secure`] turns into it); the PIN is typed here, put into the
//! command where the host would have put it, and the command then runs as
//! ever.  So the PINs, their counters and the secure chip's part are the
//! same whichever way a PIN came.
//!
//! Unless the box is set to take them (`80 5C 02 01`), a PIN that comes over
//! USB is refused before anything looks at it, and costs no try.

use super::keypad::{Key, Keys};
use super::screen::{lines, Line, Lines, COLUMNS};
use crate::apdu::dispatcher::Dispatcher;
use crate::protocol::sc_hsm::commands::{
    change_pin::INS_CHANGE_PIN as CHANGE, initialize::INS_INITIALIZE as INITIALIZE,
    puk_auth::INS_PUK_AUTH, reset_retry::INS_RESET_RETRY as RESET, session_pin::INS_SESSION_PIN,
    verify::INS_VERIFY as VERIFY,
};
use crate::protocol::sc_hsm::w72_pin;
use crate::storage::retry_counter::ValueId;
use crate::storage::{KeyStore, StoreState};
use core::fmt::Write;
use core::sync::atomic::{AtomicBool, Ordering::SeqCst};
use heapless::Vec;
use pico2hsm_core::apdu::{
    ApduCommand, ResponseBytes, SW_AUTH_BLOCKED, SW_CONDITIONS_NOT_SATISFIED, SW_INCORRECT_P1P2,
    SW_INS_NOT_SUPPORTED, SW_MEMORY_FAILURE, SW_OK, SW_SECURITY_STATUS, SW_WRONG_DATA,
};
use pico2hsm_core::op::Applet;
use zeroize::Zeroize;

/// `80 5C 00 00 Lc CLA INS P1 P2 [TLVs]`: ask for the PINs of that command,
/// then run it.  `80 5C 01 00`: version of this and [`Source`].
/// `80 5C 02 nn`: change the [`Source`].
/// (5A would be the SmartCard-HSM's session PIN, which OpenSC asks for.)
pub const INS_PIN_PAD: u8 = 0x5C;
const VERSION: u8 = 1;

/// Entry was cancelled; the two new PINs differ (both as in PC/SC part 10).
pub const SW_CANCELLED: u16 = 0x6401;
pub const SW_DIFFER: u16 = 0x6402;
/// Nobody typed.  Part 10 has 6400 for it, but that is the secure chip's
/// silence here (`vault::SW_CHIP`).
pub const SW_TIMEOUT: u16 = 0x6408;

/// Without a key for this long, entry ends.
pub const TIMEOUT_MS: u64 = 60_000;

/// Where PINs may come from.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Source {
    KeysOnly = 0,
    /// Also from the PC, as on a board without keys.
    Pc = 1,
}

/// The keys, unless the counter log plainly says otherwise.
pub fn source(ks: &mut dyn KeyStore) -> Source {
    match ks.retry_counters().map(|l| l.value(ValueId::PinSource)) {
        Some(Ok(Some(1))) => Source::Pc,
        _ => Source::KeysOnly,
    }
}

/// The reader says that it has a PIN pad.  Fixed at start, since the host
/// reads it only once.
static ANNOUNCED: AtomicBool = AtomicBool::new(false);

pub fn announce(ks: &mut dyn KeyStore, keys_fitted: bool) {
    ANNOUNCED.store(keys_fitted && source(ks) == Source::KeysOnly, SeqCst);
}

pub fn announced() -> bool {
    ANNOUNCED.load(SeqCst)
}

// ─── The person's side ───────────────────────────────────────────────────────

/// Why entry has to end at once.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Stop {
    /// The wipe switch is on.
    Armed,
    /// The host's session is over.
    Gone,
}

/// Keys, screen and time.
pub trait Desk {
    /// The keys that look closed ([`super::keypad::scan`]); `None`: this
    /// board has none.
    fn keys(&mut self) -> Option<u32>;
    fn show(&mut self, text: &Lines);
    /// The same, when little has changed since: quick enough to miss no key.
    fn update(&mut self, text: &Lines);
    /// Let these stand for a moment after the command.
    fn say(&mut self, text: &Lines);
    fn now_ms(&self) -> u64;
    /// Until the next look at the keys, 5 ms.
    fn pause(&mut self) -> Result<(), Stop>;
    /// Wait for APPROVE with this on the screen.
    fn approve(&mut self, text: &Lines) -> Result<(), u16>;
}

/// A kind of PIN, as people know it and as its command wants it.
#[derive(Clone, Copy)]
struct Kind {
    name: &'static str,
    min: usize,
    max: usize,
    form: Form,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Form {
    Plain,
    /// Two characters a byte.
    Hex,
    /// Filled up to eight bytes with FF; the second takes digits only.
    Padded,
    PaddedDigits,
}

const fn kind(name: &'static str, min: usize, max: usize, form: Form) -> Kind {
    Kind {
        name,
        min,
        max,
        form,
    }
}
const USER: Kind = kind("USER PIN", 6, 16, Form::Plain);
/// With DIP switch 7 on: the user PIN is the W72's own.
const W72: Kind = kind("W72 PIN", 6, 16, Form::Plain);
const SO: Kind = kind("SO PIN", 16, 16, Form::Hex);
const PIV: Kind = kind("PIV PIN", 6, 8, Form::PaddedDigits);
const PIV_PUK: Kind = kind("PIV PUK", 6, 8, Form::Padded);
const PGP: Kind = kind("PGP PIN", 6, 16, Form::Plain);
const PGP_ADMIN: Kind = kind("PGP ADMIN", 8, 16, Form::Plain);

/// What has been typed.  Wiped on drop.
#[derive(Default)]
struct Typed {
    text: [u8; COLUMNS],
    len: usize,
}

impl Drop for Typed {
    fn drop(&mut self) {
        self.text.zeroize();
        self.len.zeroize();
    }
}

impl Typed {
    fn text(&self) -> &[u8] {
        &self.text[..self.len]
    }

    /// Append it to a command, as `kind` goes there.
    fn put(&self, kind: Kind, to: &mut Vec<u8, 4096>) {
        let digit = |c: &u8| {
            if c.is_ascii_digit() {
                c - b'0'
            } else {
                c - b'A' + 10
            }
        };
        match kind.form {
            Form::Plain => {
                let _ = to.extend_from_slice(self.text());
            }
            Form::Hex => {
                for two in self.text().chunks(2) {
                    let _ = to.push(two.iter().fold(0, |b, c| b << 4 | digit(c)));
                }
            }
            Form::Padded | Form::PaddedDigits => {
                let _ = to.extend_from_slice(self.text());
                for _ in self.len..8 {
                    let _ = to.push(0xFF);
                }
            }
        }
    }

    /// The same with a tag and a length before it.
    fn put_tlv(&self, tag: u8, kind: Kind, to: &mut Vec<u8, 4096>) {
        let _ = to.extend_from_slice(&[tag, 0]);
        let at = to.len();
        self.put(kind, to);
        to[at - 1] = (to.len() - at) as u8;
    }
}

const KEYS_HINT: &str = "ENT=ok BACK=del";

/// One PIN.  `hint` is the third line of the screen.
fn read(desk: &mut dyn Desk, verb: &str, kind: Kind, hint: &str) -> Result<Typed, u16> {
    let mut title = Line::new();
    let _ = write!(title, "{verb} {}", kind.name);
    let mut t = Typed::default();
    line(desk, &title, hint, kind, false, &mut t)?;
    Ok(t)
}

/// A line of hex digits that the person may see, such as a row of a share;
/// `text` is where it starts.  Wiped by the caller.
#[cfg(feature = "serial-cli")]
pub(crate) fn read_shown(
    desk: &mut dyn Desk,
    title: &str,
    hint: &str,
    text: &mut [u8; COLUMNS],
    len: &mut usize,
) -> Result<(), u16> {
    let mut t = Typed {
        text: *text,
        len: *len,
    };
    line(desk, title, hint, SO, true, &mut t)?;
    (*text, *len) = (t.text, t.len);
    Ok(())
}

/// One line of typing into `t`, shown as stars unless `plain`.
fn line(
    desk: &mut dyn Desk,
    title: &str,
    hint: &str,
    kind: Kind,
    plain: bool,
    t: &mut Typed,
) -> Result<(), u16> {
    let mut text = lines([title, "", hint, KEYS_HINT]);
    let fill = |l: &mut Line, t: &Typed| {
        l.zeroize();
        for &c in t.text() {
            let _ = l.push(if plain { c.into() } else { '*' });
        }
    };
    fill(&mut text[1], t);
    desk.show(&text);
    let mut keys = Keys::default();
    let mut end = desk.now_ms() + TIMEOUT_MS;
    let mut seen = false;
    loop {
        if let Err(stop) = desk.pause() {
            // Nothing to say: the screen has something else to show.
            return Err(match stop {
                Stop::Armed => SW_CONDITIONS_NOT_SATISFIED,
                Stop::Gone => SW_CANCELLED,
            });
        }
        let down = desk.keys().unwrap_or(0);
        seen |= down != 0;
        let Some(key) = keys.step(down) else {
            if desk.now_ms() < end {
                continue;
            }
            // Not one key: they may be switched off.
            desk.say(&if seen {
                lines(["TIMED OUT", "No try used up", "", ""])
            } else {
                lines(["NO KEY PRESSED", "Check DIP 1-3", "", ""])
            });
            return Err(SW_TIMEOUT);
        };
        end = desk.now_ms() + TIMEOUT_MS;
        let mut note = hint;
        match key {
            Key::Char(c) if kind.form == Form::PaddedDigits && !c.is_ascii_digit() => {
                note = "Digits only";
            }
            Key::Char(c) if t.len < kind.max => {
                t.text[t.len] = c;
                t.len += 1;
            }
            Key::Char(_) => note = "No more fit",
            Key::Back if t.len == 0 => {
                desk.say(&lines(["CANCELLED", "No try used up", "", ""]));
                return Err(SW_CANCELLED);
            }
            Key::Back => {
                t.len -= 1;
                t.text[t.len] = 0;
            }
            Key::Enter if t.len >= kind.min => {
                text[1].zeroize();
                return Ok(());
            }
            Key::Enter => note = "Too short",
            Key::Up | Key::Down => {}
        }
        fill(&mut text[1], t);
        text[2].clear();
        let _ = text[2].push_str(note);
        desk.update(&text);
    }
}

/// A new PIN, twice.
fn read_new(desk: &mut dyn Desk, kind: Kind) -> Result<Typed, u16> {
    let mut hint = Line::new();
    let _ = if kind.min == kind.max {
        write!(hint, "{} characters", kind.max)
    } else {
        write!(hint, "{} to {} long", kind.min, kind.max)
    };
    let first = read(desk, "NEW", kind, &hint)?;
    let second = read(desk, "REPEAT", kind, "The same again")?;
    if first.text() != second.text() {
        desk.say(&lines(["PINs DIFFER", "Nothing changed", "", ""]));
        return Err(SW_DIFFER);
    }
    Ok(second)
}

// ─── The host's side ─────────────────────────────────────────────────────────

/// A PIN that this command would carry over USB.
fn carries_pin(applet: Applet, cmd: &ApduCommand<'_>) -> bool {
    match cmd.ins {
        // Without data they only ask for the tries left, end a login, or
        // reset a count.
        VERIFY | CHANGE | RESET => !cmd.data.is_empty(),
        // The session PIN is a PIN that the box tells the host.
        INITIALIZE | INS_SESSION_PIN | INS_PUK_AUTH => applet == Applet::Hsm,
        _ => false,
    }
}

/// What to do with a command.
enum Next {
    /// Run it as it is.
    Run,
    /// It has its PINs now.  Run it, and say this if it works.
    Typed(&'static str),
    /// `out` has the answer.
    Answered,
}

/// Run one command: [`Dispatcher::dispatch_into`] with this in front.
/// `apdu` is wiped by the caller.
pub fn serve(
    desk: &mut dyn Desk,
    d: &mut Dispatcher,
    ks: &mut dyn KeyStore,
    apdu: &mut Vec<u8, 4096>,
    out: &mut ResponseBytes,
) {
    let next = before(desk, d, ks, apdu, out).unwrap_or_else(|sw| {
        answer(out, &[], sw);
        Next::Answered
    });
    match next {
        Next::Answered => return,
        Next::Typed(_) => desk.show(&lines(["CHECKING ...", "", "", ""])),
        Next::Run => {}
    }
    if d.display_begin(apdu) {
        crate::display_snapshot::publish(&d.display_snapshot());
    }
    d.dispatch_into(apdu, ks, out);
    d.display_end(out, ks);
    if let Next::Typed(done) = next {
        desk.say(&outcome(status(out), done));
    }
}

fn status(out: &[u8]) -> u16 {
    match out {
        [.., a, b] => u16::from_be_bytes([*a, *b]),
        _ => 0,
    }
}

fn answer(out: &mut ResponseBytes, data: &[u8], sw: u16) {
    out.clear();
    let _ = out.extend_from_slice(data);
    let _ = out.extend_from_slice(&sw.to_be_bytes());
}

fn tries_line(n: u16) -> Line {
    let mut l = Line::new();
    let _ = write!(l, "{n} {} left", if n == 1 { "try" } else { "tries" });
    l
}

/// What the person is told.  A chip that says nothing is never a wrong PIN.
fn outcome(sw: u16, done: &str) -> Lines {
    match sw {
        SW_OK => lines([done, "", "", ""]),
        0x63C1..=0x63CF => lines(["WRONG PIN", &tries_line(sw & 0xF), "", ""]),
        0x63C0 | SW_AUTH_BLOCKED => lines(["PIN BLOCKED", "No tries left", "", ""]),
        crate::secure_chip::vault::SW_CHIP => lines(["CHIP NO ANSWER", "No try used up", "", ""]),
        SW_SECURITY_STATUS => lines(["REFUSED", "Wrong PIN or", "none is set", ""]),
        _ => {
            let mut l = lines(["NOT DONE", "", "", ""]);
            let _ = write!(l[1], "Error {sw:04X}");
            l
        }
    }
}

fn before(
    desk: &mut dyn Desk,
    d: &mut Dispatcher,
    ks: &mut dyn KeyStore,
    apdu: &mut Vec<u8, 4096>,
    out: &mut ResponseBytes,
) -> Result<Next, u16> {
    // A failed self-test, a broken command: the dispatcher has the answers.
    if crate::crypto::selftest::failed() || desk.keys().is_none() {
        return Ok(Next::Run);
    }
    let Ok(cmd) = ApduCommand::parse(apdu) else {
        return Ok(Next::Run);
    };
    let applet = d.display_applet();
    if cmd.ins != INS_PIN_PAD {
        return if carries_pin(applet, &cmd) && source(ks) == Source::KeysOnly {
            Err(SW_CONDITIONS_NOT_SATISFIED)
        } else {
            Ok(Next::Run)
        };
    }
    match (cmd.cla, cmd.p1, cmd.p2) {
        (0x80, 0, 0) => {}
        (0x80, 1, 0) => {
            answer(out, &[VERSION, source(ks) as u8], SW_OK);
            return Ok(Next::Answered);
        }
        (0x80, 2, 0) => return set_source(desk, d, ks, Source::KeysOnly, out),
        (0x80, 2, 1) => return set_source(desk, d, ks, Source::Pc, out),
        _ => return Err(SW_INCORRECT_P1P2),
    }
    let &[cla, ins, p1, p2, ref extra @ ..] = cmd.data else {
        return Err(SW_WRONG_DATA);
    };
    let (head, extra) = (
        [cla, ins, p1, p2],
        Vec::from_slice(extra).map_err(|_| SW_WRONG_DATA)?,
    );
    type_pins(desk, d, ks, applet, head, &extra, apdu, out).map(Next::Typed)
}

/// Before the first set-up a press is enough; after it, only the security
/// officer changes this, also with a press.
fn set_source(
    desk: &mut dyn Desk,
    d: &mut Dispatcher,
    ks: &mut dyn KeyStore,
    to: Source,
    out: &mut ResponseBytes,
) -> Result<Next, u16> {
    let sc = &d.sc_hsm.state;
    if sc.so_pin_hash.is_some() && !sc.so_pin_verified {
        return Err(SW_SECURITY_STATUS);
    }
    // "No SO-PIN" has to come from a store that could have told of one.
    let up = |r: crate::storage::StoreReport| r.state == StoreState::Up;
    if sc.so_pin_hash.is_none() && ks.store_report().is_some_and(|r| !up(r)) {
        return Err(SW_CONDITIONS_NOT_SATISFIED);
    }
    if source(ks) != to {
        desk.approve(&lines(match to {
            Source::Pc => [
                "PRESS APPROVE TO",
                "LET THE PC SEND",
                "PINs. A bad PC",
                "can read them",
            ],
            Source::KeysOnly => ["PRESS APPROVE TO", "take PINs only", "from these keys", ""],
        }))?;
        ks.retry_counters()
            .ok_or(SW_MEMORY_FAILURE)?
            .put_value(ValueId::PinSource, to as u64)
            .map_err(|_| SW_MEMORY_FAILURE)?;
    }
    answer(out, &[], SW_OK);
    Ok(Next::Answered)
}

/// The tries left, as the applet itself reports them.
fn tries(
    desk: &mut dyn Desk,
    d: &mut Dispatcher,
    ks: &mut dyn KeyStore,
    p2: u8,
    out: &mut ResponseBytes,
) -> Result<Line, u16> {
    d.dispatch_into(&[0, VERIFY, 0, p2], ks, out);
    match status(out) {
        SW_AUTH_BLOCKED | 0x63C0 => {
            desk.say(&outcome(SW_AUTH_BLOCKED, ""));
            Err(SW_AUTH_BLOCKED)
        }
        sw @ 0x63C1..=0x63CF => Ok(tries_line(sw & 0xF)),
        _ => Ok(Line::new()),
    }
}

/// Ask for every PIN that the command `head` needs and build it in `apdu`.
#[allow(clippy::too_many_arguments)]
#[inline(never)]
fn type_pins(
    desk: &mut dyn Desk,
    d: &mut Dispatcher,
    ks: &mut dyn KeyStore,
    applet: Applet,
    head: [u8; 4],
    extra: &Vec<u8, 16>,
    apdu: &mut Vec<u8, 4096>,
    out: &mut ResponseBytes,
) -> Result<&'static str, u16> {
    let [cla, ins, _, p2] = head;
    let for_w72 = w72_pin::switch();
    let kind = match (applet, p2) {
        _ if cla != 0 && cla != 0x80 => return Err(SW_WRONG_DATA),
        (Applet::Hsm, 0) if ins == INITIALIZE => USER,
        _ if !extra.is_empty() => return Err(SW_WRONG_DATA),
        (Applet::Hsm, 0x81) if for_w72 => W72,
        (Applet::Hsm, 0x81) => USER,
        (Applet::Hsm, 0x88) if ins != RESET => SO,
        (Applet::Piv, 0x80) => PIV,
        (Applet::Piv, 0x81) if ins == CHANGE => PIV_PUK,
        (Applet::Pgp, 0x81) => PGP,
        (Applet::Pgp, 0x82) if ins == VERIFY => PGP,
        (Applet::Pgp, 0x83) if ins != RESET => PGP_ADMIN,
        (Applet::None, _) => return Err(SW_INS_NOT_SUPPORTED),
        _ => return Err(SW_INCORRECT_P1P2),
    };
    let hint = match (ins, kind.name == PIV_PUK.name) {
        (VERIFY | CHANGE, false) => tries(desk, d, ks, p2, out)?,
        _ => Line::new(),
    };
    let officer = match (ins, applet) {
        // Not after three PINs have been typed.
        (RESET, Applet::Pgp) => {
            d.dispatch_into(&[0, VERIFY, 0, 0x83], ks, out);
            status(out) == SW_OK
        }
        (RESET, Applet::Hsm) => d.sc_hsm.state.so_pin_verified,
        _ => true,
    };
    if !officer {
        return Err(SW_SECURITY_STATUS);
    }
    if for_w72 && kind.name == W72.name && ins != RESET && !d.sc_hsm.state.w72.set {
        desk.say(&lines([
            "NO W72 PIN YET",
            "The officer sets",
            "it. Or turn",
            "switch 7 off",
        ]));
        return Err(SW_SECURITY_STATUS);
    }
    let mut start = |ins: u8, p1: u8| {
        // The PINs take the place of the host's command.
        apdu.zeroize();
        let _ = apdu.extend_from_slice(&[cla, ins, p1, p2, 0]);
    };
    let done = match ins {
        VERIFY => {
            let pin = read(desk, "ENTER", kind, &hint)?;
            start(VERIFY, 0);
            pin.put(kind, apdu);
            "PIN OK"
        }
        CHANGE => {
            let old = read(desk, "OLD", kind, &hint)?;
            let new = read_new(desk, kind)?;
            if applet == Applet::Hsm {
                // Its other form can't say where the old one ends.
                start(CHANGE, 1);
                old.put_tlv(0x80, kind, apdu);
                new.put_tlv(0x81, kind, apdu);
            } else {
                start(CHANGE, 0);
                old.put(kind, apdu);
                new.put(kind, apdu);
            }
            "PIN CHANGED"
        }
        RESET if applet == Applet::Piv => {
            let puk = read(desk, "ENTER", PIV_PUK, "for a new PIN")?;
            let new = read_new(desk, kind)?;
            start(RESET, 0);
            puk.put(PIV_PUK, apdu);
            new.put(kind, apdu);
            "PIN CHANGED"
        }
        RESET => {
            let new = read_new(desk, kind)?;
            start(RESET, 2);
            new.put(kind, apdu);
            "PIN CHANGED"
        }
        INITIALIZE if applet == Applet::Hsm => {
            if !settings_only(extra) {
                return Err(SW_WRONG_DATA);
            }
            let so = if d.sc_hsm.state.so_pin_hash.is_some() {
                tries(desk, d, ks, 0x88, out)?;
                read(desk, "ENTER", SO, "WIPES ALL KEYS")?
            } else {
                read_new(desk, SO)?
            };
            let user = read_new(desk, USER)?;
            start(INITIALIZE, 0);
            let _ = apdu.extend_from_slice(extra);
            so.put_tlv(0x82, SO, apdu);
            user.put_tlv(0x81, USER, apdu);
            "SET UP"
        }
        _ => return Err(SW_INS_NOT_SUPPORTED),
    };
    apdu[4] = (apdu.len() - 5) as u8;
    // Or this PIN would cost the other one a try.
    if w72_pin::switch() != for_w72 {
        apdu.zeroize();
        desk.say(&lines(["SWITCH 7 MOVED", "No try used up", "", ""]));
        return Err(SW_CANCELLED);
    }
    Ok(done)
}

/// INITIALIZE's options, PIN tries and DKEK shares, and nothing else: no PIN
/// from the PC, and nothing that hides one.
fn settings_only(mut tlvs: &[u8]) -> bool {
    while let [tag, len, rest @ ..] = tlvs {
        let len = usize::from(*len);
        if !matches!((tag, len), (0x80, 2) | (0x91 | 0x92, 1)) || rest.len() < len {
            return false;
        }
        tlvs = &rest[len..];
    }
    tlvs.is_empty()
}

// ─── The reader's own way of asking ──────────────────────────────────────────

/// The data of a PC_to_RDR_Secure (CCID 1.1 §6.1.11) as an [`INS_PIN_PAD`]
/// command.  How the host would lay the PIN out is not needed: the box knows
/// that for each command.  `None`: not a request for a PIN.
pub fn from_secure(data: &[u8]) -> Option<[u8; 9]> {
    let head = match data.first()? {
        0 => data.get(15..19)?,
        1 => {
            // One to three message numbers come before the last 3 bytes.
            // libccid sends two of them when it announces one.
            let more = match data.get(11)? {
                0 => 0,
                1 | 2 => 1,
                _ => 2,
            };
            let at = |more: usize| data.get(18 + more..22 + more);
            let fits = |h: &&[u8]| matches!(h[1], CHANGE | RESET) && h[0] & 0x7F == 0;
            at(more)
                .filter(fits)
                .or_else(|| (0..3).filter_map(at).find(fits))?
        }
        _ => return None,
    };
    let mut out = [0x80, INS_PIN_PAD, 0, 0, 4, 0, 0, 0, 0];
    out[5..].copy_from_slice(head);
    Some(out)
}

/// The answer to that, for the reader's protocol.  `Err`: bError, for which
/// the host's driver makes up a status word of its own.
pub fn to_secure(sw: u16) -> Result<u16, u8> {
    match sw {
        SW_CANCELLED => Err(0xEF),
        SW_TIMEOUT => Err(0xF0),
        // The driver gives a time-out as 6400, so a silent secure chip has
        // to be something else.
        crate::secure_chip::vault::SW_CHIP => Ok(0x6F00),
        sw => Ok(sw),
    }
}

#[cfg(all(test, feature = "secure-chip", feature = "mldsa"))]
#[path = "pin_pad_tests.rs"]
mod tests;
