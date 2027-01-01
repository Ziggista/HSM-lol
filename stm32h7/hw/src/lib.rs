//! STM32H7S3L8H6H registers that the loader and the firmware both need, for
//! the family 6 ball board.
//!
//! Sources: ST's header `stm32h7s3xx.h` and driver `stm32h7rsxx-hal-driver`,
//! RM0477 rev 10, and the board's self-test.  **Nothing here has run on a
//! real chip yet**; docs/STM32H7.md says what ran where.
#![no_std]

pub mod flash;
pub mod hide;
pub mod locks;
pub mod mpu;
pub mod rng;
pub mod rtc;
pub mod saes;
pub mod serial;
pub mod spi;
pub mod start;
pub mod tamp;
pub mod xspi;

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

/// Registers that the register list has no names for.
pub(crate) fn get(at: usize) -> u32 {
    // SAFETY: only called with registers of this chip.
    unsafe { (at as *const u32).read_volatile() }
}
pub(crate) fn set(at: usize, v: u32) {
    // SAFETY: as above.
    unsafe { (at as *mut u32).write_volatile(v) }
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

/// The chip's 96-bit number, folded to 64 bits (not secret).
pub fn chip_id() -> u64 {
    let w = [0, 4, 8].map(|i| get(0x08FF_F800 + i));
    (u64::from(w[0] ^ w[2].rotate_left(13)) << 32) | u64::from(w[1])
}
