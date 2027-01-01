//! What the processor may touch while the firmware runs.
//!
//! Regions with a higher number win.  Zero to 3 and 8 up are the program's
//! own; each of the others is described at [`protect`].

use cortex_m::peripheral::MPU;

pub const NO_CODE: u32 = 1 << 28;
pub const NOBODY: u32 = 0;
pub const ALL: u32 = 3 << 24;
pub const READ: u32 = 6 << 24;
/// Plain memory, past the caches; and through them.
pub const PLAIN: u32 = 1 << 19;
pub const BACK: u32 = (1 << 19) | (1 << 17) | (1 << 16);

const DATA: u32 = 3;
const ZERO: u32 = 4;
const CODE: u32 = 5;
const GUARD: u32 = 6;
const WINDOW: u32 = 7;

pub const fn size(bytes: u32) -> u32 {
    (bytes.trailing_zeros() - 1) << 1 | 1
}

/// # Safety
/// The caller knows what it closes, and nothing may interrupt it.
pub unsafe fn region(n: u32, base: u32, rasr: u32) {
    let m = &*MPU::PTR;
    m.rnr.write(n);
    m.rasr.write(0);
    m.rbar.write(base);
    m.rasr.write(rasr);
}

fn barrier() {
    cortex_m::asm::dsb();
    cortex_m::asm::isb();
}

/// 192 of 256 KB: the last two of its eight parts are off.
const CODE_IS: u32 = PLAIN | 0b1100_0000 << 8 | size(256 << 10);
const WINDOW_IS: u32 = NO_CODE | PLAIN | size(1 << 20);

/// Close the image outside, and let only the code memory run.
///
/// | Region | What |
/// | --- | --- |
/// | 3 | All memory for variables: not to run |
/// | 4 | The first 128 MB, where the code memory is: nothing |
/// | 5 | The code memory: read and run |
/// | 6 | Its first KB, where a wrong address of zero leads: nothing |
/// | 7 | The image outside: nothing |
///
/// # Safety
/// Start-up only, with interrupts off.
pub unsafe fn protect(base: u32, window: u32) {
    let m = &*MPU::PTR;
    cortex_m::asm::dsb();
    m.ctrl.write(0);
    region(DATA, 0x2000_0000, ALL | NO_CODE | BACK | size(1 << 29));
    region(ZERO, 0, NOBODY | NO_CODE | size(1 << 27));
    region(CODE, base, READ | CODE_IS);
    region(GUARD, base, NOBODY | NO_CODE | size(1 << 10));
    region(WINDOW, window, NOBODY | WINDOW_IS);
    // On, also in the fault handler, with the processor's default map for
    // everything else.
    m.ctrl.write(0b111);
    barrier();
}

unsafe fn change(n: u32, rasr: u32) {
    let m = &*MPU::PTR;
    let was = m.rnr.read();
    m.rnr.write(n);
    m.rasr.write(rasr);
    m.rnr.write(was);
}

/// Run `f` with the image outside open to read; `write`: and the code memory
/// to writes.
///
/// # Safety
/// Nothing may interrupt it.
#[inline(always)]
pub(crate) unsafe fn open<T>(write: bool, f: impl FnOnce() -> T) -> T {
    cortex_m::asm::dsb();
    change(WINDOW, READ | WINDOW_IS);
    if write {
        change(CODE, ALL | CODE_IS);
    }
    barrier();
    let r = f();
    cortex_m::asm::dsb();
    change(WINDOW, NOBODY | WINDOW_IS);
    if write {
        change(CODE, READ | CODE_IS);
        // Forget where the old code used to branch.
        (*cortex_m::peripheral::CBP::PTR).bpiall.write(0);
    }
    barrier();
    r
}
