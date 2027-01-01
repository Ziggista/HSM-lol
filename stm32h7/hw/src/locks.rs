//! How far the chip has been locked down, from its option bytes.

use pico2hsm_u5boot::outside::{LOADER_PAGES, VERSION};
use stm32_metapac::FLASH;

const CLOSED: u8 = 0x51;
/// The chip starts our loader, not ST's own check.
const OWN_LOADER: u8 = 0x6A;
/// The hidden area counts in 256 bytes, 32 to a sector.
const BLOCKS: u32 = 32;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Options {
    /// "Closed": no debugger without the password, which erases the chip;
    /// and only then is the hidden key this chip's own.
    pub closed: bool,
    /// The chip always starts at the loader, which can't be written.
    pub loader_fixed: bool,
    /// The loader and the version log can be hidden.
    pub loader_hides: bool,
    /// 192 KB of code memory, and the last 72 KB of main memory in use
    /// instead of holding check bits for the rest.
    pub memory: bool,
}

/// `OBW2SR`: what is code memory, and if main memory has check bits.
const MEMORY: u32 = 1 << 8 | 7 << 4 | 7;
const MEMORY_IS: u32 = 2;

pub fn read() -> Options {
    // ST writes these as bytes with distant values, so that a flipped bit
    // is no state at all.
    let closed = FLASH.nvsr().read().0 as u8 == CLOSED;
    let own = (FLASH.rotsr().read().0 >> 24) as u8 == OWN_LOADER;
    // A zero protects the sector.
    let loader = (1u32 << LOADER_PAGES) - 1;
    let written = FLASH.wrpsr().read().0 & loader == 0;
    let hdp = FLASH.hdpsr().read().0;
    let (first, last) = (hdp & 0x1FF, (hdp >> 16) & 0x1FF);
    Options {
        closed,
        loader_fixed: closed && own && written,
        loader_hides: first == 0 && last == (VERSION + 1) * BLOCKS - 1,
        memory: FLASH.obw2sr().read().0 & MEMORY == MEMORY_IS,
    }
}

/// Give a new chip [`Options::memory`] (RM0477, 5.4.3).  Can be changed back
/// at any time while the chip is open.  Restart afterwards.
pub fn share_memory() -> bool {
    if read().memory {
        return true;
    }
    let idle = || {
        crate::wait(20_000_000, || {
            let s = FLASH.sr().read();
            !(s.busy() || s.wbne() || s.qw())
        })
    };
    if !idle() {
        return false;
    }
    if FLASH.optcr().read().optlock() {
        FLASH.optkeyr().write(|w| w.0 = 0x0819_2A3B);
        FLASH.optkeyr().write(|w| w.0 = 0x4C5D_6E7F);
    }
    FLASH.optcr().modify(|w| w.set_pg_opt(true));
    FLASH.obw2srp().modify(|w| w.0 = w.0 & !MEMORY | MEMORY_IS);
    let done = idle();
    FLASH.optcr().modify(|w| {
        w.set_pg_opt(false);
        w.set_optlock(true);
    });
    done && read().memory
}
