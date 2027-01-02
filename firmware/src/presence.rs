//! The APPROVE button (feature `approve-button`).
//!
//! Every use of a private or secret key, every key export and entering
//! update mode wait for one press, so malware on the host that knows the
//! PIN still can't sign.  The security officer can turn it off for one key
//! (EXTRAS 65; PIV: touch policy "never" at generation), except for export.
//!
//! One press approves one operation: the button must first be seen
//! released, so a held or shorted button approves nothing.  The wait ends
//! after [`TIMEOUT_S`] or with the host session ([`SW_NOT_APPROVED`]).
//!
//! Button: GPIO 16 to ground.  Green light (three-copy board GPIO 17, Pico 2
//! GPIO 25) blinks while waiting; the red one (GPIO 18) flashes on refusal.
//!
//! A board with a front panel (`port::panel`) also has a light beside the
//! button: on exactly while a press would approve something.  And while its
//! ZEROISE ARM switch is on, nothing can be approved.

#[cfg(all(
    feature = "approve-button",
    not(any(feature = "pico2_4m", feature = "stm32u5a5", feature = "stm32h7s3"))
))]
compile_error!("approve-button: only the Pico 2 and RP2354A boards have the button");

/// Nobody pressed the button in time.
pub const SW_NOT_APPROVED: u16 = 0x6600;
pub const TIMEOUT_S: u64 = 30;

/// Presses that approved something since power-up, for the log.
pub static APPROVALS: core::sync::atomic::AtomicU32 = core::sync::atomic::AtomicU32::new(0);

/// Whether this build has the button.
pub const ENABLED: bool = cfg!(feature = "approve-button");

/// Wait for a press.  Builds without the button approve everything.
pub fn require() -> Result<(), u16> {
    #[cfg(all(feature = "approve-button", any(target_arch = "arm", test)))]
    if !pressed(None) {
        return Err(SW_NOT_APPROVED);
    }
    Ok(())
}

/// [`require`] with a text of its own on the screen.
#[cfg(any(port, test))]
pub fn require_saying(text: &crate::port::screen::Lines) -> Result<(), u16> {
    #[cfg(feature = "approve-button")]
    if !pressed(Some(text)) {
        return Err(SW_NOT_APPROVED);
    }
    let _ = text;
    Ok(())
}

/// Wait for a press unless the key's touch policy is "never".
pub fn require_for_key(touch_policy: u8) -> Result<(), u16> {
    if touch_policy == crate::security::key_policy::touch_policy::NEVER {
        Ok(())
    } else {
        require()
    }
}

/// Finds a press in samples of the button: released, then down, each for
/// [`Press::STABLE`] samples.
#[derive(Default)]
pub struct Press {
    down: bool,
    same: u8,
    armed: bool,
}

impl Press {
    pub const STABLE: u8 = 5;

    /// The button has been seen released, so a press would count now.
    pub fn live(&self) -> bool {
        self.armed
    }

    /// One sample; `true` once the button has been pressed.
    pub fn sample(&mut self, down: bool) -> bool {
        if down != self.down {
            self.down = down;
            self.same = 0;
        }
        self.same = self.same.saturating_add(1);
        if self.same < Self::STABLE {
            return false;
        }
        if !down {
            self.armed = true;
        }
        down && self.armed
    }
}

#[cfg(all(feature = "approve-button", target_arch = "arm"))]
fn pressed(text: Option<&crate::port::screen::Lines>) -> bool {
    use crate::WATCHDOG_HEARTBEAT;
    use core::sync::atomic::Ordering::Relaxed;
    use embassy_time::{block_for, Duration, Instant};

    let end = Instant::now() + Duration::from_secs(TIMEOUT_S);
    let mut press = Press::default();
    let mut tick = 0u32;
    hw::ask(text);
    let approved = loop {
        // Before the button is looked at: a hold meant for the wipe must
        // not approve this.
        if hw::zeroise_armed() {
            break false;
        }
        if press.sample(!hw::button_high()) {
            break true;
        }
        // The host is gone: don't let its request wait for a press meant
        // for the next one.
        if Instant::now() > end || crate::requester_gone() {
            break false;
        }
        hw::set(hw::GREEN, tick / 25 % 2 == 0); // 4 Hz
        hw::live(press.live());
        tick += 1;
        WATCHDOG_HEARTBEAT.fetch_add(1, Relaxed);
        block_for(Duration::from_millis(5));
    };
    APPROVALS.fetch_add(approved.into(), Relaxed);
    hw::live(false);
    hw::set(hw::GREEN, true);
    hw::answered(approved);
    if !approved {
        let before = hw::is_on(hw::RED);
        for i in 0..6 {
            hw::set(hw::RED, i % 2 == 0);
            WATCHDOG_HEARTBEAT.fetch_add(1, Relaxed);
            block_for(Duration::from_millis(100));
        }
        hw::set(hw::RED, before);
    }
    approved
}

/// Set the button up; call once on core0 before core1 starts.
#[cfg(all(feature = "approve-button", rp))]
pub fn init(pin: embassy_rp::Peri<'static, embassy_rp::peripherals::PIN_16>) {
    use embassy_rp::gpio::{Input, Pull};
    // Dropping it would switch the pin off.
    core::mem::forget(Input::new(pin, Pull::Up));
}

/// Through the SIO's atomic set and clear registers: core0 owns the light
/// drivers, and both cores may write.
#[cfg(all(feature = "approve-button", rp))]
mod hw {
    use embassy_rp::pac::SIO;

    const BUTTON: u32 = 1 << 16;
    #[cfg(feature = "mirror")]
    pub const GREEN: u32 = 1 << 17;
    #[cfg(feature = "mirror")]
    pub const RED: u32 = 1 << 18;
    // A Pico 2 has one light.
    #[cfg(not(feature = "mirror"))]
    pub const GREEN: u32 = 1 << 25;
    #[cfg(not(feature = "mirror"))]
    pub const RED: u32 = GREEN;

    // No front panel on these boards.
    pub fn ask(_: Option<&crate::port::screen::Lines>) {}
    pub fn answered(_: bool) {}
    pub fn live(_: bool) {}
    pub fn zeroise_armed() -> bool {
        false
    }

    pub fn button_high() -> bool {
        SIO.gpio_in(0).read() & BUTTON != 0
    }
    pub fn is_on(light: u32) -> bool {
        SIO.gpio_out(0).value().read() & light != 0
    }
    pub fn set(light: u32, on: bool) {
        if on {
            SIO.gpio_out(0).value_set().write_value(light);
        } else {
            SIO.gpio_out(0).value_clr().write_value(light);
        }
    }
}

#[cfg(all(feature = "approve-button", port))]
mod hw {
    use crate::port::{chip, Light};
    pub const GREEN: Light = Light::Green;
    pub const RED: Light = Light::Red;

    pub use crate::port::panel::{approve_light as live, armed as zeroise_armed};

    pub fn ask(text: Option<&crate::port::screen::Lines>) {
        match text {
            Some(text) => crate::port::panel::show(text),
            None => crate::port::panel::ask(),
        }
    }

    pub fn answered(approved: bool) {
        use crate::port::{panel, screen::lines};
        let word = if approved { "Approved" } else { "NOT approved" };
        panel::show(&lines([word, "", "", ""]));
    }
    pub fn button_high() -> bool {
        !chip().button_down()
    }
    pub fn is_on(light: Light) -> bool {
        chip().light_is_on(light)
    }
    pub fn set(light: Light, on: bool) {
        chip().light(light, on);
    }
}

#[cfg(all(feature = "approve-button", test))]
fn pressed(text: Option<&crate::port::screen::Lines>) -> bool {
    mock::PRESSES.with(|p| p.set(p.get() + 1));
    mock::note(text.cloned().or_else(crate::port::panel::asking));
    mock::ANSWER.with(|a| a.get())
}

/// Host tests: the button is pressed at once unless told otherwise.
#[cfg(test)]
pub mod mock {
    extern crate std;
    use core::cell::Cell;
    std::thread_local! {
        pub static ANSWER: Cell<bool> = const { Cell::new(true) };
        pub static PRESSES: Cell<u32> = const { Cell::new(0) };
        /// What the screen said at each press that had a text of its own.
        pub static SAID: core::cell::RefCell<std::vec::Vec<std::string::String>> =
            const { core::cell::RefCell::new(std::vec::Vec::new()) };
    }
    pub(super) fn note(text: Option<crate::port::screen::Lines>) {
        if let Some(t) = text {
            SAID.with(|s| s.borrow_mut().push(t.join("|")));
        }
    }
    /// Run `f` with a button that nobody presses.
    pub fn unattended<R>(f: impl FnOnce() -> R) -> R {
        ANSWER.with(|a| a.set(false));
        let r = f();
        ANSWER.with(|a| a.set(true));
        r
    }
    /// Presses `f` asked for.
    pub fn presses(f: impl FnOnce()) -> u32 {
        let before = PRESSES.with(Cell::get);
        f();
        PRESSES.with(Cell::get) - before
    }
}

#[cfg(test)]
mod tests {
    use super::Press;

    fn run(samples: &[(bool, u32)]) -> bool {
        let mut p = Press::default();
        samples
            .iter()
            .any(|&(down, n)| (0..n).any(|_| p.sample(down)))
    }

    #[test]
    fn only_a_fresh_steady_press_counts() {
        assert!(run(&[(false, 5), (true, 5)]));
        assert!(!run(&[(true, 6000)]), "held down since before");
        assert!(run(&[(true, 100), (false, 5), (true, 5)]));
        assert!(!run(&[(false, 50), (true, 4), (false, 50)]), "a glitch");
        assert!(!run(&[(true, 50), (false, 4), (true, 50)]), "a bounce");
        assert!(!run(&[(false, 6000)]), "nobody there");
    }
}
