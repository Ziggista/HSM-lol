//! Restart into the bootrom's update mode (BOOTSEL) without the boot button,
//! which a sealed case hides: EXTRAS 66, SO-PIN and APPROVE button.
//!
//! BOOTSEL can read RAM over USB, and a restart does not clear RAM, so all
//! of it is wiped first.  What BOOTSEL may read and write in flash is set by
//! the partition table, and which firmware then starts by secure boot.

use core::sync::atomic::{AtomicBool, Ordering};

static REQUESTED: AtomicBool = AtomicBool::new(false);

/// Ask core0 to restart into BOOTSEL once the answer has gone out.
pub fn request() {
    REQUESTED.store(true, Ordering::SeqCst);
}

pub fn requested() -> bool {
    REQUESTED.load(Ordering::SeqCst)
}

/// As below, on another chip.
#[cfg(port)]
pub fn enter() -> ! {
    crate::port::chip().update_mode()
}

/// Wipe all RAM and restart into BOOTSEL.  Core0 only.
#[cfg(rp)]
pub fn enter() -> ! {
    use embassy_rp::pac;
    /// REBOOT_TYPE_BOOTSEL | NO_RETURN_ON_SUCCESS (datasheet 5.4.8.24).
    const FLAGS: u32 = 0x0002 | 0x0100;
    cortex_m::interrupt::disable();
    pac::PSM.frce_off().modify(|w| w.set_proc1(true));
    // Nothing may write to RAM behind the wipe.
    pac::RESETS.reset().modify(|w| {
        w.set_dma(true);
        w.set_usbctrl(true);
    });
    let reboot = embassy_rp::rom_data::reboot::ptr();
    // SAFETY: never returns; from here on only registers and the ROM are
    // used, with an empty stack at the top of the wiped RAM.
    unsafe {
        core::arch::asm!(
            "movs r4, #0",
            "msr msplim, r4",
            "msr msp, {end}",
            "2:",
            "str r4, [{at}], #4",
            "cmp {at}, {end}",
            "bne 2b",
            "dsb",
            "blx {reboot}",
            "3: b 3b",
            at = in(reg) 0x2000_0000u32,
            end = in(reg) 0x2008_2000u32,
            reboot = in(reg) reboot,
            in("r0") FLAGS,
            in("r1") 10u32,
            in("r2") 0u32,
            in("r3") 0u32,
            in("r4") 0u32,
            options(noreturn)
        )
    }
}
