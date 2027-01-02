//! The front panel of a board that has one ("Large" rev C): a small text
//! screen, the lights beside the APPROVE buttons, and DIP switches.
//!
//! A board without one never calls [`install`]; everything here then does
//! nothing, and there is no zeroise.
//!
//! Thread mode only: that is where commands run and buttons are waited for.

use super::screen::Lines;
use crate::display_snapshot::{algo, OpState};
use core::fmt::Write;

/// Switches behind the light chip, which may not answer.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Switches {
    /// The backup chips' write-protect pins are low.
    pub backup_lock: bool,
    /// The W72 has power.
    pub w72_on: bool,
    /// The user PIN is the W72's own (`sc_hsm::w72_pin`).
    pub pin_to_w72: bool,
}

/// The debug lights, one bit each: what is wrong.  Never anything that
/// comes from a key or a PIN.
pub const SELF_TEST: u8 = 1;
pub const KEY_STORE: u8 = 2;
/// The backup is missing, broken or behind.
pub const BACKUP_A: u8 = 4;
pub const BACKUP_B: u8 = 8;
/// The same for the flash, where it holds the key store (family 6).
pub const FLASH: u8 = 16;
/// All of the above; the rest are dark, but see `port::marker`.
pub const ERRORS: u8 = SELF_TEST | KEY_STORE | BACKUP_A | BACKUP_B | FLASH;

pub trait Panel {
    /// The ZEROISE ARM switch is on.  Must not depend on anything that is
    /// plugged in.
    fn armed(&mut self) -> bool;
    fn switches(&mut self) -> Option<Switches>;
    /// The lights beside both APPROVE buttons.  `false`: not known to be
    /// as asked.  Asking for what is already so costs nothing.
    fn approve_light(&mut self, on: bool) -> bool;
    /// What the debug lights show from now on ([`ERRORS`]).  The board sends
    /// it through `port::marker::stamp`, with the APPROVE light.
    fn errors(&mut self, errors: u8);
    /// Draw these lines, if they aren't there already.
    fn show(&mut self, lines: &Lines);
    /// The same where only a line or two change, as fast as it goes.
    fn update(&mut self, lines: &Lines) {
        self.show(lines);
    }
    /// The keys that look closed ([`super::keypad::scan`]).  `None`: a panel
    /// without keys.
    fn keys(&mut self) -> Option<u32> {
        None
    }
}

type Fitted = Option<&'static mut (dyn Panel + Send)>;

#[derive(Default)]
struct Front {
    panel: Fitted,
    asking: Option<Lines>,
}

#[cfg(not(test))]
mod slot {
    use super::Front;
    use core::cell::UnsafeCell;
    use core::sync::atomic::{AtomicBool, Ordering};

    struct Slot {
        taken: AtomicBool,
        front: UnsafeCell<Front>,
    }
    // SAFETY: `with` hands out the contents only while it holds `taken`.
    unsafe impl Sync for Slot {}
    static SLOT: Slot = Slot {
        taken: AtomicBool::new(false),
        front: UnsafeCell::new(Front {
            panel: None,
            asking: None,
        }),
    };

    /// The lock only makes a call from the wrong place harmless.  Never nest.
    pub(super) fn with<R>(f: impl FnOnce(&mut Front) -> R) -> R {
        while SLOT.taken.swap(true, Ordering::Acquire) {
            core::hint::spin_loop();
        }
        // SAFETY: the lock is held, so this is the only reference.
        let r = f(unsafe { &mut *SLOT.front.get() });
        SLOT.taken.store(false, Ordering::Release);
        r
    }
}

#[cfg(test)]
mod slot {
    use super::Front;
    extern crate std;
    std::thread_local!(static PANEL: core::cell::RefCell<Front> = core::cell::RefCell::new(Front::default()));
    pub(super) fn with<R>(f: impl FnOnce(&mut Front) -> R) -> R {
        PANEL.with(|p| f(&mut p.borrow_mut()))
    }
}

pub fn install(panel: &'static mut (dyn Panel + Send)) {
    slot::with(|f| f.panel = Some(panel));
}

pub fn fitted() -> bool {
    slot::with(|f| f.panel.is_some())
}

/// Zeroise is armed: nothing may be approved, and commands are refused.
pub fn armed() -> bool {
    slot::with(|f| f.panel.as_mut().is_some_and(|p| p.armed()))
}

pub fn switches() -> Option<Switches> {
    slot::with(|f| f.panel.as_mut().and_then(|p| p.switches()))
}

pub fn approve_light(on: bool) {
    slot::with(|f| f.panel.as_mut().map(|p| p.approve_light(on)));
}

pub fn errors(errors: u8) {
    slot::with(|f| {
        if let Some(p) = &mut f.panel {
            p.errors(errors & ERRORS)
        }
    });
}

pub fn show(lines: &Lines) {
    slot::with(|f| {
        if let Some(p) = &mut f.panel {
            p.show(lines)
        }
    });
}

pub fn update(lines: &Lines) {
    slot::with(|f| {
        if let Some(p) = &mut f.panel {
            p.update(lines)
        }
    });
}

pub fn keys() -> Option<u32> {
    slot::with(|f| f.panel.as_mut().and_then(|p| p.keys()))
}

/// What the next commands ask a press for, in place of [`ask`]'s own text;
/// `None`: that again.
pub fn ask_with(text: Option<Lines>) {
    slot::with(|f| f.asking = text);
}

pub fn asking() -> Option<Lines> {
    slot::with(|f| f.asking.clone())
}

/// Say on the screen what is waiting for a press.
pub fn ask() {
    if !fitted() {
        return;
    }
    if let Some(l) = asking() {
        return show(&l);
    }
    let mut l = Lines::default();
    let _ = l[0].push_str("PRESS APPROVE TO");
    // Published just before the command runs.  Commands that the display
    // doesn't follow leave the one before there, which is over.
    let a = crate::display_snapshot::read().map(|s| s.activity);
    match a.filter(|a| a.state == OpState::InProgress) {
        Some(a) => {
            let _ = l[1].push_str(a.op.name());
            if a.key_ref != 0 {
                let _ = write!(l[2], "Key {}", a.key_ref);
            }
            let _ = l[3].push_str(algo::name(a.algo));
        }
        None => {
            // Exports of key shares, firmware updates, ...
            let _ = l[1].push_str("Do something");
            let _ = l[2].push_str("special: check");
            let _ = l[3].push_str("your PC first");
        }
    }
    show(&l);
}
