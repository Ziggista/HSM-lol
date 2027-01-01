//! The chip's own flash: 64 KiB in 8 KiB sectors, written 16 bytes at a
//! time, with an error-correcting code over each 16 bytes.
//!
//! A power cut in the middle of a write can leave 16 bytes that can't be
//! corrected.  Reading them is a bus fault on this chip (on family 5a it is
//! the non-maskable interrupt), so reads run with those faults held off and
//! look at the flash's own flag afterwards.

use pico2hsm_u5boot::flash::{PageFlash, PAGE, QUAD};
use stm32_metapac::flash::regs;
use stm32_metapac::FLASH;

pub const BASE: u32 = 0x0800_0000;
pub const SIZE: u32 = 64 << 10;

pub struct Internal;

/// WRPERR, PGSERR, STRBERR, OBLERR, INCERR, RDSERR.
const ERRORS: u32 = 0b1_0011_1110 << 16;
const EOP: u32 = 1 << 16;
const ECC_DOUBLE: u32 = 1 << 26;
const ECC_SINGLE: u32 = 1 << 25;

/// An erase takes 10 ms at most; this many looks take far longer.
const POLLS: u32 = 20_000_000;

fn finish() -> bool {
    let done = crate::wait(POLLS, || {
        let s = FLASH.sr().read();
        !(s.busy() || s.wbne() || s.qw())
    });
    let errors = FLASH.isr().read().0 & ERRORS;
    FLASH.icr().write_value(regs::Icr(ERRORS | EOP));
    done && errors == 0
}

/// Unlock the control register, run `f`, lock it again.
fn unlocked(f: impl FnOnce() -> bool) -> bool {
    // The second look: errors left over from before are cleared now.
    if !finish() && !finish() {
        return false;
    }
    if FLASH.cr().read().lock() {
        FLASH.keyr().write(|w| w.set_cukey(0x4567_0123));
        FLASH.keyr().write(|w| w.set_cukey(0xCDEF_89AB));
    }
    let ok = f();
    FLASH.cr().modify(|w| {
        w.set_pg(false);
        w.set_ser(false);
        w.set_lock(true);
    });
    ok
}

/// Copies from flash with bus faults ignored.  Nothing else may run.
fn copy_quietly(from: *const u8, to: &mut [u8]) {
    const CCR: *mut u32 = 0xE000_ED14 as *mut u32;
    const BFHFNMIGN: u32 = 1 << 8;
    // SAFETY: with FAULTMASK set, a bus fault on a read is ignored where
    // this bit says so (ARMv7-M, B1.5.14).
    unsafe {
        let was: u32;
        core::arch::asm!("mrs {}, FAULTMASK", out(reg) was);
        core::arch::asm!("cpsid f", "isb");
        CCR.write_volatile(CCR.read_volatile() | BFHFNMIGN);
        cortex_m::asm::dsb();
        cortex_m::asm::isb();
        for (i, b) in to.iter_mut().enumerate() {
            *b = from.add(i).read_volatile();
        }
        cortex_m::asm::dsb();
        cortex_m::asm::isb();
        CCR.write_volatile(CCR.read_volatile() & !BFHFNMIGN);
        // What the ignored fault left behind.
        const CFSR: *mut u32 = 0xE000_ED28 as *mut u32;
        CFSR.write_volatile(0xFF00);
        cortex_m::asm::dsb();
        core::arch::asm!("msr FAULTMASK, {}", in(reg) was);
    }
}

impl PageFlash for Internal {
    fn read(&self, at: u32, buf: &mut [u8]) -> bool {
        assert!(at as usize + buf.len() <= SIZE as usize);
        let mut ok = true;
        // Short pieces keep USB alive.
        for (i, chunk) in buf.chunks_mut(256).enumerate() {
            let from = ((BASE + at) as usize + 256 * i) as *const u8;
            critical_section::with(|_| {
                let clear = || FLASH.icr().write_value(regs::Icr(ECC_DOUBLE | ECC_SINGLE));
                clear();
                copy_quietly(from, chunk);
                if FLASH.isr().read().0 & ECC_DOUBLE != 0 {
                    ok = false;
                }
                clear();
            });
        }
        ok
    }

    fn program(&self, at: u32, quad: &[u8; QUAD]) -> bool {
        if at % QUAD as u32 != 0 || at >= SIZE {
            return false;
        }
        unlocked(|| {
            FLASH.cr().modify(|w| w.set_pg(true));
            cortex_m::asm::dsb();
            critical_section::with(|_| {
                for (i, c) in quad.chunks_exact(4).enumerate() {
                    let w = u32::from_le_bytes([c[0], c[1], c[2], c[3]]);
                    // SAFETY: 16 bytes inside flash (checked above).
                    unsafe { ((BASE + at) as *mut u32).add(i).write_volatile(w) };
                }
                cortex_m::asm::isb();
                cortex_m::asm::dsb();
            });
            finish()
        })
    }

    fn erase(&self, page: u32) -> bool {
        if page >= SIZE / PAGE {
            return false;
        }
        unlocked(|| {
            FLASH.cr().modify(|w| {
                w.set_ser(true);
                w.set_ssn(page as u8);
            });
            FLASH.cr().modify(|w| w.set_start(true));
            cortex_m::asm::dsb();
            finish()
        })
    }
}
