//! Two-letter commands on the board's serial port (feature `serial-cli`,
//! docs/SERIAL_CLI.md): a whole certificate authority with nothing but a
//! terminal program on the other end.
//!
//! The command line is a second client of the applets, beside the host on
//! USB, and goes through the same front door (`port::pin_pad`).  So a key
//! needs the same login and the same press as ever, PINs are typed on the
//! box's own keys, and no PIN or plain share ever goes over this port.
//!
//! One of the two has the applets at a time.  A login here takes them from
//! the host, which gets 6985 until `LO`, and neither ever gets the other's
//! login.  Commands that need no login leave the host alone.
//!
//! - `der`, `time`, `x509`: certificates, requests and revocation lists;
//! - `records`: what is kept in the key store;
//! - `term`: lines, questions and pasted blocks;
//! - `paper`: shares on the screen and from the keys;
//! - `ca`, `keys`, `status`: the commands.
//!
//! All of it is host-tested, with a person at the keys and one at the
//! terminal (`tests.rs`), and in the emulator (`stm32u5/tests/test_cli.py`).

mod ca;
mod der;
mod keys;
mod paper;
mod records;
mod status;
mod term;
#[cfg(test)]
mod tests;
pub mod time;
mod x509;

use crate::apdu::dispatcher::Dispatcher;
use crate::port::pin_pad::{self, Desk, Stop};
use crate::port::{panel, screen};
use crate::storage::KeyStore;
use core::fmt;
use core::sync::atomic::Ordering::SeqCst;
use heapless::Vec;
use pico2hsm_core::apdu::{ApduCommand, ResponseBytes};
use pico2hsm_core::op::Applet;
pub use records::Event;
use records::Log;
use term::{say, Input};
use zeroize::Zeroize;

/// The largest certificate, request or list.
pub(crate) const BUF: usize = 8192;
type Buf = Vec<u8, BUF>;

/// Why a command did nothing, or stopped.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum No {
    /// An applet's status word.
    Sw(u16),
    Say(&'static str),
    Store,
    Full,
    Cancelled,
    TimedOut,
    /// The wipe switch is on.
    Armed,
}
type Yes<T = ()> = Result<T, No>;

impl From<der::Full> for No {
    fn from(_: der::Full) -> Self {
        No::Full
    }
}

impl From<Stop> for No {
    fn from(s: Stop) -> Self {
        match s {
            Stop::Armed => No::Armed,
            Stop::Gone => No::Cancelled,
        }
    }
}

impl No {
    /// For the log.
    fn code(self) -> u16 {
        match self {
            No::Sw(sw) => sw,
            No::Say(_) | No::Full => 1,
            No::Store => 0x6581,
            No::Cancelled => pin_pad::SW_CANCELLED,
            No::TimedOut => pin_pad::SW_TIMEOUT,
            No::Armed => 0x6985,
        }
    }
}

/// A status word for people.
fn explain(sw: u16, f: &mut fmt::Formatter<'_>) -> fmt::Result {
    f.write_str(match sw {
        0x6600 => "not approved: nobody pressed APPROVE in time",
        pin_pad::SW_CANCELLED => "cancelled",
        pin_pad::SW_DIFFER => "the two new PINs differ, and nothing has changed",
        pin_pad::SW_TIMEOUT => "nobody typed on the box",
        0x6400 => "the secure chip doesn't answer. No try was used up",
        0x6581 => "the box could not write to its memory",
        0x6982 => "wrong PIN, or not allowed with this login",
        0x6983 | 0x63C0 => "this PIN is blocked: no tries left",
        0x6A84 => "no room left on the box",
        0x6F5F => "the box failed its self-test and refuses everything (ST)",
        0x63C1..=0x63CF => {
            let n = sw & 0xF;
            let tries = if n == 1 { "try" } else { "tries" };
            return write!(f, "wrong PIN, {n} {tries} left");
        }
        _ => return write!(f, "the box refused, with error {sw:04X}"),
    })
}

impl fmt::Display for No {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            No::Sw(sw) => return explain(*sw, f),
            No::Say(text) => text,
            No::Store => "the box could not read or write its memory",
            No::Full => "that is too long for this box",
            No::Cancelled => "cancelled",
            No::TimedOut => "nobody answered",
            No::Armed => "the ZEROISE switch is on",
        })
    }
}

/// The serial port and the clock.
pub trait Port {
    fn take(&mut self) -> Option<u8>;
    /// Waits for room.
    fn put(&mut self, byte: u8);
    /// Ctrl-C has come since [`Port::forgive`].
    fn cancelled(&mut self) -> bool;
    fn forgive(&mut self);
    /// Bytes went missing since the last call.
    fn lost(&mut self) -> bool;
    /// Seconds since 1970; `None`: the clock isn't set.
    fn utc(&self) -> Option<u64>;
    /// `Some(false)`: set, but only until the power goes.
    fn set_utc(&mut self, t: u64) -> Option<bool>;
    /// The host's session has ended since the last call.
    fn host_left(&mut self) -> bool;
}

/// Everything that a command works with.
pub struct Env<'a> {
    pub port: &'a mut dyn Port,
    pub desk: &'a mut dyn Desk,
    pub d: &'a mut Dispatcher,
    pub ks: &'a mut dyn KeyStore,
}

impl Env<'_> {
    fn user(&self) -> bool {
        self.d.sc_hsm.state.pin_verified || self.w72()
    }
    /// The W72's own PIN is verified (DIP switch 7).
    fn w72(&self) -> bool {
        self.d.sc_hsm.state.w72.is_open()
    }
    fn officer(&self) -> bool {
        self.d.sc_hsm.state.so_pin_verified
    }
    fn now(&self) -> Yes<u64> {
        self.port.utc().filter(|t| *t < time::LIMIT).ok_or(No::Say(
            "the clock isn't set, and every date comes from it: set it with CK",
        ))
    }
}

/// A command to the applets, and its answer.
struct Link {
    apdu: Vec<u8, 4096>,
    resp: ResponseBytes,
}

impl Link {
    fn fill(&mut self, head: [u8; 4], data: &[u8]) -> Yes {
        self.apdu.zeroize();
        let mut put = |b: &[u8]| self.apdu.extend_from_slice(b).map_err(|_| No::Full);
        put(&head)?;
        put(&[0])?;
        if !data.is_empty() {
            put(&(data.len() as u16).to_be_bytes())?;
            put(data)?;
        }
        put(&[0, 0])
    }

    /// Run it, through the door that the host's commands take.  `more` gets
    /// the data of an answer in several parts; without it there is one.
    fn run(&mut self, env: &mut Env<'_>, mut more: Option<&mut Buf>) -> Yes {
        loop {
            pin_pad::serve(env.desk, env.d, env.ks, &mut self.apdu, &mut self.resp);
            let (lo, hi) = (self.resp.pop().unwrap_or(0), self.resp.pop().unwrap_or(0));
            let sw = u16::from_be_bytes([hi, lo]);
            if sw != 0x9000 && hi != 0x61 {
                self.resp.zeroize();
                return Err(if env.port.cancelled() {
                    No::Cancelled
                } else if panel::armed() {
                    No::Armed
                } else {
                    No::Sw(sw)
                });
            }
            if let Some(out) = more.as_deref_mut() {
                out.extend_from_slice(&self.resp).map_err(|_| No::Full)?;
            }
            if sw == 0x9000 {
                return Ok(());
            }
            self.fill([0, 0xC0, 0, 0], &[])?;
        }
    }

    fn call(&mut self, env: &mut Env<'_>, head: [u8; 4], data: &[u8]) -> Yes {
        self.fill(head, data)?;
        self.run(env, None)
    }

    /// [`Link::run`], with this on the screen if it waits for a press.
    fn ask(
        &mut self,
        env: &mut Env<'_>,
        text: &screen::Lines,
        head: [u8; 4],
        data: &[u8],
        more: Option<&mut Buf>,
    ) -> Yes {
        self.fill(head, data)?;
        say!(
            env,
            "Look at the box. If it asks, press APPROVE when it is right."
        );
        panel::ask_with(Some(text.clone()));
        let done = self.run(env, more);
        panel::ask_with(None);
        done
    }

    /// The public key of a post-quantum key on this box.
    fn public(&mut self, env: &mut Env<'_>, key: u8, to: &mut Buf) -> Yes {
        to.clear();
        self.fill([0x80, 0x54, 0x60, key], &[])?;
        self.run(env, Some(to))
    }

    /// A command whose PINs are typed on the box.
    fn pins(&mut self, env: &mut Env<'_>, head: [u8; 4], more: &[u8]) -> Yes {
        if env.desk.keys().is_none() {
            return Err(No::Say("this box has no keys to type a PIN on"));
        }
        say!(env, "Type it on the box. It never goes over this cable.");
        let mut data: Vec<u8, 20> = Vec::from_slice(&head).map_err(|_| No::Full)?;
        data.extend_from_slice(more).map_err(|_| No::Full)?;
        self.call(env, [0x80, pin_pad::INS_PIN_PAD, 0, 0], &data)
    }
}

/// Who may run a command.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Needs {
    /// Anyone, without disturbing the host.
    Nothing,
    /// Anyone who has the PINs that it asks for; takes the applets for it.
    Box,
    User,
    Officer,
    Either,
}

struct Command {
    name: &'static str,
    needs: Needs,
    /// It changes or signs something, so the log has it.
    logged: bool,
    help: &'static str,
    run: fn(&mut Cli, &mut Env<'_>) -> Yes,
}

const fn c(
    name: &'static str,
    needs: Needs,
    logged: bool,
    run: fn(&mut Cli, &mut Env<'_>) -> Yes,
    help: &'static str,
) -> Command {
    Command {
        name,
        needs,
        logged,
        help,
        run,
    }
}

use Needs::{Box as Takes, Either, Nothing, Officer, User};
#[rustfmt::skip]
static COMMANDS: [Command; 36] = [
    c("HE", Nothing, false, Cli::help,       "Help: this list"),
    c("ST", Nothing, false, Cli::status,     "Status: serial number, self-tests, clock, PINs, backup key"),
    c("CK", Nothing, false, Cli::clock,      "Clock: show it, or set it: CK 2027-01-31 13:05 (UTC)"),
    c("LG", Nothing, false, Cli::show_log,   "Log: what this box did: LG [how many]"),
    c("SU", Takes,   true,  Cli::set_up,     "Set up a new or wiped box, with both PINs: SU [tries per login]"),
    c("LI", Takes,   true,  Cli::log_in,     "Log in: LI USER or LI OFFICER"),
    c("LO", Nothing, false, Cli::log_out,    "Log out, and let the PC in again"),
    c("CP", Takes,   true,  Cli::change_pin, "Change a PIN: CP USER or CP OFFICER"),
    c("NP", Officer, true,  Cli::new_pin,    "New user PIN, after a blocked or forgotten one"),
    c("LK", Nothing, false, Cli::list_keys,  "List keys and their certificates"),
    c("GK", User,    true,  Cli::make_key,   "Make a key: GK [number] [kind]"),
    c("DK", User,    true,  Cli::delete_key, "Delete a key: DK number"),
    c("KP", Officer, true,  Cli::key_press,  "Whether a key needs the APPROVE press: KP number ON or OFF"),
    c("RC", User,    true,  Cli::root,       "Make a root certificate: RC [key] [name] [days] [CAs below]"),
    c("MR", User,    true,  Cli::request,    "Make a certificate request: MR [key] [name]"),
    c("SR", User,    true,  Cli::sign_ca,    "Sign a sub CA's request: SR [CA key] [days] [CAs below]"),
    c("IS", User,    true,  Cli::issue,      "Issue a server's or user's certificate: IS [CA key] [for] [days]"),
    c("VW", Nothing, false, Cli::view,       "View a certificate: VW key, LAST, ISSUED or PASTE"),
    c("IC", User,    true,  Cli::import_certificate, "Import this box's certificate from its CA"),
    c("XC", Nothing, false, Cli::export_certificate, "Export a certificate: XC key or LAST"),
    c("DC", User,    true,  Cli::delete_certificate, "Delete a stored certificate: DC key"),
    c("RV", User,    true,  Cli::revoke,     "Revoke a certificate: RV [CA key] [serial number or CRL] [reason]"),
    c("RL", User,    true,  Cli::list,       "Sign the revocation list: RL [CA key] [days]"),
    c("SP", Officer, true,  Cli::split,      "Split a new backup key into shares, once per box"),
    c("BK", User,    true,  Cli::back_up,    "Back up one key, encrypted: BK number"),
    c("RS", Officer, true,  Cli::restore,    "Restore the backup key from its shares"),
    c("IK", User,    true,  Cli::import_key, "Import a key from its backup, after RS: IK [number]"),
    c("HL", Nothing, false, Cli::health,     "Health of the key store's copies and the secure chip"),
    c("WS", Nothing, false, Cli::w72_status, "W72, the second signing chip: its state, and its PIN's"),
    c("WP", Officer, true,  Cli::w72_pair,   "W72: tie a new one to this box, once"),
    c("RP", Either,  true,  Cli::repair,     "Repair: check every copy, and mend what differs"),
    c("OD", Officer, true,  Cli::open_degraded, "Open a refused key store, without changing it"),
    c("AS", Officer, true,  Cli::accept,     "Accept an older key store, after OD"),
    c("FS", Takes,   true,  Cli::format,     "Format: start an empty key store"),
    c("FU", Nothing, false, Cli::no_firmware,  "Load firmware: not over this port yet"),
    c("WZ", Nothing, false, Cli::no_wipe,  "Wipe: only with the ZEROISE switch on the box"),
];

/// Without a key on the terminal for this long, a login ends.
const IDLE_MS: u64 = 10 * 60_000;

pub struct Cli {
    input: Input,
    /// A block pasted at the prompt is going by.
    skipping: bool,
    greeted: bool,
    /// The applets are ours, so the host has to wait.
    ours: bool,
    start_over: bool,
    log: Log,
    /// The key and the certificate that the log is told of.
    note: (u8, [u8; 8]),
    link: Link,
    /// What came in last, and the certificate of the CA that signs.
    pasted: Buf,
    issuer: Buf,
    /// What went out last, and the name of its PEM block.
    out: Buf,
    label: Option<&'static str>,
}

impl Cli {
    /// All zeros, which costs no flash: nothing in it may start as something
    /// else.
    pub const fn new() -> Self {
        Cli {
            input: Input::new(),
            skipping: false,
            greeted: false,
            ours: false,
            start_over: false,
            log: Log::new(),
            note: (0, [0; 8]),
            link: Link {
                apdu: Vec::new(),
                resp: Vec::new(),
            },
            pasted: Vec::new(),
            issuer: Vec::new(),
            out: Vec::new(),
            label: None,
        }
    }

    pub fn has_the_box(&self) -> bool {
        self.ours
    }

    /// The applets have to start over, since the last call.
    pub fn start_over(&mut self) -> bool {
        core::mem::take(&mut self.start_over)
    }

    /// Take what has come in, and run the command that it completes.
    /// `true`: there was something.  Then look at [`Cli::start_over`] and, as
    /// after a command of the host's, at [`crate::RELOAD_AFTER_APDU`].
    pub fn poll(&mut self, env: &mut Env<'_>) -> bool {
        let now = env.desk.now_ms();
        if !self.greeted {
            self.greeted = true;
            self.input.last_key = now;
            say!(
                env,
                "\nHSM {} ready. HE lists the commands.",
                status::serial(&mut [0; 16])
            );
            self.prompt(env);
        }
        if env.port.cancelled() {
            env.port.forgive();
            self.input.line.clear();
            self.skipping = false;
            say!(env, "^C");
            self.prompt(env);
        }
        if self.ours && now.saturating_sub(self.input.last_key) > IDLE_MS {
            self.leave(env);
            say!(env, "\nLogged out: nothing typed for 10 minutes.");
            self.prompt(env);
        }
        let mut some = false;
        while let Some(b) = env.port.take() {
            some = true;
            self.input.last_key = now;
            if term::edit(
                env,
                &mut self.input.line,
                b,
                &mut self.input.cr,
                !self.skipping,
            ) {
                self.end_of_line(env);
                break;
            }
        }
        some
    }

    fn end_of_line(&mut self, env: &mut Env<'_>) {
        let lost = env.port.lost();
        if self.input.line.starts_with("-----BEGIN") {
            // Nobody asked for it, or whoever did has given up.
            self.skipping = true;
        }
        if self.skipping {
            if self.input.line.starts_with("-----END") {
                self.skipping = false;
                say!(env, "\nNO: nothing asked for that. Give the command first.");
                self.prompt(env);
            }
            self.input.line.clear();
            return;
        }
        if lost {
            say!(env, "NO: characters were lost. Type it again.");
        } else {
            self.run(env);
        }
        self.input.line.zeroize();
        self.input.last_key = env.desk.now_ms();
        self.prompt(env);
    }

    fn prompt(&self, env: &mut Env<'_>) {
        use core::fmt::Write;
        let who = match (self.ours, env.user(), env.officer()) {
            (true, true, true) => "user+officer",
            (true, true, _) => "user",
            (true, _, true) => "officer",
            _ => "",
        };
        let chip = if self.ours && env.w72() { "W72 " } else { "" };
        let _ = write!(term::Out(env.port), "{chip}{who}> ");
    }

    fn run(&mut self, env: &mut Env<'_>) {
        self.input.args = 0;
        let Some(name) = self.input.argument() else {
            return;
        };
        let Some(c) = COMMANDS.iter().find(|c| name.eq_ignore_ascii_case(c.name)) else {
            say!(env, "NO: unknown command. HE lists them.");
            return;
        };
        if crate::crypto::selftest::failed() && !matches!(c.name, "HE" | "ST") {
            say!(env, "NO: {}", No::Sw(0x6F5F));
            return;
        }
        env.port.forgive();
        self.note = (0, [0; 8]);
        // Moving switch 7 ends a login, also before the next command.
        env.d.sc_hsm.state.follow_switch();
        if c.needs != Nothing && !self.ours {
            env.d.take_over();
            self.ours = true;
        }
        let (u, o) = (env.user(), env.officer());
        let refused = match c.needs {
            User if !u => Some("log in first: LI USER"),
            Officer if !o => Some("log in first: LI OFFICER"),
            Either if !u && !o => Some("log in first: LI USER"),
            _ => None,
        };
        let done = match refused {
            Some(text) => Err(No::Say(text)),
            None => (c.run)(self, env),
        };
        self.link.apdu.zeroize();
        self.link.resp.zeroize();
        if c.logged && refused.is_none() {
            let b = c.name.as_bytes();
            self.record(
                env,
                b'S',
                [b[0], b[1]],
                done.map_or_else(No::code, |()| 0x9000),
            );
        }
        match done {
            Ok(()) => say!(env, "OK"),
            Err(no) => say!(env, "NO: {no}"),
        }
        if crate::RELOAD_AFTER_APDU.load(SeqCst) {
            // The store has changed under the applets: they start over, and
            // whoever had one selected has to do it again.
            self.ours = false;
            self.log.store_changed();
        }
        if self.ours && !env.user() && !env.officer() {
            self.leave(env);
        }
    }

    fn record(&mut self, env: &mut Env<'_>, port: u8, what: [u8; 2], result: u16) {
        let e = Event {
            time: env.port.utc().unwrap_or(0) as u32,
            port,
            what,
            key: self.note.0,
            result,
            print: self.note.1,
        };
        if self.log.append(env.ks, &e).is_err() && port == b'S' {
            say!(env, "Note: the log could not be written.");
        }
    }

    /// The host's command `did` is over, with `result`.  The log gets what
    /// somebody pressed APPROVE for, what changes PINs or keys, and wrong
    /// PINs.
    pub fn host_did(&mut self, env: &mut Env<'_>, did: Did, pressed: bool, result: u16) {
        let wrong_pin = (0x63C0..=0x63CF).contains(&result) && did.with_data;
        if !(pressed || wrong_pin || (did.changes && result == 0x9000)) {
            return;
        }
        self.note = (did.key, [0; 8]);
        self.record(env, did.applet, did.what, result);
        if did.what[0] == INITIALIZE {
            self.log.store_changed();
        }
    }

    /// The key store under the log was wiped or changed.
    pub fn store_changed(&mut self) {
        self.log.store_changed();
    }

    fn leave(&mut self, env: &mut Env<'_>) {
        if core::mem::take(&mut self.ours) {
            env.d.give_back();
            if env.port.host_left() {
                // Nothing may stay selected for the next one.
                self.start_over = true;
            }
        }
    }
}

impl Default for Cli {
    fn default() -> Self {
        Self::new()
    }
}

use crate::protocol::sc_hsm::commands::initialize::INS_INITIALIZE as INITIALIZE;

/// A command of the host's, as the log wants it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Did {
    applet: u8,
    /// INS and P1.
    what: [u8; 2],
    key: u8,
    with_data: bool,
    changes: bool,
}

impl Did {
    /// `None`: nothing to look at.
    pub fn of(applet: Applet, apdu: &[u8]) -> Option<Self> {
        let cmd = ApduCommand::parse(apdu).ok()?;
        // The PINs for the command inside come from the keys.
        let (ins, p1, p2, with_data) = match (cmd.ins, cmd.p1, cmd.data) {
            (pin_pad::INS_PIN_PAD, 0, &[_, ins, p1, p2, ..]) => (ins, p1, p2, true),
            _ => (cmd.ins, cmd.p1, cmd.p2, !cmd.data.is_empty()),
        };
        let hsm = applet == Applet::Hsm;
        let key = match (hsm, ins, p1, cmd.data) {
            // Key pairs, AES keys, signatures, deciphering, wrapping, AES.
            (true, 0x46 | 0x48 | 0x68 | 0x62 | 0x72 | 0x74 | 0x78, ..) => p1,
            // Whether a key needs the press.
            (true, 0x54, 0x65, _) => p2,
            (true, 0xE4, _, &[0xCC, n]) => n,
            (false, 0x47 | 0x87, ..) => p2,
            _ => 0,
        };
        Some(Did {
            applet: match applet {
                Applet::Hsm => b'H',
                Applet::Piv => b'P',
                Applet::Pgp => b'G',
                _ => b'-',
            },
            what: [ins, p1],
            key,
            with_data,
            changes: with_data && matches!(ins, 0x24 | 0x2C)
                || (hsm && matches!(ins, INITIALIZE | 0x46 | 0x48 | 0x74 | 0xE4))
                || (!hsm && ins == 0x47),
        })
    }
}

/// What the screen asks a press for: a question, a name that may come from
/// outside, and two lines more.
fn question(title: &str, name: &[u8], third: &str, fourth: &str) -> screen::Lines {
    let mut l = screen::lines([title, "", third, fourth]);
    for (i, &b) in name.iter().enumerate() {
        if i == screen::COLUMNS - 1 && name.len() > screen::COLUMNS {
            let _ = l[1].push('~');
            break;
        }
        let plain = (b' '..=b'~').contains(&b);
        let _ = l[1].push(if plain { b.into() } else { '?' });
    }
    l
}

/// Text that is put together for one line of the screen.
fn line16(args: fmt::Arguments<'_>) -> screen::Line {
    use core::fmt::Write;
    let mut l = screen::Line::new();
    if l.write_fmt(args).is_err() {
        l.clear();
    }
    l
}
