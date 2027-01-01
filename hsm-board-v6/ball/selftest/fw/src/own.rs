//! The 64 KB flash inside the main chip.  The driver in use can't write this
//! chip's, so this follows ST's own (stm32h7rsxx_hal_flash.c).

use embassy_stm32::pac::FLASH;
use selftest_core::{pattern, Step};

/// The sector tested.  The program keeps below it (build.rs).
const SECTOR: u32 = crate::start::NOTE;
const LEN: u32 = 0x2000;

fn idle() -> Step {
    for _ in 0..400_000_000u32 / 16 {
        let s = FLASH.sr().read();
        if !(s.busy() || s.wbne() || s.qw()) {
            return Ok(());
        }
    }
    Err("stays busy")
}

/// With the lock open only while it is needed.
fn open<T>(f: impl FnOnce() -> Step<T>) -> Step<T> {
    idle()?;
    if FLASH.cr().read().lock() {
        FLASH.keyr().write(|w| w.set_cukey(0x4567_0123));
        FLASH.keyr().write(|w| w.set_cukey(0xCDEF_89AB));
    }
    let r = f();
    FLASH.cr().modify(|w| {
        w.set_pg(false);
        w.set_ser(false);
        w.set_lock(true);
    });
    r
}

fn erase(at: u32) -> Step {
    open(|| {
        FLASH.cr().modify(|w| {
            w.set_ser(true);
            w.set_ssn(((at - 0x0800_0000) / LEN) as u8);
        });
        FLASH.cr().modify(|w| w.set_start(true));
        cortex_m::asm::dsb();
        idle()
    })
}

fn write(at: u32, b: &[u8; 16]) -> Step {
    open(|| {
        FLASH.cr().modify(|w| w.set_pg(true));
        cortex_m::asm::dsb();
        for (i, c) in b.chunks_exact(4).enumerate() {
            // SAFETY: `at` is in the sector that holds no program.
            unsafe { ((at as usize + 4 * i) as *mut u32).write_volatile(u32::from_le_bytes([c[0], c[1], c[2], c[3]])) };
        }
        cortex_m::asm::dsb();
        idle()
    })
}

fn holds(at: u32, want: impl Fn(u32) -> u8) -> bool {
    // SAFETY: the chip's own flash.
    (at..at + LEN).all(|a| unsafe { (a as *const u8).read_volatile() } == want(a))
}

pub fn test(seed: u32) -> Step {
    erase(SECTOR)?;
    if !holds(SECTOR, |_| 0xFF) {
        return Err("doesn't erase");
    }
    for at in (SECTOR..SECTOR + LEN).step_by(16) {
        write(at, &core::array::from_fn(|i| pattern(seed, at + i as u32)))?;
    }
    if !holds(SECTOR, |a| pattern(seed, a)) {
        return Err("read back wrong data");
    }
    erase(SECTOR)?;
    write(SECTOR, &crate::start::note())
}
