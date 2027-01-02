//! Keys, PINs and backups: SU CP NP LK GK DK KP SP BK RS IK.

use super::paper::{self, SHARE};
use super::records;
use super::status::{in_w72, kind_name};
use super::term::{approve, say, send, Hex};
use super::x509::{day, Certificate};
use super::{line16, question, Cli, Env, No, Yes};
use crate::port::screen::lines;
use crate::protocol::sc_hsm::KeyMeta;
use crate::security::pq;
use pico2hsm_core::key::{KeyId, KeyType};
use pico2hsm_pqc::shamir;
use sha2::{Digest, Sha256};
use zeroize::{Zeroize, Zeroizing};

/// Blocks that `mldsa-ca.py` reads and writes too.
pub const SHARE_KEY: &str = "HSM SHARE KEY";
pub const SEALED: &str = "HSM SHARE";
pub const BACKUP: &str = "HSM KEY BACKUP";

const LAST_KEY: u32 = 0xFB;
const APPROVED_ONLY: bool = cfg!(feature = "approved-mode");

/// PAPER: shares on the box's screen.
fn paper_or_keys(cli: &mut Cli, env: &mut Env<'_>) -> Yes<bool> {
    if APPROVED_ONLY {
        say!(
            env,
            "This firmware only gives shares encrypted for another box or PC."
        );
        return Ok(false);
    }
    let paper = cli.input.choose(
        env,
        "Shares on PAPER, or as encrypted FILES",
        Some("PAPER"),
        &[("PAPER", true), ("FILES", false)],
    )?;
    if paper && env.desk.keys().is_none() {
        return Err(No::Say("paper shares need the box's own keys and screen"));
    }
    Ok(paper)
}

impl Cli {
    /// The keys that people made, in order of their numbers.
    pub(super) fn keys(&self, env: &Env<'_>) -> impl Iterator<Item = KeyMeta> {
        let mut all: heapless::Vec<KeyMeta, 64> = heapless::Vec::new();
        for m in &env.d.sc_hsm.state.key_index {
            let n = m.key_id & 0xFF;
            if (1..=LAST_KEY).contains(&n)
                && m.key_id == KeyId::sc_hsm(0, n as u8).0
                && m.key_type != KeyType::EfFile as u8
            {
                let _ = all.push(*m);
            }
        }
        all.sort_unstable_by_key(|m| m.key_id);
        all.into_iter()
    }

    pub(super) fn key(&self, env: &Env<'_>, n: u8) -> Yes<KeyMeta> {
        self.keys(env)
            .find(|m| m.key_id as u8 == n)
            .ok_or(No::Say("there is no key with that number (LK)"))
    }

    fn ask_key(&mut self, env: &mut Env<'_>) -> Yes<KeyMeta> {
        let n = self.input.number(env, "Key number", None, 1..=LAST_KEY)? as u8;
        self.note.0 = n;
        self.key(env, n)
    }

    fn free_number(&mut self, env: &mut Env<'_>) -> Yes<u8> {
        let free = (1..=LAST_KEY).find(|&n| self.key(env, n as u8).is_err());
        let n = self.input.number(env, "Key number", free, 1..=LAST_KEY)? as u8;
        self.note.0 = n;
        if self.key(env, n).is_ok() {
            return Err(No::Say("that number is taken"));
        }
        Ok(n)
    }

    pub(super) fn set_up(&mut self, env: &mut Env<'_>) -> Yes {
        let tries = self.input.number_or(env, 10, 1..=10)?;
        if env.d.sc_hsm.state.so_pin_hash.is_some() {
            say!(
                env,
                "This box is set up. Again WIPES its keys, certificates and PINs,"
            );
            say!(env, "and needs the officer's PIN.");
            self.input.confirm(env, "WIPE")?;
        } else {
            say!(
                env,
                "The officer's PIN is 16 characters, 0-9 and A-F. Write it down:"
            );
            say!(
                env,
                "without it nobody can help after a forgotten user PIN."
            );
            say!(env, "The user's PIN is 6 to 16 characters, 0-9 and A-F.");
        }
        self.link.pins(
            env,
            [0x80, 0x50, 0, 0],
            &[0x80, 2, 0, 1, 0x91, 1, tries as u8],
        )?;
        self.log.store_changed();
        say!(
            env,
            "The box is set up: {tries} wrong user PINs in a row block it."
        );
        say!(
            env,
            "Next: CK sets the clock, LI OFFICER and SP make the backup key,"
        );
        say!(env, "LI USER and GK make a key.");
        Ok(())
    }

    /// The PIN that is verified has to be the one for the chip with the key.
    pub(super) fn right_chip(&self, env: &Env<'_>, m: &KeyMeta) -> Yes {
        match (in_w72(m.algo), env.w72()) {
            (true, false) => Err(No::Say("that key is in the W72: switch 7 on, then LI")),
            (false, true) => Err(No::Say(
                "that key is in the main chip: switch 7 off, then LI",
            )),
            _ => Ok(()),
        }
    }

    pub(super) fn change_pin(&mut self, env: &mut Env<'_>) -> Yes {
        let p2 = self.input.choose(
            env,
            "USER or OFFICER",
            Some("USER"),
            &[("USER", 0x81), ("OFFICER", 0x88)],
        )?;
        self.link.pins(env, [0, 0x24, 1, p2], &[])
    }

    pub(super) fn new_pin(&mut self, env: &mut Env<'_>) -> Yes {
        self.link.pins(env, [0, 0x2C, 2, 0x81], &[])
    }

    pub(super) fn list_keys(&mut self, env: &mut Env<'_>) -> Yes {
        let mut n = 0;
        for m in self.keys(env) {
            n += 1;
            let key = m.key_id as u8;
            say!(env, "{key:3}  {}", kind_name(m.key_type, m.algo));
            match records::load_cert(env.ks, key, &mut self.issuer) {
                Ok(true) => {
                    if let Some(c) = Certificate::read(&self.issuer) {
                        let what = match (c.ca, c.issuer == c.subject) {
                            (true, true) => "root CA",
                            (true, false) => "sub CA",
                            _ => "certificate",
                        };
                        say!(env, "     {what} {}, to {}", c.subject, day(c.to));
                        say!(env, "     key code {}", Hex(&c.key.code(), 0));
                    }
                }
                Ok(false) => {}
                Err(no) => say!(env, "     {no}"),
            }
            if env.port.cancelled() {
                return Err(No::Cancelled);
            }
        }
        if n == 0 {
            say!(env, "No keys yet.");
        }
        Ok(())
    }

    pub(super) fn make_key(&mut self, env: &mut Env<'_>) -> Yes {
        let n = self.free_number(env)?;
        if env.w72() {
            return self.make_w72_key(env, n);
        }
        let kind = self.input.choose(
            env,
            "Kind: ML-DSA-87 or -65 to sign, ML-KEM-1024 or -768 to decrypt",
            Some("ML-DSA-87"),
            &[
                ("ML-DSA-87", 0xD8),
                ("ML-DSA-65", 0xD5),
                ("ML-KEM-1024", 0xDB),
                ("ML-KEM-768", 0xDA),
            ],
        )?;
        say!(env, "Making key {n} ...");
        self.forget_last();
        self.link.fill([0, 0x46, n, 0], &[0x5F, 0x29, 1, kind])?;
        self.link.run(env, Some(&mut self.out))?;
        say!(
            env,
            "Key {n} is there. Each use of it needs the APPROVE press (KP)."
        );
        if !env.d.sc_hsm.state.dkek.is_ready() {
            say!(
                env,
                "It has no backup: that takes SP (officer), then BK {n}."
            );
        }
        Ok(())
    }

    fn make_w72_key(&mut self, env: &mut Env<'_>, n: u8) -> Yes {
        say!(
            env,
            "Switch 7 is on, so key {n} is made in the W72, as ML-DSA-87."
        );
        say!(
            env,
            "It can NOT be backed up: for a CA that issues, never for a root."
        );
        self.forget_last();
        self.link.fill([0, 0x46, n, 0], &[0x5F, 0x29, 1, 0xDC])?;
        say!(env, "Look at the box. If it asks, press APPROVE.");
        self.link
            .run(env, Some(&mut self.out))
            .map_err(|no| match no {
                No::Sw(0x6581) => No::Say("no room: the box holds 4 keys of the W72"),
                No::Sw(0x6F10) => No::Say("the W72 doesn't answer (WS)"),
                No::Sw(0x6985) => No::Say("the W72 refuses: not tied to this box, or open (WS)"),
                no => no,
            })?;
        say!(
            env,
            "Key {n} is there. Each use of it needs the APPROVE press (KP)."
        );
        say!(env, "MR makes the request for the CA above it.");
        Ok(())
    }

    pub(super) fn delete_key(&mut self, env: &mut Env<'_>) -> Yes {
        let m = self.ask_key(env)?;
        self.right_chip(env, &m)?;
        let n = m.key_id as u8;
        let kind = kind_name(m.key_type, m.algo);
        say!(env, "Key {n}, {kind}, goes for good, with its certificate.");
        if records::load_cert(env.ks, n, &mut self.issuer) == Ok(true) {
            if let Some(c) = Certificate::read(&self.issuer) {
                say!(env, "It belongs to {}.", c.subject);
            }
        }
        self.input.confirm(env, "DELETE")?;
        let l = question(
            "DELETE KEY?",
            kind.as_bytes(),
            &line16(format_args!("Key {n}")),
            "",
        );
        approve(env, &l)?;
        self.link.call(env, [0, 0xE4, 2, 0], &[0xCC, n])?;
        records::delete_cert(env.ks, n).map(|_| ())
    }

    pub(super) fn key_press(&mut self, env: &mut Env<'_>) -> Yes {
        let m = self.ask_key(env)?;
        let n = m.key_id as u8;
        let off = self.input.choose(
            env,
            "APPROVE press for every use: ON or OFF",
            None,
            &[("ON", 0), ("OFF", 1)],
        )?;
        if off == 1 {
            say!(
                env,
                "Then a PC that is logged in can use this key without you."
            );
        }
        let l = question(
            if off == 1 {
                "NO PRESS FOR KEY"
            } else {
                "PRESS FOR KEY"
            },
            kind_name(m.key_type, m.algo).as_bytes(),
            &line16(format_args!("Key {n}")),
            "",
        );
        self.link.ask(env, &l, [0x80, 0x54, 0x65, n], &[off], None)
    }

    // ─── Backups ─────────────────────────────────────────────────────────────

    pub(super) fn split(&mut self, env: &mut Env<'_>) -> Yes {
        let n = self.input.number(
            env,
            "How many shares",
            Some(3),
            2..=shamir::MAX_SHARES.into(),
        )? as u8;
        let most = u32::from(n);
        let t = self
            .input
            .number(env, "How many of them restore it", Some(2), 2..=most)? as u8;
        let paper = paper_or_keys(self, env)?;
        let l = question(
            "NEW BACKUP KEY?",
            b"",
            &line16(format_args!("{n} shares,")),
            &line16(format_args!("{t} restore it")),
        );
        self.link
            .ask(env, &l, [0x80, 0x54, 0x61, 0], &[t, n], None)
            .map_err(|no| match no {
                No::Sw(0x6985) => No::Say("this box has a backup key already (ST)"),
                no => no,
            })?;
        for i in 1..=n {
            if paper {
                self.paper_share(env, i, n)?;
            } else {
                self.file_share(env, i, n)?;
            }
        }
        say!(env, "The backup key is set. BK backs up a key with it.");
        say!(
            env,
            "{t} of the {n} shares restore it on a new box (RS). Keep them apart."
        );
        Ok(())
    }

    fn paper_share(&mut self, env: &mut Env<'_>, i: u8, n: u8) -> Yes {
        say!(
            env,
            "Share {i} of {n} is for its holder's eyes only. The box shows it in two"
        );
        say!(
            env,
            "halves: DOWN and UP turn the page, ENTER on the second one is done."
        );
        paper::ready(
            env,
            &lines([
                &line16(format_args!("SHARE {i} OF {n}")),
                "Only its holder",
                "may look now.",
                "ENTER shows it",
            ]),
        )?;
        self.link.call(env, [0x80, 0x54, 0x62, i], &[])?;
        let mut share = Zeroizing::new([0u8; SHARE]);
        let whole = self.link.resp.len() == SHARE;
        if whole {
            share.copy_from_slice(&self.link.resp);
        }
        self.link.resp.zeroize();
        if !whole {
            return Err(No::Say("the share has an unknown form"));
        }
        paper::show(env, &share)
    }

    fn file_share(&mut self, env: &mut Env<'_>, i: u8, n: u8) -> Yes {
        say!(env, "Share {i} of {n}.");
        self.input.paste(
            env,
            "its holder's share key",
            &[SHARE_KEY],
            &mut self.pasted,
        )?;
        let print: [u8; 32] = Sha256::digest(&self.pasted).into();
        say!(env, "Its code is {}", Hex(&print[..16], 2));
        let l = lines([
            &line16(format_args!("GIVE SHARE {i} TO?")),
            &line16(format_args!("{}", Hex(&print[..8], 0))),
            &line16(format_args!("{}", Hex(&print[8..16], 0))),
            "Ask its holder",
        ]);
        approve(env, &l)?;
        self.link
            .call(env, [0x80, 0x54, 0x62, i], &self.pasted)
            .map_err(|no| match no {
                No::Sw(0x6985) => No::Say("that holder has a share already"),
                No::Sw(0x6A80) => No::Say("that is no share key"),
                no => no,
            })?;
        send(env, SEALED, &self.link.resp);
        Ok(())
    }

    pub(super) fn restore(&mut self, env: &mut Env<'_>) -> Yes {
        if env.d.sc_hsm.state.dkek.is_ready() {
            return Err(No::Say("this box has a backup key already (ST)"));
        }
        let paper = paper_or_keys(self, env)?;
        if !paper {
            self.link.call(env, [0x80, 0x54, 0x68, 2], &[])?;
            let print: [u8; 32] = Sha256::digest(&self.link.resp).into();
            say!(
                env,
                "Every holder encrypts their share for this key. Its code is on the"
            );
            say!(
                env,
                "box's screen too, and each of them has to check it with you."
            );
            say!(env, "{}", Hex(&print[..16], 2));
            send(env, SHARE_KEY, &self.link.resp);
            env.desk.show(&lines([
                "SHARE KEY CODE",
                &line16(format_args!("{}", Hex(&print[..8], 0))),
                &line16(format_args!("{}", Hex(&print[8..16], 0))),
                "",
            ]));
        }
        for i in 1..=u8::MAX {
            let done = if paper {
                let share = paper::read(env, i)?;
                self.link.call(env, [0x80, 0x54, 0x63, 0], &share[..])
            } else {
                self.input
                    .paste(env, "a share", &[SEALED], &mut self.pasted)?;
                self.link.call(env, [0x80, 0x54, 0x63, 1], &self.pasted)
            };
            let missing = self.link.resp.first().copied().unwrap_or(0);
            self.link.resp.zeroize();
            match done {
                Ok(()) if missing == 0 => break,
                Ok(()) => say!(env, "{missing} more to go."),
                // The ones before it still count.
                Err(No::Sw(0x6A80 | 0x6985)) => say!(
                    env,
                    "That share doesn't fit: another set's, twice the same, or not for this key."
                ),
                Err(no) => return Err(no),
            }
        }
        say!(
            env,
            "The backup key is back. IK brings keys in from their backups."
        );
        Ok(())
    }

    pub(super) fn back_up(&mut self, env: &mut Env<'_>) -> Yes {
        let m = self.ask_key(env)?;
        let n = m.key_id as u8;
        if in_w72(m.algo) {
            return Err(No::Say("a key in the W72 can't be backed up"));
        }
        if !env.d.sc_hsm.state.dkek.is_ready() {
            return Err(No::Say("no backup key yet: LI OFFICER, then SP"));
        }
        let l = question(
            "BACK UP KEY?",
            kind_name(m.key_type, m.algo).as_bytes(),
            &line16(format_args!("Key {n}")),
            "encrypted",
        );
        self.forget_last();
        self.link
            .ask(env, &l, [0x80, 0x72, n, 0x92], &[], Some(&mut self.out))?;
        self.label = Some(BACKUP);
        say!(
            env,
            "Keep this. It is of no use without the shares of the backup key."
        );
        send(env, BACKUP, &self.out);
        Ok(())
    }

    pub(super) fn import_key(&mut self, env: &mut Env<'_>) -> Yes {
        if !env.d.sc_hsm.state.dkek.is_ready() {
            return Err(No::Say("no backup key yet: LI OFFICER, then RS"));
        }
        let n = self.free_number(env)?;
        self.input
            .paste(env, "the key's backup", &[BACKUP], &mut self.pasted)?;
        self.link
            .call(env, [0x80, 0x74, n, 0x93], &self.pasted)
            .map_err(|no| match no {
                No::Sw(0x6A80) => {
                    No::Say("that backup is damaged, or was made with another backup key")
                }
                no => no,
            })?;
        say!(env, "Key {n} is there. IC brings in its certificate.");
        Ok(())
    }

    /// What went out last is about to be overwritten.
    pub(super) fn forget_last(&mut self) {
        self.label = None;
        self.out.clear();
    }
}
