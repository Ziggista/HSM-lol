//! The noise source, set as in its NIST certificate E255 (chip revision B,
//! 48 MHz; ST's AN4230), with bounded waits.  The settings are read back, and
//! another version of the source is refused: the certificate doesn't cover it.

use core::sync::atomic::{AtomicBool, Ordering};

use stm32_metapac::rng::regs;
use stm32_metapac::{RCC, RNG};

/// Some milliseconds; a number takes microseconds.
const POLLS: u32 = 200_000;
const CONFIG: u32 = 0x08F0_1E00;
const HEALTH: u32 = 0x6A92;
const NOISE: u32 = 0x2F83F;
/// The list has no name for the noise source control register.
const NSCR: usize = 0x4802_000C;
/// Nor for the version, which the certificate gives as 0x42.
const VERR: usize = 0x4802_03F4;
const VERSION: u32 = 0x42;
/// Opens the health test register for the next write.
const MAGIC: u32 = 0x1759_0ABC;
const CONDRST: u32 = 1 << 30;
const RNGEN: u32 = 1 << 2;
/// Without it the block may still give numbers, so `word` asks.
static CERTIFIED: AtomicBool = AtomicBool::new(false);

/// Turn it on.  Also needed by the SAES, which takes its masks from here.
pub fn start() -> bool {
    CERTIFIED.store(false, Ordering::Relaxed);
    RCC.cr().modify(|w| w.set_hsi48on(true));
    if !crate::wait(POLLS, || RCC.cr().read().hsi48rdy()) {
        return false;
    }
    RCC.ahb3enr().modify(|w| w.set_rngen(true));
    let _ = RCC.ahb3enr().read();
    RNG.cr().write_value(regs::Cr(CONFIG | CONDRST));
    if !crate::wait(POLLS, || RNG.cr().read().condrst()) {
        return false;
    }
    // The key must come right before each write; only during the reset.
    crate::set(RNG.htcr().as_ptr() as usize, MAGIC);
    crate::set(RNG.htcr().as_ptr() as usize, HEALTH);
    crate::set(NSCR, NOISE);
    RNG.cr().write_value(regs::Cr(CONFIG | RNGEN));
    if !crate::wait(POLLS, || !RNG.cr().read().condrst()) || !as_certified() {
        return false;
    }
    CERTIFIED.store(true, Ordering::Relaxed);
    RNG.sr().write(|w| {
        w.set_seis(false);
        w.set_ceis(false);
    });
    // The first number is thrown away.
    word().is_some()
}

/// Is the source the certified one, set as it was tested?
fn as_certified() -> bool {
    RNG.cr().read().0 == CONFIG | RNGEN
        && crate::get(RNG.htcr().as_ptr() as usize) == HEALTH
        && crate::get(NSCR) == NOISE
        && crate::get(VERR) & 0xFF == VERSION
}

/// One number; `None`: a health test failed, nothing came, or the source isn't
/// the certified one.
pub fn word() -> Option<u32> {
    if !CERTIFIED.load(Ordering::Relaxed) {
        return None;
    }
    let bad = || {
        let s = RNG.sr().read();
        s.seis() || s.secs() || s.ceis() || s.cecs()
    };
    if !crate::wait(POLLS, || RNG.sr().read().drdy() || bad()) || bad() {
        return None;
    }
    let w = RNG.dr().read();
    // Zero is what a failed source reads as.
    (w != 0 && !bad()).then_some(w)
}

/// Fill `out`.  After a failure the source is started again once.
pub fn fill(out: &mut [u8]) -> bool {
    let mut restarted = false;
    for chunk in out.chunks_mut(4) {
        let w = match word() {
            Some(w) => w,
            None if !restarted => {
                restarted = true;
                if !start() {
                    return false;
                }
                match word() {
                    Some(w) => w,
                    None => return false,
                }
            }
            None => return false,
        };
        chunk.copy_from_slice(&w.to_le_bytes()[..chunk.len()]);
    }
    true
}
