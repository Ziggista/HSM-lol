//! What the operator sees: the main light, the eight debug lights and the
//! screen.
//!
//! | Light | Meaning |
//! | --- | --- |
//! | One of the eight, steady | Its group passed |
//! | One of the eight, blinking | Its group failed |
//! | One of the eight, off | Not tested yet, or the light itself is dead |
//! | Main light, steady green | Everything passed |
//! | Main light, blinking green | The operator still has something to do |
//! | Main light, red | Something failed |
//! | Main light, blinking red | The light chip failed, so ignore the eight |

use crate::guide::Ask;
use crate::list::{Test, ALL, LIST, N};
use crate::{Fail, Outcome, Pass, Skip};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Verdict {
    Pass,
    /// Nothing failed, but something wasn't tested.
    Todo,
    Fail,
}
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Lamp {
    Off,
    Green,
    Red,
}

pub struct Results(pub [Outcome; N]);
impl Default for Results {
    fn default() -> Self {
        Results([Skip("not run yet"); N])
    }
}
pub type Lines = [[u8; 10]; 4];

impl Results {
    pub fn get(&self, t: Test) -> Outcome {
        self.0[t as usize]
    }
    pub fn set(&mut self, t: Test, o: Outcome) {
        self.0[t as usize] = o;
    }
    fn any(&self, f: impl Fn(Outcome) -> bool) -> bool {
        self.0.iter().any(|&o| f(o))
    }
    pub fn verdict(&self) -> Verdict {
        if self.any(|o| matches!(o, Fail(_))) {
            Verdict::Fail
        } else if self.any(|o| matches!(o, Skip(_))) {
            Verdict::Todo
        } else {
            Verdict::Pass
        }
    }
    /// The eight lights, 1 = lit.  `on` alternates to make them blink.
    pub fn eight(&self, on: bool) -> u8 {
        let mut bits = 0;
        for light in 0..8 {
            let of = || LIST.iter().zip(&self.0).filter(move |(i, _)| i.light == light).map(|(_, o)| *o);
            let lit = if of().any(|o| matches!(o, Fail(_))) { on } else { of().all(|o| o == Pass) };
            bits |= (lit as u8) << light;
        }
        bits
    }
    pub fn main(&self, on: bool) -> Lamp {
        let blink = |c| if on { c } else { Lamp::Off };
        match self.verdict() {
            Verdict::Pass => Lamp::Green,
            Verdict::Todo => blink(Lamp::Green),
            Verdict::Fail if matches!(self.get(Test::LightChip), Fail(_)) => blink(Lamp::Red),
            Verdict::Fail => Lamp::Red,
        }
    }
    /// The screen.  After a failure it names the failed tests, one after the
    /// other as `turn` counts up; otherwise it says what to do next.
    pub fn screen(&self, ask: Ask, turn: usize) -> Lines {
        let bad = || ALL.into_iter().filter(|&t| matches!(self.get(t), Fail(_)));
        let n = bad().count();
        if let Some(t) = bad().nth(turn.checked_rem(n).unwrap_or(0)) {
            return lines(["FAILED:", t.item().screen, "LOOK AT", t.item().part]);
        }
        match (self.verdict(), ask) {
            (Verdict::Pass, _) => lines(["", "ALL PASSED", "", ""]),
            (_, Ask::Nothing) => {
                let t = ALL.into_iter().find(|&t| matches!(self.get(t), Skip(_)));
                lines(["NOT TESTED", t.map_or("", |t| t.item().screen), "", ""])
            }
            _ => ask.words(),
        }
    }
}

pub fn lines(w: [&str; 4]) -> Lines {
    w.map(|w| {
        let mut l = [b' '; 10];
        for (a, b) in l.iter_mut().zip(w.bytes()) {
            *a = b;
        }
        l
    })
}

/// One moment of the show that the operator judges with their own eyes.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Look {
    pub main: Lamp,
    pub eight: u8,
    /// All white, or else the letters that are easy to mix up.
    pub white: bool,
}
/// The eight one by one, green; then all together, red; then all dark.
pub fn look(ms: u32) -> Look {
    let t = ms % 5000;
    match t {
        0..=2399 => Look { main: Lamp::Green, eight: 1 << (t / 300), white: false },
        2400..=3999 => Look { main: Lamp::Red, eight: 0xFF, white: true },
        _ => Look { main: Lamp::Off, eight: 0, white: false },
    }
}
pub const LOOK_WORDS: [&str; 4] = ["0O 1I 8B", "LIGHTS OK?", "PRESS: YES", "HOLD: NO"];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_light_never_claims_a_pass_it_did_not_see() {
        let mut r = Results::default();
        assert_eq!((r.verdict(), r.eight(true), r.main(false)), (Verdict::Todo, 0, Lamp::Off));
        for t in ALL {
            r.set(t, Pass);
        }
        for on in [false, true] {
            assert_eq!((r.verdict(), r.eight(on), r.main(on)), (Verdict::Pass, 0xFF, Lamp::Green));
        }
        for t in ALL {
            let bit = 1 << t.item().light;
            r.set(t, Skip(""));
            for on in [false, true] {
                assert_eq!((r.verdict(), r.eight(on)), (Verdict::Todo, !bit), "{t:?}");
            }
            assert_eq!(r.main(true), Lamp::Green);
            assert_eq!(r.main(false), Lamp::Off);
            r.set(t, Fail(""));
            assert_eq!((r.verdict(), r.eight(true), r.eight(false)), (Verdict::Fail, 0xFF, !bit));
            let steady = if t == Test::LightChip { Lamp::Off } else { Lamp::Red };
            assert_eq!((r.main(true), r.main(false)), (Lamp::Red, steady));
            assert_eq!(r.screen(Ask::Nothing, 7), lines(["FAILED:", t.item().screen, "LOOK AT", t.item().part]));
            r.set(t, Pass);
        }
    }

    #[test]
    fn several_failures_take_turns() {
        let mut r = Results::default();
        r.set(Test::W72, Fail(""));
        r.set(Test::BackupA, Fail(""));
        assert_ne!(r.screen(Ask::Look, 0), r.screen(Ask::Look, 1));
        assert_eq!(r.screen(Ask::Look, 0), r.screen(Ask::Look, 2));
    }

    #[test]
    fn the_show_lights_everything_and_darkens_everything() {
        let all: Vec<Look> = (0..5000).step_by(50).map(look).collect();
        for i in 0..8 {
            assert!(all.iter().any(|l| l.eight == 1 << i));
        }
        for main in [Lamp::Green, Lamp::Red, Lamp::Off] {
            assert!(all.iter().any(|l| l.main == main));
        }
        assert!(all.iter().any(|l| l.eight == 0xFF) && all.iter().any(|l| l.eight == 0));
        for w in LOOK_WORDS {
            assert!(w.len() <= 10);
        }
    }
}
