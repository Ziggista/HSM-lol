//! The box with a person at its keys, APDUs in, with and without a secure
//! chip.
extern crate std;

use super::super::keypad::{scan, wiring::Wiring};
use super::*;
use crate::protocol::sc_hsm::{policy_tests::BlobStore, SC_HSM_AID};
use crate::secure_chip::vault_tests::Shared;
use std::boxed::Box;
use std::string::{String, ToString};
use std::vec::Vec as StdVec;

const USER_PIN: &str = "64A21F";
const SO_PIN: &str = "57621880ABCDEF01";
const SO_BYTES: [u8; 8] = [0x57, 0x62, 0x18, 0x80, 0xAB, 0xCD, 0xEF, 0x01];

/// Types `todo`, a line for each PIN asked for: `<` is BACK, `$` ENTER.
#[derive(Default)]
struct Person {
    wires: Wiring,
    no_keys: bool,
    todo: std::collections::VecDeque<char>,
    ms: u64,
    stop_at: Option<(u64, Stop)>,
    approves: bool,
    asked: StdVec<String>,
    seen: StdVec<String>,
    said: StdVec<String>,
}

impl Person {
    fn note(&mut self, l: &Lines) {
        self.seen.push(l.join("|"));
    }
}

impl Desk for Person {
    fn keys(&mut self) -> Option<u32> {
        if self.no_keys {
            return None;
        }
        Some(scan(&mut self.wires))
    }
    fn show(&mut self, l: &Lines) {
        self.asked.push(l[0].to_string());
        self.note(l);
        // Nobody types before they have read it.
        self.ms = self.ms.next_multiple_of(60) + 55;
    }
    fn update(&mut self, l: &Lines) {
        self.note(l);
    }
    fn say(&mut self, l: &Lines) {
        self.said.push(l[0].to_string());
        self.note(l);
    }
    fn now_ms(&self) -> u64 {
        self.ms
    }
    fn pause(&mut self) -> Result<(), Stop> {
        self.ms += 5;
        if let Some((_, stop)) = self.stop_at.filter(|s| self.ms >= s.0) {
            return Err(stop);
        }
        // Down for 30 ms, up for 30 ms.
        match self.ms % 60 {
            30 => {
                self.wires.closed = self.todo.pop_front().map_or(0, |c| {
                    let is = |k| match c {
                        '<' => k == Key::Back,
                        '$' => k == Key::Enter,
                        '^' => k == Key::Up,
                        c => k == Key::Char(c as u8),
                    };
                    let i = (0..20).find(|&i| super::super::keypad::key(i).is_some_and(is));
                    1 << i.expect("no such key")
                })
            }
            0 => self.wires.closed = 0,
            _ => {}
        }
        Ok(())
    }
    fn approve(&mut self, l: &Lines) -> Result<(), u16> {
        self.asked.push(l[0].to_string());
        self.note(l);
        self.approves.then_some(()).ok_or(0x6600)
    }
}

struct Rig {
    d: Box<Dispatcher>,
    ks: BlobStore,
    p: Person,
}

impl Rig {
    fn new() -> Self {
        Rig {
            d: crate::secure_chip::vault_tests::Device::blank(),
            ks: BlobStore::new(),
            p: Person::default(),
        }
        .select(SC_HSM_AID)
    }
    fn select(mut self, aid: &[u8]) -> Self {
        let a = [&[0, 0xA4, 4, 0, aid.len() as u8], aid].concat();
        assert_eq!(self.raw(&a).0, 0x9000);
        self
    }
    fn raw(&mut self, a: &[u8]) -> (u16, StdVec<u8>) {
        let mut apdu = Vec::from_slice(a).unwrap();
        let mut out = Vec::new();
        serve(&mut self.p, &mut self.d, &mut self.ks, &mut apdu, &mut out);
        let r = (status(&out), out[..out.len() - 2].to_vec());
        for k in ["64A21F", "57621880", "135792"] {
            assert!(!out.windows(k.len()).any(|w| w == k.as_bytes()));
        }
        r
    }
    /// A command with data, as the PC sends it.
    fn send(&mut self, ins: u8, p1: u8, p2: u8, data: &[u8]) -> u16 {
        let mut a = std::vec![if ins >= 0x50 { 0x80 } else { 0 }, ins, p1, p2];
        if !data.is_empty() {
            a.push(data.len() as u8);
            a.extend_from_slice(data);
        }
        self.raw(&a).0
    }
    /// The same command with its PINs from the keys.
    fn typed(&mut self, head: [u8; 4], extra: &[u8], keys: &str) -> u16 {
        self.p.todo = keys.chars().collect();
        self.p.asked.clear();
        self.p.seen.clear();
        self.p.said.clear();
        let r = self.send(INS_PIN_PAD, 0, 0, &[&head, extra].concat());
        assert!(self.p.todo.is_empty(), "not everything was asked for");
        self.p.wires.closed = 0;
        for l in &self.p.seen {
            assert!(!l.contains("64A") && !l.contains("576"), "{l}");
        }
        r
    }
    fn set_up(&mut self) {
        let keys = [SO_PIN, "$", SO_PIN, "$", USER_PIN, "$", USER_PIN, "$"].concat();
        assert_eq!(self.typed([0x80, 0x50, 0, 0], &[0x91, 1, 3], &keys), 0x9000);
        assert_eq!(
            self.p.asked,
            [
                "NEW SO PIN",
                "REPEAT SO PIN",
                "NEW USER PIN",
                "REPEAT USER PIN",
                "CHECKING ..."
            ]
        );
        assert_eq!(self.p.said, ["SET UP"]);
    }
    fn login(&mut self, p2: u8, pin: &str) -> u16 {
        self.typed([0, 0x20, 0, p2], &[], &[pin, "$"].concat())
    }
    fn tries(&mut self, p2: u8) -> u16 {
        self.send(0x20, 0, p2, &[])
    }
    fn from_pc(&mut self) {
        self.p.approves = true;
        assert_eq!(self.send(INS_PIN_PAD, 2, 1, &[]), 0x9000);
    }
}

#[test]
fn set_up_login_change_and_reset_all_on_the_box() {
    let mut r = Rig::new();
    r.set_up();
    assert_eq!(r.login(0x81, USER_PIN), 0x9000);
    assert_eq!(
        (&r.p.asked[0][..], &r.p.said[0][..]),
        ("ENTER USER PIN", "PIN OK")
    );
    assert!(r
        .p
        .seen
        .contains(&"ENTER USER PIN|******|3 tries left|ENT=ok BACK=del".into()));

    // BACK takes one off, UP nothing, too short is said and not sent.
    assert_eq!(r.login(0x81, "64A$33<<21^F"), 0x9000);
    assert!(r.p.seen.iter().any(|l| l.contains("Too short")));

    let change = [USER_PIN, "$135792$135792"].concat();
    assert_eq!(r.login_with([0, 0x24, 0, 0x81], &change), 0x9000);
    assert_eq!(r.login(0x81, USER_PIN), 0x63C2);
    assert_eq!(r.p.said, ["WRONG PIN"]);
    assert_eq!(r.login(0x81, "135792"), 0x9000);

    for sw in [0x63C2, 0x63C1, 0x6983] {
        assert_eq!(r.login(0x81, "111111"), sw);
    }
    // Blocked: nothing is asked for any more.
    assert_eq!(r.typed([0, 0x20, 0, 0x81], &[], ""), 0x6983);
    assert_eq!(r.p.said, ["PIN BLOCKED"]);
    // A new user PIN needs the officer, before anyone types it.
    assert_eq!(r.typed([0, 0x2C, 2, 0x81], &[], ""), 0x6982);
    assert_eq!(r.login(0x88, SO_PIN), 0x9000);
    let new = [USER_PIN, "$", USER_PIN].concat();
    assert_eq!(r.login_with([0, 0x2C, 2, 0x81], &new), 0x9000);
    assert_eq!(r.login(0x81, USER_PIN), 0x9000);
}

impl Rig {
    fn login_with(&mut self, head: [u8; 4], keys: &str) -> u16 {
        self.typed(head, &[], &[keys, "$"].concat())
    }
}

#[test]
fn a_second_set_up_wants_the_officers_pin_and_says_what_it_does() {
    let mut r = Rig::new();
    r.set_up();
    let user = [USER_PIN, "$", USER_PIN, "$"].concat();
    let keys = |so: &str| [so, "$", &user].concat();
    assert_eq!(
        r.typed([0x80, 0x50, 0, 0], &[], &keys("5762188000000000")),
        0x6982
    );
    assert!(r.p.seen[0].contains("WIPES ALL KEYS"), "{:?}", r.p.seen[0]);
    assert_eq!(r.tries(0x88), 0x63C4);
    assert_eq!(r.typed([0x80, 0x50, 0, 0], &[], &keys(SO_PIN)), 0x9000);
}

#[test]
fn a_pin_over_usb_is_refused_and_costs_nothing() {
    let mut r = Rig::new();
    let init = |r: &mut Rig| {
        let user = USER_PIN.as_bytes();
        r.send(
            0x50,
            0,
            0,
            &[&[0x82, 8], &SO_BYTES[..], &[0x81, 6], user].concat(),
        )
    };
    assert_eq!(init(&mut r), 0x6985);
    r.set_up();
    let user = USER_PIN.as_bytes();
    let double = [user, user].concat();
    for (ins, p1, p2, data) in [
        (0x20, 0, 0x81, user),
        (0x20, 0, 0x88, &SO_BYTES[..]),
        (0x20, 0, 0x82, b"12345678"), // the session PIN
        (0x24, 0, 0x81, &double),
        (0x24, 1, 0x81, &double),
        (0x2C, 2, 0x81, user),
        (0x26, 0, 0, &[]),
        (0x28, 0, 0, b"12345678"),
        (0x50, 0, 0, &[]),
    ] {
        assert_eq!(r.send(ins, p1, p2, data), 0x6985, "{ins:02X}");
        // Another class, a chained part, and more length bytes.
        for cla in [0x00, 0x80, 0x10, 0x0C] {
            let n = data.len() as u8;
            let a = [&[cla, ins, p1, p2, 0, 0, n], data].concat();
            if n > 0 {
                assert_eq!(r.raw(&a).0, 0x6985);
            }
        }
    }
    assert_eq!((r.tries(0x81), r.tries(0x88)), (0x63C3, 0x63C5));
    assert!(r.p.said.is_empty() || r.p.said == ["SET UP"]);
    // Nor can one come inside the request for the keys.
    for extra in [
        &[0x81u8, 2, 49, 50][..],
        &[0x91, 6, 1, 2, 3, 4, 5, 6],
        &[0x91],
        &[7],
    ] {
        assert_eq!(r.typed([0x80, 0x50, 0, 0], extra, ""), 0x6A80);
        assert_eq!(r.typed([0, 0x20, 0, 0x81], extra, ""), 0x6A80);
    }
    assert_eq!(r.login(0x81, USER_PIN), 0x9000);
}

#[test]
fn pins_from_the_pc_and_from_the_keys_are_the_same_pins() {
    let mut r = Rig::new();
    r.from_pc();
    let user = USER_PIN.as_bytes();
    let init = [&[0x82, 8], &SO_BYTES[..], &[0x81, 6], user].concat();
    assert_eq!(r.send(0x50, 0, 0, &init), 0x9000);
    assert_eq!(r.login(0x88, SO_PIN), 0x9000);
    assert_eq!(r.login(0x81, USER_PIN), 0x9000);
    let change = [SO_PIN, "$1122334455667788$1122334455667788"].concat();
    assert_eq!(r.login_with([0, 0x24, 0, 0x88], &change), 0x9000);
    assert_eq!(r.send(0x20, 0, 0x88, &SO_BYTES), 0x63C4);
    let new = [0x11, 0x22, 0x33, 0x44, 0x55, 0x66, 0x77, 0x88];
    assert_eq!(r.send(0x20, 0, 0x88, &new), 0x9000);
}

#[test]
fn where_pins_come_from_changes_with_a_press_and_later_the_officer_too() {
    let mut r = Rig::new();
    let state = |r: &mut Rig| r.raw(&[0x80, INS_PIN_PAD, 1, 0]);
    assert_eq!(state(&mut r), (0x9000, std::vec![1, 0]));
    assert_eq!(r.send(INS_PIN_PAD, 2, 1, &[]), 0x6600, "nobody pressed");
    assert_eq!(state(&mut r).1, [1, 0]);
    r.set_up();
    r.p.approves = true;
    assert_eq!(r.send(INS_PIN_PAD, 2, 1, &[]), 0x6982);
    assert_eq!(r.login(0x81, USER_PIN), 0x9000);
    assert_eq!(r.send(INS_PIN_PAD, 2, 1, &[]), 0x6982, "the user can't");
    assert_eq!(r.login(0x88, SO_PIN), 0x9000);
    assert_eq!(r.send(INS_PIN_PAD, 2, 1, &[]), 0x9000);
    assert!(r.p.seen.last().unwrap().contains("LET THE PC SEND"));
    assert_eq!(state(&mut r).1, [1, 1]);
    assert_eq!(r.send(0x20, 0, 0x81, USER_PIN.as_bytes()), 0x9000);
    assert_eq!(r.send(INS_PIN_PAD, 2, 0, &[]), 0x9000);
    assert_eq!(r.send(0x20, 0, 0x81, USER_PIN.as_bytes()), 0x6985);
    // A log that can't be read or written never opens it.
    r.ks.counters.fail_values = true;
    assert_eq!(r.send(INS_PIN_PAD, 2, 1, &[]), 0x6581);
    r.ks.counters.unformatted = true;
    assert_eq!(source(&mut r.ks), Source::KeysOnly);
}

#[test]
fn cancel_time_out_unplugging_and_the_wipe_switch_cost_no_try() {
    let mut r = Rig::new();
    r.set_up();
    assert_eq!(r.typed([0, 0x20, 0, 0x81], &[], "64<<<"), SW_CANCELLED);
    assert_eq!(r.p.said, ["CANCELLED"]);
    let start = r.p.ms;
    assert_eq!(r.typed([0, 0x20, 0, 0x81], &[], ""), SW_TIMEOUT);
    assert!((TIMEOUT_MS..TIMEOUT_MS + 200).contains(&(r.p.ms - start)));
    assert!(r.p.seen.last().unwrap().contains("Check DIP 1-3"));
    assert_eq!(r.typed([0, 0x20, 0, 0x81], &[], "64"), SW_TIMEOUT);
    assert!(!r.p.seen.last().unwrap().contains("DIP"));
    for (stop, sw) in [(Stop::Armed, 0x6985), (Stop::Gone, SW_CANCELLED)] {
        r.p.stop_at = Some((r.p.ms + 500, stop));
        assert_eq!(r.typed([0, 0x20, 0, 0x81], &[], "64A"), sw);
        r.p.stop_at = None;
    }
    assert_eq!(r.tries(0x81), 0x63C3);
    assert_eq!(r.login(0x81, USER_PIN), 0x9000);
}

#[test]
fn a_silent_secure_chip_is_no_wrong_pin_and_costs_no_try() {
    let chip = Shared::fitted();
    let mut r = Rig::new();
    r.set_up();
    assert!(r.d.chip_bound());
    chip.silent(true);
    assert_eq!(r.login(0x81, USER_PIN), 0x6400);
    assert_eq!(r.p.said, ["CHIP NO ANSWER"]);
    assert_eq!(r.tries(0x81), 0x63C3);
    chip.silent(false);
    assert_eq!(r.login(0x81, "111111"), 0x63C2);
    assert_eq!(r.p.said, ["WRONG PIN"]);
    assert_eq!(r.login(0x81, USER_PIN), 0x9000);
    crate::secure_chip::vault::remove();
}

#[test]
fn two_different_new_pins_never_reach_the_secure_chip() {
    let chip = Shared::fitted();
    let mut r = Rig::new();
    let bad_so = [SO_PIN, "$5762188000000000$"].concat();
    let bad_user = [SO_PIN, "$", SO_PIN, "$", USER_PIN, "$64A210$"].concat();
    for keys in [&bad_so, &bad_user] {
        assert_eq!(r.typed([0x80, 0x50, 0, 0], &[], keys), SW_DIFFER);
        assert_eq!(r.p.said, ["PINs DIFFER"]);
    }
    assert_eq!(chip.seals(), 0);
    r.set_up();
    let sealed = chip.seals();
    assert_eq!(sealed, 2);
    let change = [USER_PIN, "$135792$135793$"].concat();
    assert_eq!(r.typed([0, 0x24, 0, 0x81], &[], &change), SW_DIFFER);
    assert_eq!(r.login(0x88, SO_PIN), 0x9000);
    assert_eq!(
        r.typed([0, 0x2C, 2, 0x81], &[], "135792$135793$"),
        SW_DIFFER
    );
    assert_eq!(chip.seals(), sealed);
    assert_eq!(r.login(0x81, USER_PIN), 0x9000);
    crate::secure_chip::vault::remove();
}

#[cfg(feature = "applet-piv")]
#[test]
fn piv_pins_have_their_own_form() {
    let mut r = Rig::new().select(&[0xA0, 0, 0, 3, 8, 0, 0, 0x10, 0, 1, 0]);
    let pc = b"123456\xFF\xFF";
    assert_eq!(r.send(0x20, 0, 0x80, pc), 0x6985);
    assert_eq!(r.login(0x80, "12A3456"), 0x9000);
    assert!(r.p.seen.iter().any(|l| l.contains("Digits only")));
    assert_eq!(
        r.login_with([0, 0x24, 0, 0x80], "123456$7654321$7654321"),
        0x9000
    );
    assert_eq!(r.login(0x80, "123456"), 0x63C2);
    assert_eq!(r.login(0x80, "7654321"), 0x9000);
    // The PUK, 12345678 at first, sets a new PIN.
    assert_eq!(
        r.login_with([0, 0x24, 0, 0x81], "12345678$ABCDEF$ABCDEF"),
        0x9000
    );
    assert_eq!(
        r.login_with([0, 0x2C, 0, 0x80], "ABCDEF$112233$112233"),
        0x9000
    );
    assert_eq!(r.login(0x80, "112233"), 0x9000);
}

#[cfg(feature = "applet-openpgp")]
#[test]
fn openpgp_pins_too() {
    let mut r = Rig::new().select(&[0xD2, 0x76, 0, 1, 0x24, 1]);
    assert_eq!(r.typed([0, 0x2C, 2, 0x81], &[], ""), 0x6982);
    for (p2, pin) in [(0x81, "123456"), (0x82, "123456"), (0x83, "12345678")] {
        assert_eq!(r.send(0x20, 0, p2, pin.as_bytes()), 0x6985);
        assert_eq!(r.login(p2, pin), 0x9000);
    }
    assert_eq!(
        r.login_with([0, 0x24, 0, 0x81], "123456$ABCDEF0$ABCDEF0"),
        0x9000
    );
    assert_eq!(r.login(0x81, "ABCDEF0"), 0x9000);
    assert_eq!(
        r.login_with([0, 0x24, 0, 0x83], "12345678$87654321$87654321"),
        0x9000
    );
    assert_eq!(r.login(0x83, "87654321"), 0x9000);
    assert_eq!(r.login_with([0, 0x2C, 2, 0x81], "222222$222222"), 0x9000);
    assert_eq!(r.login(0x82, "222222"), 0x9000);
}

#[test]
fn a_board_without_keys_is_as_before() {
    let mut r = Rig::new();
    r.p.no_keys = true;
    let user = USER_PIN.as_bytes();
    let init = [&[0x82, 8], &SO_BYTES[..], &[0x81, 6], user].concat();
    assert_eq!(r.send(0x50, 0, 0, &init), 0x9000);
    assert_eq!(r.send(0x20, 0, 0x81, user), 0x9000);
    assert_eq!(r.send(INS_PIN_PAD, 1, 0, &[]), 0x6D00);
}

#[test]
fn the_readers_own_request_is_understood() {
    // As libccid builds them from PC/SC's structures.
    let mut verify = std::vec![0, 30, 0x82, 0, 0, 16, 6, 2, 1, 9, 4, 0, 0, 0, 0];
    verify.extend_from_slice(&[0, 0x20, 0, 0x81]);
    let want = |h: [u8; 4]| Some([0x80, INS_PIN_PAD, 0, 0, 4, h[0], h[1], h[2], h[3]]);
    assert_eq!(from_secure(&verify), want([0, 0x20, 0, 0x81]));
    for (messages, numbers) in [(0, 1), (1, 1), (1, 2), (2, 2), (3, 3), (0xFF, 3)] {
        let mut m = std::vec![1, 30, 0x82, 0, 0, 0, 0, 16, 6, 3, 2, messages, 9, 4];
        m.extend(std::vec![0; numbers + 3]);
        m.extend_from_slice(&[0, 0x24, 0, 0x81]);
        assert_eq!(
            from_secure(&m),
            want([0, 0x24, 0, 0x81]),
            "{messages} {numbers}"
        );
        for n in 0..m.len() - 4 {
            assert_eq!(from_secure(&m[..n]), None);
        }
    }
    assert_eq!(from_secure(&[2, 0, 0]), None);
    assert_eq!(
        (to_secure(SW_CANCELLED), to_secure(SW_TIMEOUT)),
        (Err(0xEF), Err(0xF0))
    );
    assert_eq!(
        (to_secure(0x6400), to_secure(0x63C2)),
        (Ok(0x6F00), Ok(0x63C2))
    );
}
