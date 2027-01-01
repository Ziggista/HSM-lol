//! Backup registers (they survive a reset) and tamper detection.  The
//! register list has no names for this block; the places are from ST's
//! header.

use crate::{get, set};
use stm32_metapac::{PWR, RCC};

const TAMP: usize = 0x5800_4400;
const CR1: usize = TAMP;
const FLTCR: usize = TAMP + 0x0C;
const IER: usize = TAMP + 0x2C;
const SR: usize = TAMP + 0x30;
const SCR: usize = TAMP + 0x3C;
const BKPR: usize = TAMP + 0x100;

/// Registers 0..8 can be the boot hardware key's, 16..23 are the self-test's;
/// these are ours.
const FIRST: usize = 24;
/// As many as `port::Chip::scratch` asks for.
pub const WORDS: usize = 8;

/// Inputs watched: 1 (the case switch, closed to ground = alarm).
const CASE: u32 = 1;
/// The chip's own: 1 backup voltage, 2 temperature, 9 fault in a crypto
/// block.
const INSIDE: u32 = (1 << 16) | (1 << 17) | (1 << 24);

/// Give the backup domain its clock and open it for writing.
pub fn open() {
    RCC.apb4enr().modify(|w| w.set_rtcapben(true));
    let _ = RCC.apb4enr().read();
    PWR.cr1().modify(|w| w.set_dbp(true));
    let _ = PWR.cr1().read();
}

pub fn word(i: usize) -> u32 {
    assert!(i < WORDS);
    get(BKPR + 4 * (FIRST + i))
}

pub fn set_word(i: usize, value: u32) {
    assert!(i < WORDS);
    set(BKPR + 4 * (FIRST + i), value);
}

/// Forget an earlier alarm: until then the backup registers stay blocked.
/// Returns whether there was one.  First thing after a reset.
pub fn clear() -> bool {
    let was = get(SR) != 0;
    if was {
        set(SCR, !0);
        let _ = crate::wait(100_000, || get(SR) == 0);
    }
    was
}

/// Watch the case switch and the chip's own monitors.  An alarm erases the
/// backup registers by itself; the interrupt then resets the chip.  Only on
/// a closed chip.
pub fn arm() {
    PWR.csr1().modify(|w| w.set_monen(true));
    // Pull-up on for 8 cycles before each look, 8 looks alike, 128 Hz.
    set(FLTCR, 7 | (3 << 3) | (3 << 5));
    set(CR1, get(CR1) | CASE | INSIDE);
    set(IER, get(IER) | CASE | INSIDE);
}

pub fn armed() -> bool {
    get(CR1) & CASE != 0
}
