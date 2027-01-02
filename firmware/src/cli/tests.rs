//! The command line with somebody at the terminal and somebody at the box.
extern crate std;

use super::*;
use crate::port::keypad::{key, scan, wiring::Wiring, Key};
use crate::port::screen::Lines;
use crate::presence::mock;
use crate::protocol::sc_hsm::policy_tests::BlobStore;
use std::boxed::Box;
use std::collections::VecDeque;
use std::format;
use std::string::{String, ToString};
use std::vec::Vec as StdVec;

const USER_PIN: &str = "64A21F";
const SO_PIN: &str = "57621880ABCDEF01";
/// 2027-03-01 12:00:00 UTC.
const NOW: u64 = 1_803_902_400;

/// The terminal.
#[derive(Default)]
struct Terminal {
    typed: VecDeque<u8>,
    seen: String,
    cancelled: bool,
    lost: bool,
    clock: Option<u64>,
    host_left: bool,
}

impl Port for Terminal {
    fn take(&mut self) -> Option<u8> {
        let b = self.typed.pop_front()?;
        if b == 3 {
            self.cancelled = true;
            self.typed.clear();
            return None;
        }
        Some(b)
    }
    fn put(&mut self, byte: u8) {
        self.seen.push(byte.into());
    }
    fn cancelled(&mut self) -> bool {
        self.cancelled
    }
    fn forgive(&mut self) {
        self.cancelled = false;
    }
    fn lost(&mut self) -> bool {
        core::mem::take(&mut self.lost)
    }
    fn utc(&self) -> Option<u64> {
        self.clock
    }
    fn set_utc(&mut self, t: u64) -> Option<bool> {
        self.clock = Some(t);
        Some(true)
    }
    fn host_left(&mut self) -> bool {
        core::mem::take(&mut self.host_left)
    }
}

/// Whoever stands at the box: types `todo` when the screen asks, `$` is
/// ENTER, `<` BACK, `v` DOWN.
#[derive(Default)]
struct Person {
    wires: Wiring,
    todo: VecDeque<char>,
    ms: u64,
    refuses: bool,
    armed: bool,
    screens: StdVec<String>,
    /// Turns DIP switch 7 on before the first key.
    moves: bool,
}

impl Desk for Person {
    fn keys(&mut self) -> Option<u32> {
        Some(scan(&mut self.wires))
    }
    fn show(&mut self, l: &Lines) {
        self.screens.push(l.join("|"));
        self.ms = self.ms.next_multiple_of(60) + 55;
    }
    fn update(&mut self, l: &Lines) {
        self.screens.push(l.join("|"));
    }
    fn say(&mut self, l: &Lines) {
        self.screens.push(l.join("|"));
    }
    fn now_ms(&self) -> u64 {
        self.ms
    }
    fn pause(&mut self) -> Result<(), Stop> {
        self.ms += 5;
        if self.armed {
            return Err(Stop::Armed);
        }
        match self.ms % 60 {
            30 => {
                if core::mem::take(&mut self.moves) {
                    crate::protocol::sc_hsm::w72_pin::tests::SWITCH.with(|s| s.set(true));
                }
                self.wires.closed = self.todo.pop_front().map_or(0, |c| {
                    let is = |k| match c {
                        '<' => k == Key::Back,
                        '$' => k == Key::Enter,
                        'v' => k == Key::Down,
                        c => k == Key::Char(c as u8),
                    };
                    1 << (0..20)
                        .find(|&i| key(i).is_some_and(is))
                        .expect("no such key")
                });
            }
            0 => self.wires.closed = 0,
            _ => {}
        }
        Ok(())
    }
    fn approve(&mut self, l: &Lines) -> Result<(), u16> {
        self.screens.push(l.join("|"));
        if self.refuses {
            Err(0x6600)
        } else {
            Ok(())
        }
    }
}

struct Rig {
    cli: Box<Cli>,
    d: Box<Dispatcher>,
    ks: BlobStore,
    t: Terminal,
    p: Person,
}

impl Rig {
    fn blank() -> Self {
        let mut r = Rig {
            cli: Box::new(Cli::new()),
            d: crate::secure_chip::vault_tests::Device::blank(),
            ks: BlobStore::new(),
            t: Terminal {
                clock: Some(NOW),
                ..Default::default()
            },
            p: Person::default(),
        };
        r.poll();
        r
    }

    fn new() -> Self {
        let mut r = Self::blank();
        r.at_box(&[SO_PIN, SO_PIN, USER_PIN, USER_PIN]).ok("SU");
        r
    }

    fn user() -> Self {
        let mut r = Self::new();
        r.at_box(&[USER_PIN]).ok("LI USER");
        r
    }

    fn with<R>(&mut self, f: impl FnOnce(&mut Cli, &mut Env<'_>) -> R) -> R {
        let mut env = Env {
            port: &mut self.t,
            desk: &mut self.p,
            d: &mut self.d,
            ks: &mut self.ks,
        };
        f(&mut self.cli, &mut env)
    }

    fn poll(&mut self) {
        while self.with(|c, e| c.poll(e)) {
            if self.cli.start_over() {
                self.d.reset_in_place();
                self.d.load_keys_from_store(&mut self.ks);
            }
        }
    }

    /// Lines for the box's keys.
    fn at_box(&mut self, lines: &[&str]) -> &mut Self {
        for l in lines {
            self.p.todo.extend(l.chars());
            self.p.todo.push_back('$');
        }
        self
    }

    /// Type this, and give what comes back.
    fn say(&mut self, text: &str) -> String {
        self.t.seen.clear();
        self.p.screens.clear();
        mock::SAID.with(|s| s.borrow_mut().clear());
        self.t.typed.extend(text.bytes());
        self.t.typed.push_back(b'\r');
        self.poll();
        let out = self.t.seen.clone();
        assert!(out.trim_end().ends_with('>'), "no prompt: {out}");
        assert!(
            !out.contains(USER_PIN) && !out.contains(SO_PIN),
            "a PIN on the cable: {out}"
        );
        assert!(
            self.p.todo.is_empty(),
            "nobody asked for {:?}\n{out}",
            self.p.todo
        );
        out
    }

    #[track_caller]
    fn ok(&mut self, text: &str) -> String {
        let out = self.say(text);
        assert!(out.contains("\r\nOK\r\n"), "{text}: {out}");
        assert!(!out.contains("\r\nNO: "), "{text}: {out}");
        out
    }

    #[track_caller]
    fn no(&mut self, text: &str, why: &str) -> String {
        let out = self.say(text);
        let line = out.lines().find(|l| l.starts_with("NO: ")).unwrap_or("");
        assert!(line.contains(why), "{text}: {out}");
        assert!(!out.contains("\r\nOK\r\n"), "{text}: {out}");
        out
    }

    fn host(&mut self, apdu: &[u8]) -> (u16, StdVec<u8>) {
        let mut a = Vec::from_slice(apdu).unwrap();
        let mut out = ResponseBytes::new();
        pin_pad::serve(&mut self.p, &mut self.d, &mut self.ks, &mut a, &mut out);
        let (data, sw) = out.split_at(out.len() - 2);
        (u16::from_be_bytes([sw[0], sw[1]]), data.to_vec())
    }

    /// What a press was asked for.
    fn asked(&self) -> String {
        let said = mock::SAID.with(|s| s.borrow().join("\n"));
        said + "\n" + &self.p.screens.join("\n")
    }
}

/// The PEM block in some output, as it goes back in.
fn block(out: &str, label: &str) -> String {
    let (a, b) = (
        format!("-----BEGIN {label}-----"),
        format!("-----END {label}-----"),
    );
    let i = out.find(&a).expect("no block");
    let j = out[i..].find(&b).expect("no end") + i + b.len();
    out[i..j].replace('\n', "")
}

const ROOT: &str = "RC 1 \"CN=Lab root,O=Home\" 3650 1\rhttp://pki.lab/root.crl\rNONE";

#[test]
fn a_new_box_is_set_up_and_logged_in_without_a_pin_on_the_cable() {
    let mut r = Rig::blank();
    assert!(r.t.seen.contains("ready. HE lists the commands.\r\n> "));
    let out = r.at_box(&[SO_PIN, SO_PIN, USER_PIN, USER_PIN]).ok("su");
    assert!(out.contains("Type it on the box"));
    r.no("GK", "LI USER");
    r.no("KP 1 OFF", "LI OFFICER");
    let out = r
        .at_box(&["AAAAAA"])
        .no("LI USER", "wrong PIN, 9 tries left");
    assert!(out.ends_with("\r\n> "));
    let out = r.at_box(&[USER_PIN]).ok("LI USER");
    assert!(out.ends_with("user> "));
    let out = r.at_box(&[SO_PIN]).ok("LI OFF");
    assert!(out.ends_with("user+officer> "));
    assert!(r.ok("ST").contains("set, 10 tries left"));
    assert!(r.ok("LO").ends_with("\r\n> "));
    r.no("QQ", "unknown command");
    r.at_box(&[USER_PIN, "77777777", "77777777"]).ok("CP USER");
    r.at_box(&["77777777"]).ok("LI USER");
}

#[test]
fn every_command_is_in_the_help_once() {
    let mut r = Rig::blank();
    let out = r.ok("HE");
    for (i, c) in COMMANDS.iter().enumerate() {
        assert_eq!(out.matches(&format!("\r\n{}  ", c.name)).count(), 1);
        assert!(COMMANDS[..i].iter().all(|d| d.name != c.name));
    }
    assert!(out.lines().all(|l| l.len() < 80), "{out}");
}

#[test]
fn a_new_user_pin_after_a_blocked_one() {
    let mut r = Rig::blank();
    r.at_box(&[SO_PIN, SO_PIN, USER_PIN, USER_PIN]).ok("SU 2");
    r.at_box(&["111111"]).no("LI USER", "1 try left");
    r.at_box(&["111111"]).no("LI USER", "");
    r.no("LI USER", "blocked");
    r.at_box(&[SO_PIN]).ok("LI OFFICER");
    r.at_box(&["222222", "222222"]).ok("NP");
    r.at_box(&["222222"]).ok("LI USER");
}

#[test]
fn the_host_and_the_serial_port_never_share_a_login() {
    let mut r = Rig::new();
    let aid = crate::protocol::sc_hsm::SC_HSM_AID;
    let select = [&[0, 0xA4, 4, 0, aid.len() as u8], aid].concat();
    assert_eq!(r.host(&select).0, 0x9000);
    let login = [0x80, 0x5C, 0, 0, 4, 0, 0x20, 0, 0x81];
    r.at_box(&[USER_PIN]);
    assert_eq!(r.host(&login).0, 0x9000);
    // Logged in over USB, which is no login here.
    for c in ["ST", "LK", "HE", "HL", "LG", "CK"] {
        assert!(r.ok(c).ends_with("\r\n> "), "{c}");
        assert!(!r.cli.has_the_box());
    }
    r.no("CK 2027-04-01 10:00", "LI OFFICER");
    assert!(r.d.sc_hsm.state.pin_verified, "and they left it alone");
    r.no("GK 1 ML-DSA-87", "LI USER");
    assert!(!r.cli.has_the_box());
    assert!(
        !r.d.sc_hsm.state.pin_verified,
        "taking the applets ended it"
    );
    // SC-HSM is still what the host has selected.
    assert_eq!(r.host(&[0, 0x20, 0, 0x81]).0, 0x63CA);

    r.at_box(&[USER_PIN]).ok("LI USER");
    assert!(r.cli.has_the_box());
    r.ok("LO");
    assert!(!r.cli.has_the_box() && !r.d.sc_hsm.state.pin_verified);

    // Forgotten logins end by themselves.
    r.at_box(&[USER_PIN]).ok("LI USER");
    r.p.ms += IDLE_MS + 1;
    r.t.seen.clear();
    r.poll();
    assert!(r.t.seen.contains("Logged out"));
    assert!(!r.cli.has_the_box() && !r.d.sc_hsm.state.pin_verified);

    // The PC was unplugged meanwhile: nothing stays selected.
    r.at_box(&[USER_PIN]).ok("LI USER");
    r.t.host_left = true;
    r.ok("LO");
    assert_ne!(r.host(&[0, 0x20, 0, 0x81]).0, 0x63CA);
}

#[test]
fn a_ca_from_the_root_to_a_revoked_server() {
    let mut r = Rig::user();
    r.ok("GK 1 ML-DSA-87");
    r.ok("GK 2 ML-DSA-87");
    r.ok("GK 3 ML-DSA-65");
    r.ok("GK 4 ML-KEM-1024");
    r.no("GK 4 ML-DSA-87", "taken");
    let out = r.ok(ROOT);
    let root = block(&out, "CERTIFICATE");
    assert!(
        r.asked()
            .contains("MAKE ROOT CA?|Lab root|K1 to 2037-02-26|"),
        "{}",
        r.asked()
    );
    assert!(out.contains("1 levels of CAs below it"));
    assert_eq!(block(&r.ok("XC LAST"), "CERTIFICATE"), root);
    assert_eq!(block(&r.ok("XC 1"), "CERTIFICATE"), root);

    // A sub CA on the same box, for the length of this test.
    let request = block(
        &r.ok("MR 2 \"CN=Lab issuing CA,O=Home\""),
        "CERTIFICATE REQUEST",
    );
    let out = r.ok(&format!("SR 1 1825 0\r{request}"));
    assert!(
        r.asked()
            .contains("APPROVE SUB CA?|Lab issuing CA|K1 to 2032-02-28|"),
        "{}",
        r.asked()
    );
    assert!(out.contains("no CAs below it"));
    let sub = block(&out, "CERTIFICATE");
    r.no(&format!("SR 1 1825 1\r{request}"), "doesn't fit");
    let out = r.ok(&format!(
        "IC\r{sub}\rhttp://pki.lab/sub.crl\rhttp://pki.lab/sub.cer"
    ));
    assert!(out.contains("stored with key 2"));
    r.no("SR 2", "may not have other CAs");

    // A server.
    let request = block(&r.ok("MR 3 www.lab"), "CERTIFICATE REQUEST");
    let out = r.ok(&format!("IS 2 SERVER 90\r{request}\rwww.lab,10.0.0.5"));
    assert!(
        r.asked()
            .contains("APPROVE CERT?|www.lab|K2 to 2027-05-30|"),
        "{}",
        r.asked()
    );
    for line in ["DNS www.lab", "IP 10.0.0.5", "for       SERVER"] {
        assert!(out.contains(line), "{line}: {out}");
    }
    let server = block(&out, "CERTIFICATE");
    let out = r.ok(&format!("VW PASTE\r{server}"));
    let serial = out
        .lines()
        .find_map(|l| l.trim().strip_prefix("serial    "))
        .unwrap()
        .to_string();
    assert!(r
        .ok("VW ISSUED")
        .contains(&format!("{serial}  www.lab, to 2027-05-30\r\n")));

    // Revoked, by the start of its number.
    assert!(r.ok("RL 2 30").contains("0 revoked"));
    r.no(&format!("RV 2 {} no", "F".repeat(32)), "cancelled");
    r.no("RV 2 F", "none like that");
    r.no(&format!("RV 1 {}", &serial[..9]), "none like that");
    r.ok(&format!("RV 2 {} KEY REVOKE", &serial[..9].to_lowercase()));
    r.no(&format!("RV 2 {serial}"), "already");
    assert!(r.ok("VW ISSUED").contains("REVOKED 2027-03-01 (KEY)"));
    let out = r.ok("RL 2 30");
    assert!(r
        .asked()
        .contains("SIGN REVOCATIONS|Lab issuing CA|K2 to 2027-03-31|1 revoked"));
    assert!(out.contains("Put it at http://pki.lab/sub.crl"));
    let list = block(&out, "X509 CRL");
    assert!(r
        .ok("VW LAST")
        .contains(&format!("{serial}  2027-03-01  KEY")));

    // Sixty days after its end it is off the list.
    r.t.clock = Some(NOW + 151 * 86_400);
    assert!(r.ok("RL 2 30").contains("0 revoked"));
    r.t.clock = Some(NOW);

    // The register comes back from a list, after a new set-up.
    r.no(&format!("RV 1 CRL\r{list}"), "this CA signed");
    for page in 0..3 {
        let _ =
            r.ks.erase_key(pico2hsm_core::key::KeyId(0x0011_0200 | page));
    }
    assert!(r.ok(&format!("RV 2 CRL\r{list}")).contains("1 new entries"));
    assert!(r.ok(&format!("RV 2 CRL\r{list}")).contains("0 new entries"));
    assert!(r.ok("RL 2 30").contains("1 revoked"));

    let keys = r.ok("LK");
    assert!(
        keys.contains("root CA CN=Lab root, O=Home, to 2037-02-26"),
        "{keys}"
    );
    assert!(keys.contains("sub CA CN=Lab issuing CA, O=Home"), "{keys}");

    // Not pressed: nothing is made.
    r.ok("VW LAST");
    mock::unattended(|| r.no(&format!("IS 2 USER 90\r{request}"), "not approved"));
    r.no("VW LAST", "has gone out");
    assert!(r.ok("VW ISSUED").starts_with("VW ISSUED\r\n"));

    r.ok("DC 2 DELETE");
    r.no("XC 2", "no certificate");
    r.no("DK 1 yes", "cancelled");
    r.ok("DK 1 DELETE");
    r.no("XC 1", "no certificate");
    assert!(!r.ok("LK").contains("Lab root"));
}

#[test]
fn a_ca_refuses_what_it_should() {
    let mut r = Rig::user();
    for k in 1..=3 {
        r.ok(&format!("GK {k} ML-DSA-87"));
    }
    r.no("RL 1", "no certificate yet");
    r.t.clock = None;
    r.no("RC 1 Lab", "clock isn't set");
    r.t.clock = Some(NOW);
    r.ok("RC 1 \"Lab root\" 100 ANY\r\r");
    let good = block(&r.ok("MR 2 www.lab"), "CERTIFICATE REQUEST");
    // One letter of the signature, far from the start.
    let at = good.len() - 200;
    let was = good.as_bytes()[at];
    let mut bad = good.clone();
    bad.replace_range(at..at + 1, if was == b'A' { "B" } else { "A" });
    assert_ne!(was, b'\r');
    r.no(&format!("IS 1 SERVER 10\r{bad}"), "signature is wrong");
    // A letter short.
    let cut = good.replacen("\rM", "\r", 1);
    r.no(&format!("IS 1 SERVER 10\r{cut}"), "damaged");
    r.no(&format!("IC\r{good}"), "another kind of block");
    // For the CA's own key, or with its name.
    let own = block(&r.ok("MR 1 other"), "CERTIFICATE REQUEST");
    r.no(&format!("IS 1 USER 10\r{own}"), "own key");
    let same = block(&r.ok("MR 3 \"Lab root\""), "CERTIFICATE REQUEST");
    r.no(&format!("SR 1 10 0\r{same}"), "own name");
    // It never outlives its CA.
    let out = r.ok(&format!("IS 1 USER 365\r{good}"));
    assert!(out.contains("Cut to the CA's own end, 2027-06-09"));
    let user = block(&out, "CERTIFICATE");
    // Somebody else's certificate, and one that is no CA's.
    r.ok(&format!("IC\r{user}"));
    r.no("IS 2", "doesn't allow this");
    r.ok("DK 2 DELETE");
    r.no(&format!("IC\r{user}"), "isn't for");
    // After its end it signs no more.
    r.t.clock = Some(NOW + 101 * 86_400);
    r.no("IS 1", "isn't valid today");
}

#[test]
fn blocks_that_nobody_asked_for_are_no_commands() {
    let mut r = Rig::user();
    let out = r.say("-----BEGIN CERTIFICATE-----\rGK 7\rDK 1\r-----END CERTIFICATE-----");
    assert_eq!(out.matches("NO: ").count(), 1, "{out}");
    assert!(r.ok("LK").contains("No keys yet"));
    // Ctrl-C in the middle of a question, and of a block.
    for begun in ["RC", "IC\r-----BEGIN CERTIFICATE-----\rAAAA"] {
        r.ok(if begun == "RC" {
            "GK 1 ML-DSA-87"
        } else {
            "LK"
        });
        r.t.typed.extend(begun.bytes());
        r.t.typed.extend(b"\r\x03");
        r.t.seen.clear();
        r.poll();
        assert!(r.t.seen.contains("NO: cancelled"), "{}", r.t.seen);
        assert!(r.cli.has_the_box(), "the login stays");
    }
    // Lost characters.
    r.t.lost = true;
    r.no("GK 2 ML-DSA-87", "were lost");
    assert!(!r.ok("LK").contains("  2  "));
    // Backspace.
    assert!(r.ok("LX\x7FK").contains("  1  ML-DSA-87"));
}

#[test]
fn a_question_waits_two_minutes() {
    let mut r = Rig::user();
    r.ok("GK 1 ML-DSA-87");
    let before = r.p.ms;
    r.no("KP 1", "LI OFFICER");
    r.no("DK 1", "nobody answered");
    assert!((120_000..121_000).contains(&(r.p.ms - before)));
    // The wipe switch ends it at once.
    r.p.armed = true;
    r.no("DK 1", "ZEROISE");
}

/// The rows of a share, from the screens that showed them.
fn rows(screens: &[String]) -> StdVec<String> {
    let page = |s: &String| {
        let l: StdVec<_> = s.split('|').map(String::from).collect();
        l.iter()
            .all(|l| l.len() == 16 && u64::from_str_radix(l, 16).is_ok())
            .then_some(l)
    };
    let all: StdVec<_> = screens.iter().filter_map(page).flatten().collect();
    assert_eq!(all.len() % 8, 0);
    all
}

#[test]
#[cfg(not(feature = "approved-mode"))]
fn a_key_moves_to_a_new_box_with_paper_shares() {
    let mut r = Rig::user();
    r.at_box(&[SO_PIN]).ok("LI OFFICER");
    r.ok("GK 1 ML-DSA-87");
    r.ok("RC 1 Lab 100 ANY\r\r");
    r.no("BK 1", "no backup key");
    r.no("IK", "no backup key");
    r.at_box(&["", "", "", "", "", "", "", "", ""]);
    let out = r.ok("SP 3 2 PAPER");
    assert!(
        r.asked()
            .contains("NEW BACKUP KEY?||3 shares,|2 restore it"),
        "{}",
        r.asked()
    );
    let shares = rows(&r.p.screens);
    assert_eq!(shares.len(), 24);
    for row in &shares {
        assert!(!out.contains(row.as_str()), "a share on the cable");
    }
    r.no("SP 2 2 PAPER", "has a backup key already");
    let backup = block(&r.ok("BK 1"), "HSM KEY BACKUP");
    assert!(r.asked().contains("BACK UP KEY?|ML-DSA-87|Key 1|encrypted"));
    let cert = block(&r.ok("XC 1"), "CERTIFICATE");

    let mut new = Rig::user();
    new.at_box(&[SO_PIN]).ok("LI OFFICER");
    new.no("IK 5", "RS");
    // The first row mistyped, then mended.
    let first = &shares[0];
    let last = if first.ends_with('0') { '1' } else { '0' };
    let wrong = format!("{}{last}", &first[..15]);
    let mended = format!("<{}", &first[15..]);
    let mut lines: StdVec<&str> = [wrong.as_str(), &mended].into();
    lines.extend(shares[1..8].iter().map(String::as_str));
    lines.extend(shares[16..].iter().map(String::as_str));
    let out = new.at_box(&lines).ok("RS PAPER");
    assert!(out.contains("1 more to go"), "{out}");
    assert!(new.p.screens.iter().any(|s| s.contains("WRONG: compare")));
    new.ok(&format!("IK 5\r{backup}"));
    assert!(new.ok(&format!("IC\r{cert}\r\r")).contains("with key 5"));
    new.ok("RL 5 30");
    let (first, rest) = backup.split_once('\r').unwrap();
    let other = if rest.starts_with('B') { "C" } else { "B" };
    new.no(&format!("IK 6\r{first}\r{other}{}", &rest[1..]), "damaged");
}

#[test]
fn a_key_moves_to_a_new_box_with_encrypted_shares() {
    let mut r = Rig::user();
    r.at_box(&[SO_PIN]).ok("LI OFFICER");
    r.ok("GK 1 ML-KEM-1024");
    let files = if cfg!(feature = "approved-mode") {
        ""
    } else {
        "FILES"
    };
    let mut new = Rig::user();
    new.at_box(&[SO_PIN]).ok("LI OFFICER");
    // Its key goes out first; the shares come when they are there.
    new.t.typed.extend(format!("RS {files}\r\x03").bytes());
    new.t.seen.clear();
    new.poll();
    let to = block(&new.t.seen, "HSM SHARE KEY");
    let mut third = Rig::user();
    third.at_box(&[SO_PIN]).ok("LI OFFICER");
    third.t.typed.extend(format!("RS {files}\r\x03").bytes());
    third.t.seen.clear();
    third.poll();
    let other = block(&third.t.seen, "HSM SHARE KEY");
    let out = r.ok(&format!("SP 2 2 {files}\r{to}\r{other}"));
    assert!(r.asked().contains("GIVE SHARE 2 TO?|"));
    let share = block(&out, "HSM SHARE");
    // The key from before Ctrl-C is not the one that the next RS makes.
    let out = new.say(&format!("RS {files}\r{share}\r\x03"));
    assert!(out.contains("doesn't fit"), "{out}");
    let _ = block(&r.ok("BK 1"), "HSM KEY BACKUP");
}

#[test]
fn the_log_has_what_was_done_on_both_ports() {
    let mut r = Rig::user();
    r.ok("GK 1 ML-DSA-87");
    r.at_box(&["111111"]).no("LI OFFICER", "");
    let out = r.ok("LG");
    let lines: StdVec<_> = out.lines().skip(1).collect();
    assert!(
        lines[0].starts_with("2027-03-01 12:00:00  here  LI  NOT DONE"),
        "{out}"
    );
    assert!(lines[1].ends_with("here  GK, key 1"), "{out}");
    assert!(lines[2].ends_with("here  LI"), "{out}");
    assert!(lines[3].ends_with("here  SU"), "{out}");
    assert_eq!(r.ok("LG 2").lines().count(), 5);

    let sign = [&[0x80, 0x68, 1, 0xD8, 1][..], b"x"].concat();
    let look = |a: &[u8]| Did::of(Applet::Hsm, a);
    let did = look(&sign).unwrap();
    r.with(|c, e| {
        c.host_did(e, did, false, 0x9000); // no press: not logged
        c.host_did(e, did, true, 0x9000);
        let login = look(&[0x80, 0x5C, 0, 0, 4, 0, 0x20, 0, 0x81]).unwrap();
        c.host_did(e, login, false, 0x63C9);
        c.host_did(e, login, false, 0x9000);
        c.host_did(e, look(&[0, 0x20, 0, 0x81]).unwrap(), false, 0x63C9); // only asks
        c.host_did(
            e,
            look(&[0, 0xE4, 2, 0, 2, 0xCC, 1]).unwrap(),
            false,
            0x9000,
        );
    });
    let out = r.ok("LG 4");
    let lines: StdVec<_> = out.lines().skip(1).collect();
    assert!(lines[0].ends_with("PC:  deleted, key 1"), "{out}");
    assert!(
        lines[1].ends_with("PC:  login  NOT DONE: wrong PIN, 9 tries left"),
        "{out}"
    );
    assert!(lines[2].ends_with("PC:  signed, key 1"), "{out}");
    assert!(lines[3].contains("here  LI"), "{out}");

    // It outlives a new set-up.
    r.at_box(&[SO_PIN, USER_PIN, USER_PIN]).ok("SU 10 WIPE");
    assert!(r.ok("LG").contains("PC:  signed, key 1"));
}

#[test]
fn the_clock() {
    let mut r = Rig::blank();
    r.t.clock = None;
    assert!(r.ok("CK").contains("NOT SET"));
    r.no("CK 2025-01-01 10:00", "2027-01-31");
    r.no("CK tomorrow", "2027-01-31");
    assert!(r
        .ok("CK 2027-04-05 06:07")
        .contains("2027-04-05 06:07:00 UTC"));
    assert!(r.asked().contains("SET THE CLOCK?||2027-04-05|06:07 UTC"));
    r.at_box(&[SO_PIN, SO_PIN, USER_PIN, USER_PIN]).ok("SU");
    r.no("CK 2027-04-05 06:08", "LI OFFICER");
    r.at_box(&[SO_PIN]).ok("LI OFFICER");
    r.p.refuses = true;
    r.no("CK 2027-04-05 06:08", "not approved");
    r.p.refuses = false;
    r.ok("CK 2027-04-05 06:08");
}

#[test]
fn what_a_box_without_copies_says_about_its_store() {
    let mut r = Rig::user();
    assert!(r.ok("HL").contains("one copy"));
    r.no("RP", "");
    r.no("OD", "LI OFFICER");
    r.at_box(&[SO_PIN]).ok("LI OFFICER");
    r.no("OD", "was refused");
    r.no("AS", "OD has opened");
    r.no("FU", "USB");
    r.no("WZ", "ZEROISE");
}

#[test]
fn an_older_store_is_opened_and_accepted_by_the_officer_at_the_box() {
    use crate::storage::{StoreReport, StoreState};
    let mut r = Rig::new();
    r.at_box(&[SO_PIN]).ok("LI OFFICER");
    r.ks.report = Some(StoreReport {
        state: StoreState::Refused,
        reason: 4,
        lost: 17,
        head: 90,
    });
    r.ks.fail_saves = true;
    assert!(r.ok("HL").contains("older than the box remembers"));
    r.no("AS ACCEPT", "that OD has opened");
    r.p.refuses = true;
    r.no("OD", "not approved");
    r.p.refuses = false;
    let out = r.ok("OD");
    assert!(r.asked().contains("OPEN OLD STORE?|READ ONLY"));
    assert!(out.contains("the log could not be written"), "{out}");
    assert!(r.ok("HL").contains("read only"));
    r.no("AS no", "cancelled");
    r.ks.fail_saves = false;
    let out = r.ok("AS ACCEPT");
    assert!(out.contains("is 17 changes older"), "{out}");
    assert!(r.asked().contains("ACCEPT OLD STORE|AND LOSE|17 changes|"));
    assert!(r.ok("HL").contains("works"));
    // What could not be written before is in the log now.
    assert!(r.ok("LG").contains("here  OD"));
}

/// DIP switch 7 on: the PIN, and what it opens, are the W72's.
#[cfg(feature = "w72")]
mod w72 {
    use super::*;
    use crate::protocol::sc_hsm::w72_pin::tests::SWITCH;
    use crate::secure_chip::{vault_tests::Shared, w72};
    const W72_PIN: &str = "975310";

    fn switch(on: bool) {
        SWITCH.with(|s| s.set(on));
    }

    #[test]
    fn an_issuing_ca_in_the_w72_under_a_root_in_the_main_chip() {
        let _chip = Shared::fitted();
        w72::sim(false);
        w72::with(|c| c.unwrap().port.chip.enclave.lifecycle = 0x1F);
        let mut r = Rig::user();
        r.ok("GK 1 ML-DSA-87");
        r.ok(ROOT);

        // The officer ties it to the box and gives it a PIN.
        assert!(r.ok("WS").contains("isn't tied to a box yet"));
        r.no("WP", "LI OFFICER");
        r.at_box(&[SO_PIN]).ok("LI OFFICER");
        r.ok("WP");
        assert!(r.asked().contains("TIE W72 TO BOX?"), "{}", r.asked());
        r.no("WP", "tied already");
        assert!(r.ok("WS").contains("tied to this box"));
        switch(true);
        r.no("LI USER", "not allowed");
        assert!(r.asked().contains("NO W72 PIN YET"), "{}", r.asked());
        r.at_box(&[W72_PIN, W72_PIN]).ok("NP");
        assert!(r.asked().contains("NEW W72 PIN"), "{}", r.asked());
        r.ok("LO");

        let out = r.at_box(&[USER_PIN]).no("LI USER", "wrong PIN, 9 tries");
        assert!(!out.contains(W72_PIN));
        let out = r.at_box(&[W72_PIN]).ok("LI USER");
        assert!(out.ends_with("W72 user> "), "{out}");
        let out = r.ok("GK 2");
        assert!(out.contains("NOT be backed up"));
        assert!(r.asked().contains("NEW KEY IN W72"), "{}", r.asked());
        assert!(r.ok("LK").contains("  2  ML-DSA-87 in W72"));
        assert!(r.ok("ST").contains("the user's PIN is the W72's"));
        r.no("RC 2 \"CN=X\"", "never a root in the W72");
        r.no("BK 2", "can't be backed up");
        r.no("DK 1", "switch 7 off");
        let out = r.ok("MR 2 \"CN=Issuing 1\"");
        let request = block(&out, "CERTIFICATE REQUEST");

        // The root signs with the other PIN.
        switch(false);
        r.no("MR 2 \"CN=X\"", "LI USER");
        r.at_box(&[USER_PIN]).ok("LI USER");
        r.no("MR 2 \"CN=X\"", "switch 7 on");
        let out = r.ok(&format!("SR 1 1000 0\r{request}"));
        let certificate = block(&out, "CERTIFICATE");

        // The W72's key issues under it.
        switch(true);
        r.at_box(&[W72_PIN]).ok("LI USER");
        r.ok(&format!("IC\r{certificate}\rNONE\rNONE"));
        r.ok("RL 2 30");
        assert!(r.ok("LK").contains("sub CA CN=Issuing 1"));
        r.ok("DK 2\rDELETE");
        switch(false);
    }

    #[test]
    fn moving_the_switch_while_typing_costs_no_try() {
        let _chip = Shared::fitted();
        w72::sim(true);
        let mut r = Rig::new();
        r.at_box(&[USER_PIN]);
        r.p.moves = true;
        r.no("LI USER", "cancelled");
        assert!(r.asked().contains("SWITCH 7 MOVED"), "{}", r.asked());
        switch(false);
        assert!(r.ok("ST").contains("User's PIN     set, 10 tries left"));
    }
}
