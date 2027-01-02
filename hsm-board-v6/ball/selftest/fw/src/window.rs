//! The outside memory as the processor sees it, at 9000_0000h.

use crate::start;
use embassy_stm32::pac;
use embassy_time::Instant;
use selftest_core::psram::Block;

const WINDOW: u32 = 0x9000_0000;

/// After the port was put in its memory-mapped mode.
pub fn opened() {
    // Lets the memory go after 32 idle clocks, so it can refresh.
    pac::XSPI1.lptr().write(|w| w.set_timeout(32));
    pac::XSPI1.cr().modify(|w| w.set_tcen(true));
    start::outside(true);
}

pub fn close() {
    cortex_m::asm::dsb();
    start::outside(false);
    stop();
}

/// In the order of ST's driver: stop what runs, wait, then leave the mode.
pub fn stop() {
    let x = pac::XSPI1;
    x.cr().modify(|w| w.set_abort(true));
    let t = Instant::now();
    while (x.sr().read().busy() || x.cr().read().abort()) && t.elapsed().as_millis() < 100 {}
    x.fcr().write(|w| w.set_ctcf(true));
    x.cr().modify(|w| {
        w.set_tcen(false);
        w.set_fmode(pac::xspi::vals::Fmode::B_0X0);
    });
}

pub fn read(at: u32, b: &mut Block) -> bool {
    for (i, c) in b.chunks_exact_mut(8).enumerate() {
        // SAFETY: inside the window, which is open.
        let v = unsafe { ((WINDOW + at) as *const u64).add(i).read_volatile() };
        c.copy_from_slice(&v.to_le_bytes());
    }
    true
}

pub fn write(at: u32, b: &Block) -> bool {
    for (i, c) in b.chunks_exact(8).enumerate() {
        let v = u64::from_le_bytes([c[0], c[1], c[2], c[3], c[4], c[5], c[6], c[7]]);
        // SAFETY: as above.
        unsafe { ((WINDOW + at) as *mut u64).add(i).write_volatile(v) };
    }
    cortex_m::asm::dsb();
    true
}
