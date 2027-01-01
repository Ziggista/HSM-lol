//! The steps that need the operator's hands.  All of them are watched at the
//! same time, in any order; the screen names the first one still open.

use crate::keys::{self, Places};
use crate::list::Test;
use crate::panel::{self, Lines};

/// What the wires say at one moment.
#[derive(Clone, Copy, Default, Debug)]
pub struct Now {
    /// From [`keys::scan`]; DIP switch 5 is in it.
    pub places: Places,
    /// APPROVE, on either board, is down.
    pub approve: bool,
    /// DIP switches 6, 7 and 8 are on.
    pub switch: [bool; 3],
    pub case: bool,
    /// A byte has come in from the SERIAL USB port.
    pub serial: bool,
    /// A computer has set up the PC USB port at high speed.
    pub pc: bool,
    /// The lights are going through [`panel::look`].
    pub looking: bool,
    /// Milliseconds, any start.
    pub ms: u32,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Ask {
    PullPlug,
    Look,
    /// So many keys are left; 0: only APPROVE.
    Keys(u32),
    /// DIP switches not yet seen both ways, bit 0 = switch 5.
    Flip(u8),
    /// Put them as the next start needs them.
    SetSwitches,
    Case,
    Pc,
    Reset,
    Cell,
    Nothing,
}

/// Holding APPROVE this long means "no".
pub const HOLD_MS: u32 = 2000;

#[derive(Default)]
pub struct Guide {
    /// Steps that passed, as [`Test::bit`]s.  Kept over a restart.
    pub done: u32,
    /// The operator said that the lights are wrong.  Kept as well.
    pub bad: u32,
    keys: Places,
    approve: bool,
    switches: [u8; 4],
    case: u8,
    plug: bool,
    last: Now,
    press: Option<(u32, bool)>,
}

impl Guide {
    pub fn new(done: u32, bad: u32) -> Self {
        Guide { done, bad, ..Default::default() }
    }
    fn has(&self, t: Test) -> bool {
        (self.done | self.bad) & t.bit() != 0
    }

    /// Call it every 10 to 20 ms.  Two equal looks in a row count, so a
    /// bouncing contact doesn't.
    pub fn tick(&mut self, n: Now) {
        let l = core::mem::replace(&mut self.last, n);
        self.button(&l, &n);
        if l.places == n.places {
            let p = n.places & keys::ALL;
            if p == keys::PLUG && l.approve && n.approve {
                self.plug = true;
                self.done |= Test::Keys.bit();
            } else {
                self.plug = false;
                if p.count_ones() == 1 {
                    self.keys |= p;
                }
            }
            let arm = n.places & keys::ARM != 0;
            self.switches[0] |= 1 << arm as u8;
        }
        for i in 0..3 {
            if l.switch[i] == n.switch[i] {
                self.switches[i + 1] |= 1 << n.switch[i] as u8;
            }
        }
        if l.case == n.case {
            self.case |= 1 << n.case as u8;
        }
        if self.keys == keys::ALL && self.approve {
            self.done |= Test::Keys.bit();
        }
        if self.switches == [3; 4] && self.set_right() {
            self.done |= Test::Switches.bit();
        }
        if self.case == 3 {
            self.done |= Test::CaseSwitch.bit();
        }
        if n.serial {
            self.done |= Test::SerialUsb.bit();
        }
        if n.pc {
            self.done |= Test::PcUsb.bit();
        }
    }

    fn button(&mut self, l: &Now, n: &Now) {
        if self.plug {
            self.press = None;
            return;
        }
        match (self.press, l.approve && n.approve, l.approve || n.approve) {
            (None, true, _) => self.press = Some((n.ms, n.looking)),
            (Some((from, looking)), held, touched) => {
                let long = n.ms.wrapping_sub(from) >= HOLD_MS;
                if looking && held && long && !self.has(Test::LightsSeen) {
                    self.bad |= Test::LightsSeen.bit();
                }
                if !touched {
                    self.press = None;
                    if !looking {
                        self.approve = true;
                    } else if !self.has(Test::LightsSeen) {
                        self.done |= Test::LightsSeen.bit();
                    }
                }
            }
            _ => {}
        }
    }

    /// 5 off, 6 on, 8 off: the W72 and the backup chips are tested again at
    /// each start.
    fn set_right(&self) -> bool {
        self.last.places & keys::ARM == 0 && self.last.switch[0] && !self.last.switch[2]
    }

    /// The first step still open.  The coin cell comes last, as it ends with
    /// the board unplugged.
    pub fn ask(&self) -> Ask {
        if self.plug {
            return Ask::PullPlug;
        }
        if !self.has(Test::LightsSeen) {
            return Ask::Look;
        }
        if !self.has(Test::Keys) {
            return Ask::Keys((keys::ALL & !self.keys).count_ones());
        }
        if !self.has(Test::Switches) {
            let open = (0..4).filter(|&i| self.switches[i] != 3).fold(0, |m, i| m | 1 << i);
            if open != 0 {
                return Ask::Flip(open);
            }
        }
        if !self.set_right() {
            return Ask::SetSwitches;
        }
        if !self.has(Test::CaseSwitch) {
            return Ask::Case;
        }
        if !self.has(Test::SerialUsb) || !self.has(Test::PcUsb) {
            return Ask::Pc;
        }
        if !self.has(Test::ResetButton) {
            return Ask::Reset;
        }
        if !self.has(Test::CoinCell) {
            return Ask::Cell;
        }
        Ask::Nothing
    }
}

impl Ask {
    pub fn words(self) -> Lines {
        let w = match self {
            Ask::PullPlug => ["TAKE OUT", "THE TEST", "PLUG", ""],
            Ask::Look => panel::LOOK_WORDS,
            Ask::Keys(0) => ["PRESS", "APPROVE", "ON THE", "KEY BOARD"],
            Ask::Keys(n) => {
                let mut l = panel::lines(["PRESS ALL", "20 KEYS", "   LEFT", ""]);
                l[2][0] = if n > 9 { b'0' + (n / 10) as u8 } else { b' ' };
                l[2][1] = b'0' + (n % 10) as u8;
                return l;
            }
            Ask::Flip(m) => {
                let mut l = panel::lines(["SWITCH", "", "ON AND OFF", ""]);
                for i in 0..4 {
                    if m >> i & 1 == 1 {
                        l[1][2 * i] = b'5' + i as u8;
                    }
                }
                return l;
            }
            Ask::SetSwitches => ["SET SWITCH", "5 OFF", "6 ON", "8 OFF"],
            Ask::Case => ["OPEN AND", "CLOSE THE", "CASE", ""],
            Ask::Pc => ["BOTH USB", "IN A PC", "RUN THE", "PC TEST"],
            Ask::Reset => ["PRESS", "RESET", "", ""],
            Ask::Cell => ["UNPLUG", "BOTH USB", "FOR 10", "SECONDS"],
            Ask::Nothing => [""; 4],
        };
        panel::lines(w)
    }
}

#[test]
fn the_screen_has_every_letter_it_needs() {
    use Ask::*;
    let asks = [PullPlug, Look, Keys(0), Keys(20), Keys(7), Flip(15), SetSwitches, Case, Pc, Reset, Cell];
    for c in asks.iter().flat_map(|a| a.words()).flatten() {
        assert!(c == b' ' || crate::font::glyph(c) != [0; 5], "no letter for {}", c as char);
    }
}
