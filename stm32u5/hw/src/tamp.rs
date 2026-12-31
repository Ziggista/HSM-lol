//! Backup registers (they survive a reset) and tamper detection.

use stm32_metapac::{PWR, RCC, TAMP};

/// Registers 0..8 are the boot hardware key's; these are ours.
const FIRST: usize = 16;

/// Give the backup domain its clock and open it for writing.
pub fn open() {
    RCC.ahb3enr().modify(|w| w.set_pwren(true));
    RCC.apb3enr().modify(|w| w.set_rtcapben(true));
    let _ = RCC.apb3enr().read();
    PWR.dbpcr().modify(|w| w.set_dbp(true));
}

pub fn word(i: usize) -> u32 {
    TAMP.bkpr(FIRST + i).read().bkp()
}

pub fn set_word(i: usize, value: u32) {
    TAMP.bkpr(FIRST + i).write(|w| w.set_bkp(value));
}

/// Inputs watched: 1 (the case switch, closed to ground = alarm).
/// Internal: 1 backup voltage, 2 temperature, 9 fault in a crypto block.
const INTERNAL: [usize; 3] = [0, 1, 8];

/// Forget an earlier alarm: until then backup registers and SRAM2 stay
/// blocked.  Returns whether there was one.  First thing after a reset.
pub fn clear() -> bool {
    let was = TAMP.sr().read().0 != 0;
    if was {
        TAMP.scr().write_value(stm32_metapac::tamp::regs::Scr(!0));
        let _ = crate::wait(100_000, || TAMP.sr().read().0 == 0);
    }
    was
}

/// Watch the case switch and the chip's own monitors.  An alarm erases the
/// backup registers and SRAM2 by itself; the interrupt then resets the
/// chip.  Only on a locked chip: a debugger sets it off (ES0553 2.14.5).
pub fn arm() {
    PWR.bdcr1().modify(|w| w.set_monen(true));
    TAMP.fltcr().write(|w| {
        // Pull-up on for 8 cycles before each look, 8 looks alike, 128 Hz.
        w.set_tampfreq(stm32_metapac::tamp::vals::Tampfreq::from_bits(7));
        w.set_tampflt(stm32_metapac::tamp::vals::Tampflt::from_bits(3));
        w.set_tampprch(stm32_metapac::tamp::vals::Tampprch::from_bits(3));
    });
    TAMP.cr1().modify(|w| {
        w.set_tampe(0, true);
        for i in INTERNAL {
            w.set_itampe(i, true);
        }
    });
    TAMP.ier().modify(|w| {
        w.set_tampie(0, true);
        for i in INTERNAL {
            w.set_itampie(i, true);
        }
    });
}

pub fn armed() -> bool {
    TAMP.cr1().read().tampe(0)
}
