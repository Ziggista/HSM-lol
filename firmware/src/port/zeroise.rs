//! Zeroise: wipe every key, with a switch and a button and no PC.
//!
//! 1. The ZEROISE ARM switch goes on.  From then on nothing can be approved
//!    and every command is refused.
//! 2. APPROVE is let go, pressed, and held for [`HOLD_S`] seconds
//!    ([`Arming`]).  Letting go, or turning the switch off, stops it.
//! 3. A mark goes into flash ([`request`]) and the chip restarts, so that no
//!    key is in use any more.
//! 4. The next start finds the mark before it opens the key store, and
//!    erases ([`wipe`]).  Every copy is read back.
//! 5. Only when nothing is left does the mark go ([`finish`]).  A power cut
//!    or a memory chip that refuses only delays the wipe: each start
//!    carries on with it, and until it is done there is no USB.
//!
//! Keys on a memory chip can only be read by this very processor, but it
//! would still read them, so a copy left behind is a wipe that has failed.
//!
//! On family 6 the backup lock doesn't stop a wipe.  Every key there is
//! encrypted under a random store key that only the secure chip holds, so
//! once that is overwritten a locked copy opens for nobody, this board
//! included.  The box says so, keeps the mark, and erases the copies too as
//! soon as the lock goes off.

use super::flash::{PageFlash, PAGE, QUAD};
use super::screen::{lines, Line, Lines};
use crate::presence::Press;
use crate::storage::mirror::{M95p, SpiPort, Wiped};
use core::fmt::Write;
use pico2hsm_u5boot::{map, outside};

/// How long APPROVE has to be held.
pub const HOLD_S: u64 = 10;

// ─── Switch and button ───────────────────────────────────────────────────────

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Step {
    /// The switch is off.
    Off,
    /// Armed, but the backup lock is on, so holding APPROVE does nothing.
    Locked,
    /// Armed: a press starts the countdown (once `true`; before that the
    /// button has yet to be seen released).
    Armed(bool),
    /// Seconds to go.
    Counting(u8),
    /// Wipe.
    Go,
}

/// Fed with samples of the switches and the button, a few milliseconds
/// apart.
#[derive(Default)]
pub struct Arming {
    press: Press,
    /// When the hold began.
    since: Option<u64>,
    /// Samples in a row that saw the button up during the hold.
    up: u8,
    last: u64,
}

impl Arming {
    /// Samples further apart than this say nothing about the time between.
    const GAP_MS: u64 = 400;

    pub fn step(&mut self, now_ms: u64, armed: bool, locked: bool, down: bool) -> Step {
        let gap = now_ms.saturating_sub(self.last) > Self::GAP_MS;
        self.last = now_ms;
        if !armed || locked || gap {
            *self = Arming {
                last: now_ms,
                ..Default::default()
            };
            return match (armed, locked) {
                (false, _) => Step::Off,
                (true, true) => Step::Locked,
                (true, false) => Step::Armed(false),
            };
        }
        let Some(since) = self.since else {
            if self.press.sample(down) {
                (self.since, self.up) = (Some(now_ms), 0);
                return Step::Counting(HOLD_S as u8);
            }
            return Step::Armed(self.press.live());
        };
        self.up = if down { 0 } else { self.up + 1 };
        if self.up >= Press::STABLE {
            (self.since, self.press) = (None, Press::default());
            return Step::Armed(false);
        }
        let left = (HOLD_S * 1000).saturating_sub(now_ms - since);
        if left == 0 && down {
            return Step::Go;
        }
        Step::Counting(left.div_ceil(1000).max(1) as u8)
    }
}

pub fn text(step: Step) -> Lines {
    match step {
        Step::Off => Lines::default(),
        Step::Locked => lines([
            "ZEROISE ARMED",
            "Backups locked:",
            "turn switch 8",
            "off first",
        ]),
        Step::Armed(_) => lines([
            "ZEROISE ARMED",
            "Hold APPROVE to",
            "wipe ALL keys.",
            "Or switch 5 off",
        ]),
        Step::Counting(s) => {
            let mut l = lines(["WIPING ALL KEYS", "", "", "Let go to stop"]);
            let _ = write!(l[1], "in {s} s");
            l
        }
        Step::Go => lines(["WIPING ALL KEYS", "", "Can't be stopped", "Keep USB in"]),
    }
}

// ─── The mark ────────────────────────────────────────────────────────────────

/// The page of the mark, in the main chip.
const MARK: u32 = if cfg!(feature = "stm32h7s3") {
    outside::WIPE
} else {
    map::WIPE
};
const MARK_AT: u32 = MARK * PAGE;

/// A confirmed wipe.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Job {
    /// The secure chip answered this device, so it has to be wiped too.
    pub secure_chip: bool,
}

fn mark(job: Job) -> [u8; QUAD] {
    let mut m = *b"P2HSM ZEROISE \0\0";
    m[14] = job.secure_chip.into();
    m[15] = !m[14];
    m
}

fn blank(flash: &dyn PageFlash, page: u32) -> bool {
    let mut b = [0u8; 256];
    (0..PAGE / 256)
        .all(|i| flash.read(page * PAGE + 256 * i, &mut b) && b.iter().all(|&x| x == 0xFF))
}

fn erase(flash: &dyn PageFlash, page: u32) -> bool {
    blank(flash, page) || (flash.erase(page) && blank(flash, page))
}

/// The wipe that is due, if any.  A mark cut short in the writing is none:
/// the countdown has to be done again.
pub fn requested(flash: &dyn PageFlash) -> Option<Job> {
    let mut m = [0u8; QUAD];
    if !flash.read(MARK_AT, &mut m) {
        return None;
    }
    [false, true]
        .map(|secure_chip| Job { secure_chip })
        .into_iter()
        .find(|&j| mark(j) == m)
}

/// Make it due.
pub fn request(flash: &dyn PageFlash, job: Job) -> bool {
    erase(flash, MARK) && flash.program(MARK_AT, &mark(job)) && requested(flash) == Some(job)
}

/// Nothing is left: take the mark away.
pub fn finish(flash: &dyn PageFlash) -> bool {
    erase(flash, MARK)
}

// ─── The wipe ────────────────────────────────────────────────────────────────

/// A big memory chip that this firmware never writes to.  Something else
/// may have, so it is looked at, and erased unless it is blank.
pub trait Bulk {
    /// Its size, if it answers.
    fn probe(&mut self) -> Option<u32>;
    fn read(&mut self, at: u32, buf: &mut [u8]) -> bool;
    /// Start to erase all of it.
    fn erase(&mut self) -> bool;
    fn busy(&mut self) -> bool;
    fn sleep_ms(&mut self, ms: u32);
}

/// Longest erase of 64 MB, with room to spare (data sheet: 1,000 s).
const BULK_ERASE_S: u32 = 1_500;

fn bulk_blank(b: &mut dyn Bulk, size: u32, each: &mut dyn FnMut(&Lines)) -> bool {
    let mut buf = [0u8; 4096];
    let l = lines([
        "WIPING ALL KEYS",
        "Keys are gone.",
        "Checking the",
        "64 MB flash",
    ]);
    (0..size / 4096).all(|i| {
        if i % 16 == 0 {
            each(&l);
        }
        buf[0] = 0;
        b.read(i * 4096, &mut buf) && buf.iter().all(|&x| x == 0xFF)
    })
}

/// `true`: it is blank now.
fn wipe_bulk(b: &mut dyn Bulk, each: &mut dyn FnMut(&Lines)) -> bool {
    let Some(size) = b.probe() else {
        return false;
    };
    if bulk_blank(b, size, each) {
        return true;
    }
    let l = lines([
        "WIPING ALL KEYS",
        "Keys are gone.",
        "64 MB flash: up",
        "to 17 minutes",
    ]);
    if !b.erase() {
        return false;
    }
    for _ in 0..BULK_ERASE_S * 4 {
        each(&l);
        if !b.busy() {
            break;
        }
        b.sleep_ms(250);
    }
    bulk_blank(b, size, each)
}

/// What there is to wipe.
pub struct Targets<'a, A: SpiPort, B: SpiPort> {
    pub flash: &'a dyn PageFlash,
    pub a: &'a mut M95p<A>,
    pub b: &'a mut M95p<B>,
    /// `true`: nothing is left in it.
    pub secure_chip: &'a mut dyn FnMut() -> bool,
    pub bulk: Option<&'a mut dyn Bulk>,
}

/// What [`Report::internal`] stands for.
const MAIN_NAME: &str = if cfg!(feature = "stm32h7s3") {
    "Flash "
} else {
    "Main "
};

/// What became of the NXP W72, which keeps no key itself: its keys are in the
/// key store, encrypted by it, and gone with that.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum W72 {
    /// It has forgotten this box too; or it has no power, and this firmware
    /// never gave it anything.
    Nothing,
    /// It has power, and this firmware can't talk to it.
    Untouched,
    /// It has no power or didn't answer, so it may still know the key that
    /// ties it to this box.
    NotReached,
}

/// How it went.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Report {
    /// Key store, PIN counters, binding and key pool on the main chip; on
    /// family 6, on the 64 MB flash.
    pub internal: bool,
    pub backups: [Wiped; 2],
    /// The secure chip is blank.
    pub secure_chip: bool,
    /// It has to be, as it was in use.
    pub secure_chip_used: bool,
    /// The big flash is blank; `None`: this board has none.
    pub bulk: Option<bool>,
    /// The secure chip has held this board's store key and holds it no
    /// more, so whatever is left on the memories can't be decrypted.
    /// Always `false` where the secure chip has no part in the encryption.
    pub unreadable: bool,
}

impl Report {
    /// Nothing is left that this firmware ever stored.
    pub fn complete(&self) -> bool {
        self.internal
            && self.backups == [Wiped::Yes; 2]
            && (self.secure_chip || !self.secure_chip_used)
    }

    /// Nothing is left but copies that nobody can read, and the backup lock
    /// is all that keeps them from being erased.
    pub fn waits_for_lock(&self) -> bool {
        self.internal
            && self.secure_chip
            && self.unreadable
            && !self.complete()
            && self
                .backups
                .iter()
                .all(|b| matches!(b, Wiped::Yes | Wiped::Locked))
    }

    pub fn text(&self, w72: W72) -> Lines {
        if self.complete() {
            let note = match (w72, self.bulk, self.secure_chip) {
                (W72::Untouched, ..) => "W72 NOT wiped",
                (W72::NotReached, ..) => "W72 not reached",
                (_, Some(false), _) => "64 MB NOT blank",
                (_, _, false) => "SE052F no answer",
                _ => "",
            };
            return lines(["ALL KEYS WIPED", note, "Now turn", "switch 5 off"]);
        }
        let mut l = lines(["WIPE NOT DONE", "", "", "Then APPROVE"]);
        let locked = self.backups.contains(&Wiped::Locked);
        // What is still there, shortest names that a person can look up.
        let mut left = Line::new();
        for (bad, name) in [
            (!self.internal, MAIN_NAME),
            (self.backups[0] != Wiped::Yes, "A "),
            (self.backups[1] != Wiped::Yes, "B "),
            (self.secure_chip_used && !self.secure_chip, "SE052F"),
        ] {
            if bad {
                let _ = left.push_str(name);
            }
        }
        l[1] = left;
        if self.secure_chip && self.unreadable {
            return lines([
                "KEYS DESTROYED",
                &l[1],
                if locked {
                    "Switch 8 off"
                } else {
                    "not erased yet"
                },
                match (locked, self.waits_for_lock()) {
                    (_, true) => "to erase copies",
                    (true, _) => "Then APPROVE",
                    _ => "APPROVE: retry",
                },
            ]);
        }
        let _ = l[2].push_str(if locked {
            "Switch 8 off."
        } else {
            "still has keys."
        });
        if !locked {
            l[3] = lines(["APPROVE: retry", "", "", ""])[0].clone();
        }
        l
    }
}

/// Erase everything and read it back.  `each` is called between steps, at
/// least every second or so, with what to show.
pub fn wipe<A: SpiPort, B: SpiPort>(
    job: Job,
    t: &mut Targets<'_, A, B>,
    each: &mut dyn FnMut(&Lines),
) -> Report {
    let now = text(Step::Go);
    let mut internal = true;
    for page in (map::STORE..map::WIPE).chain(map::KEYSTORE..map::END) {
        each(&now);
        internal &= erase(t.flash, page);
    }
    let backups = [t.a.wipe(|| each(&now)), t.b.wipe(|| each(&now))];
    each(&now);
    let secure_chip = (t.secure_chip)();
    let mut r = Report {
        internal,
        backups,
        secure_chip,
        secure_chip_used: job.secure_chip,
        bulk: None,
        unreadable: false,
    };
    // Last, as it can take long and never held a key of this firmware.
    if r.complete() {
        r.bulk = t.bulk.as_mut().map(|b| wipe_bulk(*b, each));
    }
    r
}

/// A memory of family 6.
pub trait Outside {
    /// Erase all that the key store ever used, and see that it is blank.
    fn wipe(&mut self, each: &mut dyn FnMut()) -> Wiped;
}

/// The same for a board that keeps its keys on three memories outside the
/// main chip (the flash, backup A, backup B).  The secure chip comes first:
/// its part of the store key is in no memory, so without it none of them can
/// be read any more.  `store_key_gone` asks it whether that is so now.
pub fn wipe_outside(
    job: Job,
    memories: [&mut dyn Outside; 3],
    secure_chip: &mut dyn FnMut() -> bool,
    store_key_gone: &mut dyn FnMut() -> bool,
    each: &mut dyn FnMut(&Lines),
) -> Report {
    let now = text(Step::Go);
    each(&now);
    let secure_chip = secure_chip();
    let unreadable = secure_chip && store_key_gone();
    let [flash, a, b] = memories.map(|m| m.wipe(&mut || each(&now)));
    Report {
        internal: flash == Wiped::Yes,
        backups: [a, b],
        secure_chip,
        secure_chip_used: job.secure_chip,
        bulk: None,
        unreadable,
    }
}

#[cfg(test)]
#[path = "zeroise_tests.rs"]
mod tests;
