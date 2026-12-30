//! STM32U5A5 registers that the loader and the firmware both need.
//!
//! The chip runs with TrustZone on (TZEN = 1) and everything in the secure
//! world: no non-secure code exists and the SAU stays off, so every access
//! is a secure one.  Code and RAM use the secure addresses (0x0C.., 0x30..).
//!
//! Sources: RM0456 rev 7 and UM3387 rev 3 for the lock-down, ES0553 rev 6
//! for the errata.  **Nothing here has run on a real chip yet.**
#![no_std]

pub mod flash;
pub mod locks;
pub mod rng;
pub mod saes;
pub mod tamp;

pub use stm32_metapac as pac;

/// Spin until `done`, at most `tries` times.
pub(crate) fn wait(tries: u32, mut done: impl FnMut() -> bool) -> bool {
    for _ in 0..tries {
        if done() {
            return true;
        }
    }
    false
}

/// The independent watchdog, on the 32 kHz internal oscillator.
pub mod watchdog {
    use super::pac::iwdg::vals::{Key, Pr};
    use super::pac::IWDG;

    /// Start it, or change the timeout.  It can't be stopped again.
    pub fn start(ms: u32) {
        // 32 kHz / 256 = 125 Hz; the reload register has 12 bits.
        let ticks = (ms / 8).clamp(1, 0xFFF) as u16;
        IWDG.kr().write(|w| w.set_key(Key::START));
        IWDG.kr().write(|w| w.set_key(Key::ENABLE));
        IWDG.pr().write(|w| w.set_pr(Pr::DIVIDE_BY256));
        IWDG.rlr().write(|w| w.set_rl(ticks));
        let _ = super::wait(1_000_000, || IWDG.sr().read().0 & 0b11 == 0);
        feed();
    }

    pub fn feed() {
        IWDG.kr().write(|w| w.set_key(Key::RESET));
    }
}

/// Instruction cache.  It also holds data read through the code addresses,
/// so it is emptied after every change to flash.
pub mod cache {
    use super::pac::ICACHE;

    pub fn enable() {
        let _ = super::wait(100_000, || !ICACHE.sr().read().busyf());
        ICACHE.cr().modify(|w| w.set_en(true));
    }

    /// Off and empty.
    pub fn disable() {
        empty();
        ICACHE.cr().modify(|w| w.set_en(false));
        let _ = super::wait(100_000, || !ICACHE.sr().read().busyf());
        cortex_m::asm::dsb();
        cortex_m::asm::isb();
    }

    pub fn empty() {
        if ICACHE.cr().read().en() {
            ICACHE.fcr().write(|w| w.set_cbsyendf(true));
            ICACHE.cr().modify(|w| w.set_cacheinv(true));
            let _ = super::wait(100_000, || !ICACHE.sr().read().busyf());
        }
        cortex_m::asm::dsb();
        cortex_m::asm::isb();
    }
}

/// The chip's 96-bit number, folded to 64 bits (not secret).
pub fn chip_id() -> u64 {
    const UID: *const u32 = 0x0BFA_0700 as *const u32;
    // SAFETY: the unique device ID registers, readable on every U5.
    let w = [0, 1, 2].map(|i| unsafe { UID.add(i).read_volatile() });
    (u64::from(w[0] ^ w[2].rotate_left(13)) << 32) | u64::from(w[1])
}
