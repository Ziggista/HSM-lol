//! What the box says about itself: HE ST CK LG HL RP OD AS FS LI LO.

use super::records::Event;
use super::term::{approve, say, Hex, Out};
use super::time::{Date, LIMIT};
use super::{explain, line16, question, Cli, Env, Needs, No, Yes, COMMANDS};
use crate::port::panel::switches;
#[cfg(feature = "w72")]
use crate::protocol::sc_hsm::commands::chip_key;
use crate::secure_chip::vault;
use crate::security::pq;
use crate::storage::{StoreReport, StoreState};
use core::fmt::{self, Write};
use pico2hsm_core::key::KeyType;

pub(super) fn serial(buf: &mut [u8; 16]) -> &str {
    crate::security::device::serial(buf)
}

/// 2026-01-01: no box is older.
const EARLIEST: u64 = 1_767_225_600;

const FULL: &str = "holds a full copy";

fn chip() -> &'static str {
    // An answer tells `vault` whether the chip is there.
    let _ = vault::status(true);
    if vault::answered() {
        "answers"
    } else {
        "DOES NOT ANSWER"
    }
}

fn store_text(r: &StoreReport) -> &'static str {
    match (r.state, r.reason) {
        (StoreState::Up, _) => "works",
        (StoreState::Degraded, _) => "open to read only, until AS or FS",
        (StoreState::Refused, 4 | 5) => "REFUSED: it is older than the box remembers (OD, then AS)",
        (StoreState::Refused, _) => "REFUSED: damaged (OD shows what is left, FS starts over)",
        (StoreState::NeedsFormat, _) => "EMPTY or another box's: FS starts a new one",
        (StoreState::Down, _) => "OFF: this chip isn't locked yet, or has no storage key",
    }
}

struct Tries(bool, u8);

impl fmt::Display for Tries {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Tries(false, _) => f.write_str("not set"),
            Tries(_, 0) => f.write_str("BLOCKED"),
            Tries(_, n) => write!(f, "set, {n} tries left"),
        }
    }
}

/// What a kind of key is called.
pub(super) fn kind_name(key_type: u8, algo: u8) -> &'static str {
    use pq::Kind::{Kem, Sign};
    if in_w72(algo) {
        return "ML-DSA-87 in W72";
    }
    if KeyType::is_post_quantum(key_type) {
        return match pq::Kind::from_algo(algo) {
            Some(Sign(s)) => s.name(),
            Some(Kem(pico2hsm_pqc::mlkem::Set::MlKem768)) => "ML-KEM-768",
            Some(Kem(pico2hsm_pqc::mlkem::Set::MlKem1024)) => "ML-KEM-1024",
            None => "post-quantum",
        };
    }
    [
        (KeyType::RsaPrivate2048, "RSA-2048"),
        (KeyType::RsaPrivate3072, "RSA-3072"),
        (KeyType::RsaPrivate4096, "RSA-4096"),
        (KeyType::EcPrivateP256, "P-256"),
        (KeyType::EcPrivateP384, "P-384"),
        (KeyType::EcPrivateP521, "P-521"),
        (KeyType::Aes128, "AES-128"),
        (KeyType::Aes192, "AES-192"),
        (KeyType::Aes256, "AES-256"),
    ]
    .iter()
    .find(|k| k.0 as u8 == key_type)
    .map_or("another kind", |k| k.1)
}

/// A key that only the W72 can use.
pub(super) fn in_w72(algo: u8) -> bool {
    algo == crate::security::key_management::AlgorithmId::MlDsa87Chip as u8
}

/// An event, as a person wants to read it.
struct Told<'a>(&'a Event);

impl fmt::Display for Told<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let e = self.0;
        match e.time {
            0 => f.write_str("(clock not set)    ")?,
            t => write!(f, "{:#}", Date::of(t.into()))?,
        }
        let from = match e.port {
            b'S' => {
                let [a, b] = e.what.map(char::from);
                write!(f, "  here  {a}{b}")?;
                ""
            }
            b'P' => "  PC, PIV:  ",
            b'G' => "  PC, PGP:  ",
            _ => "  PC:  ",
        };
        f.write_str(from)?;
        if e.port != b'S' {
            match e.what {
                [0x50, _] => f.write_str("set up")?,
                [0x46 | 0x48, _] => f.write_str("made a key")?,
                [0x47, _] if e.port != b'H' => f.write_str("made a key")?,
                [0x20, _] => f.write_str("login")?,
                [0x24, _] => f.write_str("changed a PIN")?,
                [0x2C, _] => f.write_str("new PIN")?,
                [0x68, _] if e.port == b'H' => f.write_str("signed")?,
                [0x62, _] if e.port == b'H' => f.write_str("deciphered")?,
                [0x72, _] if e.port == b'H' => f.write_str("backed up")?,
                [0x74, _] if e.port == b'H' => f.write_str("imported")?,
                [0xE4, _] => f.write_str("deleted")?,
                [a, b] => write!(f, "command {a:02X} {b:02X}")?,
            }
        }
        if e.key != 0 {
            write!(f, ", key {}", e.key)?;
        }
        if e.print != [0; 8] {
            write!(f, ", certificate {}", Hex(&e.print, 0))?;
        }
        match e.result {
            0x9000 => Ok(()),
            1 => f.write_str("  NOT DONE"),
            sw => {
                f.write_str("  NOT DONE: ")?;
                explain(sw, f)
            }
        }
    }
}

impl Cli {
    pub(super) fn help(&mut self, env: &mut Env<'_>) -> Yes {
        for c in &COMMANDS {
            let needs = match c.needs {
                Needs::User => "user",
                Needs::Officer => "officer",
                Needs::Either => "login",
                _ => "",
            };
            say!(env, "{}  {needs:8}{}", c.name, c.help);
        }
        say!(
            env,
            "Left out words are asked for. Put a name with spaces in \"quotes\"."
        );
        say!(
            env,
            "Ctrl-C stops a command. PINs are only typed on the box."
        );
        Ok(())
    }

    pub(super) fn status(&mut self, env: &mut Env<'_>) -> Yes {
        let test = crate::crypto::selftest::status();
        say!(env, "Serial number  {}", serial(&mut [0; 16]));
        say!(env, "Firmware       {}", env!("CARGO_PKG_VERSION"));
        if test[1] == 1 {
            say!(env, "Self-tests     passed");
        } else {
            say!(
                env,
                "Self-tests     FAILED, test {}: this box refuses to work",
                test[2]
            );
        }
        say!(
            env,
            "Its signature  {}",
            match test[3] {
                1 => "good",
                2 => "none: built by hand",
                _ => "not checked",
            }
        );
        show_time(env);
        if let Some(r) = env.ks.store_report() {
            say!(env, "Key store      {}", store_text(&r));
        }
        say!(env, "Secure chip    {}", chip());
        let s = &env.d.sc_hsm.state;
        let (so, user) = (
            Tries(s.so_pin_hash.is_some(), s.so_pin_retry_count),
            Tries(s.user_pin_hash.is_some(), s.pin_retry_count),
        );
        say!(env, "Officer's PIN  {so}");
        say!(env, "User's PIN     {user}");
        #[cfg(feature = "w72")]
        w72_pin(env);
        let backup = env.d.sc_hsm.state.dkek.is_ready();
        say!(
            env,
            "Backup key     {}",
            if backup { "set" } else { "none: SP makes one" }
        );
        let n = self.keys(env).count();
        say!(env, "Keys           {n}");
        say!(
            env,
            "Who has it     {}",
            if self.ours {
                "this port, until LO"
            } else {
                "the PC"
            }
        );
        Ok(())
    }

    /// Asking restarts the W72, which costs nothing: it keeps no session of
    /// the host's.
    pub(super) fn w72_status(&mut self, env: &mut Env<'_>) -> Yes {
        #[cfg(not(feature = "w72"))]
        {
            let _ = env;
            return Err(NO_W72);
        }
        #[cfg(feature = "w72")]
        {
            let on = switches().map_or(true, |s| s.w72_on);
            say!(
                env,
                "Its power      {} (switch 6)",
                if on { "on" } else { "off" }
            );
            w72_pin(env);
            let r = chip_key::handle_extras(&env.d.sc_hsm.state, 0);
            let &[pairing, cycle, a, b] = &r.data[..] else {
                say!(env, "The chip       DOES NOT ANSWER");
                return Ok(());
            };
            say!(
                env,
                "The chip       {}",
                match pairing {
                    0 => "answers, and isn't tied to a box yet: WP",
                    1 => "answers, and is tied to this box or another",
                    2 => "LOST its key for the link: it was locked after WP",
                    _ => "BROKEN: its secure part doesn't start",
                }
            );
            let locked = crate::secure_chip::w72::closed(cycle);
            say!(
                env,
                "Its debug port {}",
                if locked {
                    "closed"
                } else {
                    "OPEN: for tests only"
                }
            );
            say!(env, "Its firmware   {}", u16::from_be_bytes([a, b]));
            Ok(())
        }
    }

    pub(super) fn w72_pair(&mut self, env: &mut Env<'_>) -> Yes {
        #[cfg(not(feature = "w72"))]
        {
            let _ = env;
            return Err(NO_W72);
        }
        #[cfg(feature = "w72")]
        {
            say!(
                env,
                "This gives the W72 a key for the link, in clear on the board's own wires."
            );
            say!(
                env,
                "Lock the W72 first: locking it later loses the link and every key in it."
            );
            let l = question("TIE W72 TO BOX?", b"Once. Lock the", "W72 before this", "");
            self.link
                .ask(env, &l, [0x80, 0x54, 0x69, 1], &[], None)
                .map_err(|no| match no {
                    No::Sw(0x6985) => No::Say("that W72 is tied already, or not locked (WS)"),
                    No::Sw(chip_key::SW_NO_CHIP) => No::Say("the W72 doesn't answer (WS)"),
                    no => no,
                })?;
            say!(
                env,
                "Next: switch 7 on, and NP gives the W72 a PIN of its own."
            );
            Ok(())
        }
    }

    pub(super) fn log_in(&mut self, env: &mut Env<'_>) -> Yes {
        let p2 = self.input.choose(
            env,
            "USER or OFFICER",
            Some("USER"),
            &[("USER", 0x81), ("OFFICER", 0x88)],
        )?;
        if (p2 == 0x81 && env.user()) || (p2 == 0x88 && env.officer()) {
            say!(env, "Already logged in.");
            return Ok(());
        }
        self.link.pins(env, [0, 0x20, 0, p2], &[])?;
        say!(
            env,
            "The PC has to wait until LO, or 10 minutes without a key here."
        );
        Ok(())
    }

    pub(super) fn log_out(&mut self, env: &mut Env<'_>) -> Yes {
        self.leave(env);
        Ok(())
    }

    pub(super) fn clock(&mut self, env: &mut Env<'_>) -> Yes {
        let text = self.input.rest();
        if text.is_empty() {
            show_time(env);
            return Ok(());
        }
        let t = Date::parse(&text)
            .and_then(|d| d.seconds())
            .filter(|t| (EARLIEST..LIMIT).contains(t))
            .ok_or(No::Say("write it like CK 2027-01-31 13:05, in UTC"))?;
        // Certificates are only as true as their dates.
        if env.d.sc_hsm.state.so_pin_hash.is_some() && !(self.ours && env.officer()) {
            return Err(No::Say("log in first: LI OFFICER"));
        }
        let d = Date::of(t);
        approve(
            env,
            &question(
                "SET THE CLOCK?",
                &[],
                &line16(format_args!("{d}")),
                &line16(format_args!("{:02}:{:02} UTC", d.hour, d.minute)),
            ),
        )?;
        // Waiting for the press has taken a moment: what was approved counts.
        match env.port.set_utc(t) {
            Some(true) => {}
            Some(false) => say!(env, "This box forgets it when the power goes."),
            None => return Err(No::Say("the clock doesn't run")),
        }
        show_time(env);
        self.record(env, b'S', *b"CK", 0x9000);
        Ok(())
    }

    pub(super) fn show_log(&mut self, env: &mut Env<'_>) -> Yes {
        let n = self.input.number_or(env, 20, 1..=1000)?;
        let Env { port, ks, .. } = env;
        let mut some = false;
        self.log.newest(*ks, n as usize, |e| {
            some = true;
            let _ = writeln!(Out(&mut **port), "{}", Told(e));
            if port.cancelled() {
                return Err(No::Cancelled);
            }
            Ok(())
        })?;
        if !some {
            say!(env, "It is empty.");
        }
        Ok(())
    }

    pub(super) fn health(&mut self, env: &mut Env<'_>) -> Yes {
        if let Some(r) = env.ks.store_report() {
            say!(env, "Key store      {}", store_text(&r));
        }
        say!(env, "Secure chip    {}", chip());
        let Some(h) = env.ks.storage_health() else {
            say!(env, "This box keeps one copy of its keys.");
            return Ok(());
        };
        // Family 6 keeps its keys on the 64 MB flash, the other boards inside
        // the chip.
        #[cfg(feature = "stm32h7s3")]
        say!(
            env,
            "64 MB flash    {}",
            if h.main_lost {
                "FAULT, or behind"
            } else {
                FULL
            }
        );
        let lock = switches().map(|s| s.backup_lock);
        for (i, name) in ["A", "B"].iter().enumerate() {
            let state = match (h.chip_ok[i], lock) {
                (true, _) => FULL,
                (_, Some(true)) => "behind, or FAULT (the backup lock is on)",
                (_, Some(false)) => "FAULT",
                (_, None) => "FAULT, or behind (is the backup lock on?)",
            };
            say!(env, "Backup {name}       {state}");
        }
        if let Some(on) = lock {
            say!(
                env,
                "Backup lock    {} (switch 8)",
                if on { "on" } else { "off" }
            );
        }
        #[cfg(feature = "stm32h7s3")]
        wear(env);
        say!(env, "Since power-up {} places mended", h.repairs());
        if h.unrepaired > 0 {
            say!(
                env,
                "               {} places that no copy could mend",
                h.unrepaired
            );
        }
        if h.chip_errors > 0 {
            say!(
                env,
                "               {} failed writes to a backup",
                h.chip_errors
            );
        }
        Ok(())
    }

    pub(super) fn repair(&mut self, env: &mut Env<'_>) -> Yes {
        say!(env, "Checking every copy ...");
        self.link.call(env, [0x80, 0x54, 0x48, 1], &[])?;
        self.health(env)
    }

    pub(super) fn open_degraded(&mut self, env: &mut Env<'_>) -> Yes {
        if env
            .ks
            .store_report()
            .map_or(true, |r| r.state != StoreState::Refused)
        {
            return Err(No::Say("only for a key store that was refused (see HL)"));
        }
        let l = question("OPEN OLD STORE?", b"READ ONLY", "", "");
        approve(env, &l)?;
        self.link
            .call(env, [0x80, 0x54, 0x4F, 0], b"OPEN-DEGRADED")?;
        say!(env, "It is open to read only. Everybody is logged out.");
        Ok(())
    }

    pub(super) fn accept(&mut self, env: &mut Env<'_>) -> Yes {
        let r = env
            .ks
            .store_report()
            .filter(|r| r.state == StoreState::Degraded && matches!(r.reason, 4 | 5))
            .ok_or(No::Say(
                "only for an older key store that OD has opened (see HL)",
            ))?;
        say!(
            env,
            "This key store is {} changes older than the box remembers.",
            r.lost
        );
        say!(
            env,
            "They are lost for good: keys made since, and PINs changed since."
        );
        say!(
            env,
            "A box that somebody set back on purpose looks the same."
        );
        self.input.confirm(env, "ACCEPT")?;
        let mut data: heapless::Vec<u8, 32> = heapless::Vec::new();
        let _ = data.extend_from_slice(b"ACCEPT-STORE-V2");
        let _ = data.extend_from_slice(&r.lost.to_be_bytes());
        let lost = line16(format_args!("{} changes", r.lost));
        let l = question("ACCEPT OLD STORE", b"AND LOSE", &lost, "");
        approve(env, &l)?;
        self.link.call(env, [0x80, 0x54, 0x53, 0], &data)?;
        say!(env, "Everybody is logged out.");
        Ok(())
    }

    pub(super) fn format(&mut self, env: &mut Env<'_>) -> Yes {
        say!(
            env,
            "This WIPES every key, certificate and user PIN. The officer's PIN stays."
        );
        self.input.confirm(env, "WIPE")?;
        let l = question("WIPE ALL KEYS?", b"Start an empty", "key store", "");
        approve(env, &l)?;
        self.link
            .call(env, [0x80, 0x54, 0x4E, 0], b"FORMAT-STORE-V2")
            .map_err(|no| match no {
                No::Sw(0x6982) => No::Say("log in first: LI OFFICER"),
                no => no,
            })?;
        say!(env, "The key store is empty. SU sets the box up.");
        Ok(())
    }

    pub(super) fn no_firmware(&mut self, _: &mut Env<'_>) -> Yes {
        Err(No::Say("new firmware goes in over USB, not over this port"))
    }

    pub(super) fn no_wipe(&mut self, _: &mut Env<'_>) -> Yes {
        Err(No::Say(
            "a full wipe takes the ZEROISE switch and APPROVE on the box",
        ))
    }
}

#[cfg(not(feature = "w72"))]
const NO_W72: No = No::Say("this firmware was built without the part for the W72");

#[cfg(feature = "w72")]
fn w72_pin(env: &mut Env<'_>) {
    let s = &env.d.sc_hsm.state.w72;
    let (tries, chosen) = (Tries(s.set, s.tries), s.chosen());
    say!(env, "W72's PIN      {tries}");
    say!(
        env,
        "Switch 7       {}",
        if chosen {
            "on: the user's PIN is the W72's"
        } else {
            "off: the user's PIN is the main chip's"
        }
    );
}

/// How worn the memories are, as last recorded.
#[cfg(feature = "stm32h7s3")]
fn wear(env: &mut Env<'_>) {
    use crate::storage::health_log as log;
    let Some(chips) = env.ks.wear() else {
        say!(
            env,
            "Wear           not recorded yet: a few minutes after the start"
        );
        return;
    };
    for (name, c) in ["64 MB flash ", "Backup A    ", "Backup B    "]
        .iter()
        .zip(chips)
    {
        say!(
            env,
            "Wear {name}{}% of its life used, {} bad places",
            c.used,
            c.bad
        );
        if c.warning & (log::LOW_SPARE | log::UNRELIABLE) != 0 {
            say!(
                env,
                "               REPLACE THIS CHIP SOON. Back up your keys (BK)"
            );
        }
    }
}

fn show_time(env: &mut Env<'_>) {
    match env.port.utc() {
        Some(t) => say!(env, "Clock          {:#} UTC", Date::of(t)),
        None => say!(env, "Clock          NOT SET (CK)"),
    }
}
