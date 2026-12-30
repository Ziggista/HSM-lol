//! Internal flash: 4 MiB in 8 KiB pages, written 16 bytes at a time, with
//! an error-correcting code over each 16 bytes.
//!
//! A read that can't be corrected raises the non-maskable interrupt.  That
//! is what a power cut in the middle of a write leaves behind, so the store
//! has to survive it: [`Internal::read`] turns it into `false`.  The binary
//! must route its NMI to [`on_nmi`].

use core::sync::atomic::{AtomicBool, Ordering::SeqCst};
use pico2hsm_u5boot::flash::{PageFlash, PAGE, QUAD};
use stm32_metapac::flash::regs;
use stm32_metapac::FLASH;

/// The secure address of internal flash.
pub const BASE: u32 = 0x0C00_0000;
pub const SIZE: u32 = 4 << 20;

static READING: AtomicBool = AtomicBool::new(false);
static BAD: AtomicBool = AtomicBool::new(false);

/// Handle a non-maskable interrupt.  `false`: not a flash error during a
/// guarded read, so the program can't go on.
pub fn on_nmi() -> bool {
    if !FLASH.eccr().read().eccd() {
        return false;
    }
    clear_ecc();
    BAD.store(true, SeqCst);
    READING.load(SeqCst)
}

fn clear_ecc() {
    FLASH.eccr().modify(|w| {
        w.set_eccd(true);
        w.set_eccc(true);
    });
}

pub struct Internal;

/// SR error bits: OPERR, PROGERR, WRPERR, PGAERR, SIZERR, PGSERR, and EOP.
const ERRORS: u32 = 0b1111_1010;
const EOP: u32 = 1;

/// Longest operation: an erase, 3.4 ms at most (datasheet); this many polls
/// take far longer even at 160 MHz.
const POLLS: u32 = 4_000_000;

fn finish() -> bool {
    let done = crate::wait(POLLS, || {
        let s = FLASH.secsr().read();
        !s.bsy() && !s.wdw()
    });
    let errors = FLASH.secsr().read().0 & ERRORS;
    FLASH.secsr().write_value(regs::Secsr(ERRORS | EOP));
    done && errors == 0
}

/// Unlock the control register, run `f`, lock it again.
fn unlocked(f: impl FnOnce() -> bool) -> bool {
    if !finish() {
        // Left over from before: cleared now, or the flash is stuck.
        if !finish() {
            return false;
        }
    }
    if FLASH.seccr().read().lock() {
        FLASH.seckeyr().write_value(0x4567_0123);
        FLASH.seckeyr().write_value(0xCDEF_89AB);
    }
    let ok = f();
    FLASH.seccr().write(|w| w.set_lock(true));
    crate::cache::empty();
    ok
}

impl PageFlash for Internal {
    fn read(&self, at: u32, buf: &mut [u8]) -> bool {
        assert!(at as usize + buf.len() <= SIZE as usize);
        // An interrupt could read a bad cell of its own in between; there
        // is only one reader at a time, so mask them.  Short chunks keep
        // USB alive.
        let mut ok = true;
        for (i, chunk) in buf.chunks_mut(256).enumerate() {
            let from = (BASE + at) as usize + 256 * i;
            critical_section::with(|_| {
                BAD.store(false, SeqCst);
                READING.store(true, SeqCst);
                for (j, b) in chunk.iter_mut().enumerate() {
                    // SAFETY: inside flash (checked above).
                    *b = unsafe { ((from + j) as *const u8).read_volatile() };
                }
                cortex_m::asm::dsb();
                cortex_m::asm::isb();
                READING.store(false, SeqCst);
                if BAD.swap(false, SeqCst) {
                    ok = false;
                }
            });
        }
        if !ok {
            // The cache or the read buffer may hold the bad line without
            // its error (RM0456, ECC): read elsewhere and start afresh.
            crate::cache::empty();
        }
        ok
    }

    fn program(&self, at: u32, quad: &[u8; QUAD]) -> bool {
        if at % QUAD as u32 != 0 || at >= SIZE {
            return false;
        }
        unlocked(|| {
            FLASH.seccr().write(|w| w.set_pg(true));
            // The four words must follow each other: anything in between is
            // a sequence error, after which ES0553 2.2.12 can leave the
            // flash stuck.
            critical_section::with(|_| {
                for i in 0..4 {
                    let w = u32::from_le_bytes([
                        quad[4 * i],
                        quad[4 * i + 1],
                        quad[4 * i + 2],
                        quad[4 * i + 3],
                    ]);
                    // SAFETY: a quad-word inside flash (checked above).
                    unsafe { ((BASE + at) as *mut u32).add(i).write_volatile(w) };
                }
                cortex_m::asm::dsb();
            });
            let ok = finish();
            FLASH.seccr().write(|w| w.set_pg(false));
            ok
        })
    }

    fn erase(&self, page: u32) -> bool {
        if page >= SIZE / PAGE {
            return false;
        }
        unlocked(|| {
            let set = |w: &mut regs::Seccr| {
                w.set_per(true);
                w.set_pnb((page % 256) as u8);
                w.set_bker(page >= 256);
            };
            FLASH.seccr().write(set);
            FLASH.seccr().write(|w| {
                set(w);
                w.set_strt(true);
            });
            cortex_m::asm::dsb();
            let ok = finish();
            FLASH.seccr().write(|_| {});
            ok
        })
    }
}
