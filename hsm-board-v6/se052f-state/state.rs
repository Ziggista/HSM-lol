//! Family 6 prototype: which state of the outside flash is the newest one,
//! kept in the SE052F.  Design: `hsm-board-v6/se052f-state.md`.
//!
//! **A prototype for a PC.**  `run.sh` adds this file to a copy of the
//! family 5a driver and runs it against that driver's SE052F model.  It is
//! in no build.
//!
//! - A **counter** holds the number of the newest state.
//! - Two **slots** take turns.  The one for state `n` is slot `n % 2` and
//!   holds `n`, the root (a hash over everything the state consists of) and
//!   the store key.
//! - The slot is written first and the counter raised after it.  Until the
//!   counter moves the other slot counts, so a power cut leaves the old
//!   state or the new one.

use super::*;

const SLOTS: u32 = OBJECTS + 1;
const FLOOR: u32 = OBJECTS + 3;
const SLOT_LEN: usize = 68;

/// The newest state of the flash, as the chip vouches for it.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct State {
    pub number: u32,
    pub root: [u8; 32],
    /// Goes into every key that the flash is encrypted with.
    pub key: Secret,
}

impl<B: Bus> Se05x<B> {
    /// What the chip holds: `Empty` on a chip that has none, `Refused` if
    /// the slot doesn't go with the counter.
    pub fn state(&mut self) -> Result<State, ChipError> {
        let number = self.counter()?;
        if number == 0 {
            return Err(ChipError::Empty);
        }
        match self.slot(number)? {
            Some(s) if s.number == number => Ok(s),
            _ => Err(ChipError::Refused),
        }
    }

    /// Make `next` the newest state; its number is one above the last, or
    /// higher after a repair.  An error means unknown: ask [`state`](Self::state).
    pub fn commit(&mut self, next: &State) -> Result<(), ChipError> {
        let now = self.counter()?;
        // The same slot parity as the state in force would overwrite it.
        if next.number <= now || (now > 0 && (next.number - now) % 2 == 0) {
            return Err(ChipError::Refused);
        }
        self.write_slot(next.number, Some(next))?;
        self.raise_counter(next.number)
    }

    /// Overwrite an old store key in the slot that is not in force.  Run at
    /// each start, and right after the key changed.
    pub fn forget_old_key(&mut self) -> Result<(), ChipError> {
        let now = self.state()?;
        match self.slot(now.number + 1)? {
            Some(old) if old.key != now.key && *old.key != [0; 32] => {
                self.write_slot(now.number + 1, None)
            }
            _ => Ok(()),
        }
    }

    /// Wipe: no copy of the flash opens after this.  The counter stays.
    pub fn forget_all_keys(&mut self) -> Result<(), ChipError> {
        for n in [0, 1] {
            if self.exists(SLOTS + n)? {
                self.write_slot(n, None)?;
            }
        }
        Ok(())
    }

    fn slot(&mut self, number: u32) -> Result<Option<State>, ChipError> {
        let id = SLOTS + number % 2;
        if !self.exists(id)? {
            return Ok(None);
        }
        let a = self.send(Cmd::applet(READ, 0, 0).id(TAG_1, id))?.ok()?;
        let v: &[u8; SLOT_LEN] = a.find(TAG_1)?.try_into().map_err(|_| ChipError::Link)?;
        let mut s = State {
            number: u32::from_be_bytes([v[0], v[1], v[2], v[3]]),
            root: [0; 32],
            key: Secret::default(),
        };
        s.root.copy_from_slice(&v[4..36]);
        s.key.copy_from_slice(&v[36..]);
        Ok(Some(s))
    }

    fn write_slot(&mut self, number: u32, s: Option<&State>) -> Result<(), ChipError> {
        let mut v = Zeroizing::new([0u8; SLOT_LEN]);
        if let Some(s) = s {
            v[..4].copy_from_slice(&s.number.to_be_bytes());
            v[4..36].copy_from_slice(&s.root);
            v[36..].copy_from_slice(&s.key[..]);
        }
        let id = SLOTS + number % 2;
        let new = !self.exists(id)?;
        let mut cmd = Cmd::applet(WRITE, P1_BINARY, 0);
        if new {
            cmd = cmd.policy(&[(NO_SESSION, MAY_READ | MAY_WRITE)]);
        }
        cmd = cmd.id(TAG_1, id).tlv(TAG_2, &[0, 0]);
        if new {
            cmd = cmd.tlv(TAG_3, &[0, SLOT_LEN as u8]);
        }
        self.send(cmd.tlv(TAG_4, &v[..]))?.ok()?;
        Ok(())
    }

    /// Second witness for the lowest accepted firmware version.  The
    /// running firmware calls it with its own version before it opens
    /// anything: `Refused` if a newer one has run on this box.
    pub fn check_version(&mut self, mine: u32) -> Result<(), ChipError> {
        if !self.exists(FLOOR)? {
            self.send(
                Cmd::applet(WRITE, P1_COUNTER, 0)
                    .policy(&[(NO_SESSION, MAY_READ | MAY_WRITE)])
                    .id(TAG_1, FLOOR)
                    .tlv(TAG_2, &[0, 4]),
            )?
            .ok()?;
        }
        let a = self.send(Cmd::applet(READ, 0, 0).id(TAG_1, FLOOR))?.ok()?;
        let seen = a.find(TAG_1)?.try_into().map(u32::from_be_bytes);
        let seen = seen.map_err(|_| ChipError::Link)?;
        if mine < seen {
            return Err(ChipError::Refused);
        }
        if mine > seen {
            let up = Cmd::applet(WRITE, P1_COUNTER, 0).id(TAG_1, FLOOR);
            self.send(up.tlv(TAG_3, &mine.to_be_bytes()))?.ok()?;
        }
        Ok(())
    }

    /// Put NXP's published link keys back, so that another main chip can
    /// take this secure chip over.  Only after a wipe.
    pub fn let_go(&mut self) -> Result<(), ChipError> {
        if self.probe()? == KeySet::Factory {
            return Ok(());
        }
        for gate in Gate::ALL {
            if self.numbers(gate)?.last.is_some() {
                return Err(ChipError::Refused);
            }
        }
        self.forget_all_keys()?;
        self.link = None;
        let mut link = self.link_to(KEY_DOMAIN)?;
        let mut cmd = Cmd::applet(0xD8, KEY_VERSION, 0x81).bytes(&[KEY_VERSION]);
        for key in [&FACTORY_KEYS.enc, &FACTORY_KEYS.mac, &FACTORY_KEYS.dek] {
            cmd = cmd
                .bytes(&[0x88, 17, 16])
                .bytes(&scp03::block(&self.keys.dek, key))
                .bytes(&[3])
                .bytes(&scp03::block(key, &[1; 16])[..3]);
        }
        Self::exchange(&mut self.bus, &mut link, cmd)?.ok()?;
        match self.probe()? {
            KeySet::Factory => Ok(()),
            KeySet::Board => Err(ChipError::Refused),
        }
    }
}

// ─── The flash side, as small as the rules allow ─────────────────────────────

/// One committed change.  The real store keeps these in its journal.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Change {
    pub number: u32,
    /// Hash over the change and everything it brings: the sealed object, or
    /// a new binding block.
    pub what: [u8; 32],
}

/// `root(n) = SHA-256(label, root(n-1), n, what)`: each root stands for the
/// whole history, so two different states never share one.
pub fn chain(before: &[u8; 32], c: &Change) -> [u8; 32] {
    use sha2::{Digest, Sha256};
    let mut h = Sha256::new();
    h.update(b"hsm6 state");
    h.update(before);
    h.update(c.number.to_be_bytes());
    h.update(c.what);
    h.finalize().into()
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Verdict {
    /// Flash and chip agree.
    Good,
    /// The last change reached the flash but not the chip: commit it.
    Finish,
    /// The chip knows this many newer changes: an old copy.
    Old(u32),
    /// Same number, other content; or changes the chip never saw.
    Foreign,
}

/// Judge the flash.  `head`: its newest number and root.  `before`: the
/// root one change earlier.
pub fn judge(chip: &State, head: (u32, [u8; 32]), before: Option<[u8; 32]>) -> Verdict {
    let (number, root) = head;
    if number < chip.number {
        Verdict::Old(chip.number - number)
    } else if number == chip.number {
        if root == chip.root {
            Verdict::Good
        } else {
            Verdict::Foreign
        }
    } else if number - 1 == chip.number && before == Some(chip.root) {
        Verdict::Finish
    } else {
        Verdict::Foreign
    }
}
