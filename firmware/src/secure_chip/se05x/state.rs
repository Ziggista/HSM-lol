//! Which state of the key store outside the main chip is the newest one,
//! kept in the SE052F (`storage::vouched`; design: hsm-board-v6/se052f-state.md
//! on branch `main`).
//!
//! - The **counter** holds the number of the newest state.
//! - Two **slots** take turns.  The one for state `n` is slot `n % 2` and
//!   holds `n`, the root and the store key.
//! - The slot is written first and the counter raised after it.  Until the
//!   counter moves the other slot counts, so a power cut leaves the old
//!   state or the new one.

use super::*;

const SLOTS: u32 = OBJECTS + 1;
const FLOOR: u32 = OBJECTS + 3;
const SLOT_LEN: usize = 68;

impl<B: Bus> Se05x<B> {
    /// `Empty` on a chip that has none, `Refused` if the slot doesn't go
    /// with the counter.
    pub(super) fn newest_state(&mut self) -> Result<State, ChipError> {
        let number = self.counter()?;
        if number == 0 {
            return Err(ChipError::Empty);
        }
        match self.slot(number)? {
            Some(s) if s.number == number => Ok(s),
            // Wiped.
            Some(s) if s.number == 0 && *s.key == [0; 32] => Ok(State { number, ..s }),
            _ => Err(ChipError::Refused),
        }
    }

    pub(super) fn make_newest(&mut self, next: &State) -> Result<(), ChipError> {
        let now = self.counter()?;
        // The same slot as the state in force would overwrite it.
        if next.number <= now || (now > 0 && (next.number - now) % 2 == 0) {
            return Err(ChipError::Refused);
        }
        self.write_slot(next.number, Some(next))?;
        self.raise_counter(next.number)
    }

    /// Run at each start, and after the key changed.
    pub(super) fn overwrite_old_key(&mut self) -> Result<(), ChipError> {
        let now = self.newest_state()?;
        match self.slot(now.number + 1)? {
            Some(old) if old.key != now.key && *old.key != [0; 32] => {
                self.write_slot(now.number + 1, None)
            }
            _ => Ok(()),
        }
    }

    /// The counter stays.
    pub(super) fn overwrite_all_keys(&mut self) -> Result<(), ChipError> {
        for n in [0, 1] {
            if self.exists(SLOTS + n)? {
                self.write_slot(n, None)?;
                if !self.slot(n)?.is_some_and(|s| *s.key == [0; 32]) {
                    return Err(ChipError::Refused);
                }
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

    /// Second witness for the lowest accepted firmware version.
    pub(super) fn witness_version(&mut self, mine: u32) -> Result<(), ChipError> {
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
}

#[cfg(test)]
mod tests {
    extern crate std;
    use super::model::{Fault, Model};
    use super::*;
    use std::vec::Vec;

    fn keys() -> Keys {
        super::board_secrets(&[1; 32]).0
    }
    fn restart(c: Se05x<Model>) -> Se05x<Model> {
        let mut m = c.bus;
        m.fault = None;
        m.power_cycle();
        Se05x::new(m, keys(), true)
    }
    fn state(number: u32, key: u8) -> State {
        State {
            number,
            root: [number as u8; 32],
            key: Zeroizing::new([key; 32]),
        }
    }
    fn at(number: u32) -> Se05x<Model> {
        let mut c = Se05x::new(Model::new(), keys(), true);
        assert_eq!(c.newest_state(), Err(ChipError::Empty));
        c.take_over().unwrap();
        for n in 1..=number {
            c.make_newest(&state(n, 7)).unwrap();
        }
        c
    }

    #[test]
    fn a_cut_leaves_the_old_state_or_the_new_one() {
        for number in [0, 1, 2, 3] {
            let mut seen = Vec::new();
            for n in 0..12 {
                for f in [Fault::CutBefore(n), Fault::CutAfter(n)] {
                    let mut c = at(number);
                    c.bus.fault = Some(f);
                    let done = c.make_newest(&state(number + 1, 7)).is_ok();
                    let mut c = restart(c);
                    let is = c.newest_state();
                    let new = is == Ok(state(number + 1, 7));
                    let old = match number {
                        0 => is == Err(ChipError::Empty),
                        n => is == Ok(state(n, 7)),
                    };
                    assert!(new || old && !done, "{number} {f:?} {is:?}");
                    seen.push(new && !done);
                    // And it goes on from there.
                    let next = number + 1 + u32::from(new);
                    c.make_newest(&state(next, 7)).unwrap();
                    assert_eq!(c.newest_state(), Ok(state(next, 7)));
                }
            }
            assert!(seen.contains(&true) && seen.contains(&false));
        }
    }

    #[test]
    fn numbers_only_go_up_and_never_over_the_state_in_force() {
        let mut c = at(4);
        for n in [0, 3, 4, 6] {
            assert_eq!(c.make_newest(&state(n, 7)), Err(ChipError::Refused));
        }
        assert_eq!(c.newest_state(), Ok(state(4, 7)));
    }

    #[test]
    fn old_keys_go() {
        let mut c = at(3);
        c.make_newest(&state(4, 9)).unwrap();
        assert_eq!(*c.slot(3).unwrap().unwrap().key, [7; 32]);
        c.overwrite_old_key().unwrap();
        assert_eq!(*c.slot(3).unwrap().unwrap().key, [0; 32]);
        assert_eq!(c.newest_state(), Ok(state(4, 9)));
        c.overwrite_all_keys().unwrap();
        let s = restart(c).newest_state().unwrap();
        assert_eq!((s.number, s.root, *s.key), (4, [0; 32], [0; 32]));
    }

    #[test]
    fn older_firmware_is_noticed() {
        let mut c = at(1);
        for v in [7, 7, 9] {
            c.witness_version(v).unwrap();
        }
        assert_eq!(c.witness_version(8), Err(ChipError::Refused));
        let mut c = restart(c);
        assert_eq!(c.witness_version(8), Err(ChipError::Refused));
        c.witness_version(9).unwrap();
    }
}
