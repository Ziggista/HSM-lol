//! What the processor may touch.
//!
//! The processor reads ahead by itself, and a read from an outside memory
//! whose port isn't set up stops it for good.  So all of outside memory is
//! closed, but for the 1 MB that the firmware runs from, and that only once
//! the port works.

use cortex_m::peripheral::MPU;
use pico2hsm_u5boot::outside::IMAGE_MAX;

pub use crate::xspi::WINDOW;

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Window {
    Shut,
    /// The loader fills it: every access goes out at once.
    Fill,
    /// The firmware runs from it, and can't change it.
    Run,
}

const NO_CODE: u32 = 1 << 28;
const NOBODY: u32 = 0;
const ALL: u32 = 3 << 24;
const READ: u32 = 6 << 24;
const PLAIN: u32 = 1 << 19;
const THROUGH: u32 = 1 << 17;
const BACK: u32 = (1 << 19) | (1 << 17) | (1 << 16);

const fn size(bytes: u32) -> u32 {
    (bytes.trailing_zeros() - 1) << 1 | 1
}

fn region(n: u32, base: u32, rasr: u32) {
    // SAFETY: start-up code only, never in an interrupt.
    unsafe {
        let m = &*MPU::PTR;
        m.rnr.write(n);
        m.rasr.write(0);
        m.rbar.write(base);
        m.rasr.write(rasr);
    }
}

fn change(f: impl FnOnce()) {
    critical_section::with(|_| {
        cortex_m::asm::dsb();
        // SAFETY: as above.
        unsafe { (*MPU::PTR).ctrl.write(0) };
        f();
        // On, with the processor's default map for everything else.
        // SAFETY: as above.
        unsafe { (*MPU::PTR).ctrl.write(0b101) };
        cortex_m::asm::dsb();
        cortex_m::asm::isb();
    });
}

pub fn window(state: Window) {
    change(|| {
        region(0, 0x6000_0000, NOBODY | NO_CODE | size(1 << 29));
        region(1, 0x8000_0000, NOBODY | NO_CODE | size(1 << 29));
        let w = match state {
            Window::Shut => 0,
            Window::Fill => ALL | NO_CODE | PLAIN | size(IMAGE_MAX),
            Window::Run => READ | THROUGH | size(IMAGE_MAX),
        };
        region(2, WINDOW, w);
    });
}

/// The rest, for the firmware: its data can't be run, its own flash is
/// read past the cache (see `flash`), and nothing is at address zero.
pub fn firmware() {
    change(|| {
        region(3, 0x2400_0000, ALL | NO_CODE | BACK | size(1 << 19));
        region(4, crate::flash::BASE, ALL | NO_CODE | PLAIN | size(1 << 16));
        region(5, 0, NOBODY | NO_CODE | size(1 << 18));
    });
}
