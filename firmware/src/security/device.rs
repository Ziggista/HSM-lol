//! How this device is set up and locked, whatever the chip.
//!
//! On the RP2350 the answers come from its fuses (`otp`, `boot`), on another
//! chip from [`crate::port`].  A host build is an unlocked device with chip
//! number 0.

/// The chip's own number (public; 0 if it can't be read).
pub fn chip_id() -> u64 {
    #[cfg(rp)]
    return embassy_rp::otp::get_chipid().unwrap_or(0);
    #[cfg(port)]
    return crate::port::chip().id();
    #[cfg(not(any(rp, port)))]
    0
}

/// [`chip_id`] as text: the USB serial number, and what EXTRAS `6C` answers.
/// `0001` if the chip's number can't be read.
pub fn serial(buf: &mut [u8; 16]) -> &str {
    let id = chip_id();
    if id == 0 {
        return "0001";
    }
    for (i, c) in buf.iter_mut().enumerate() {
        *c = b"0123456789ABCDEF"[((id >> (60 - 4 * i)) & 0xF) as usize];
    }
    core::str::from_utf8(buf).unwrap_or("0001")
}

#[cfg(rp)]
fn boot_flag(flag: u32) -> bool {
    embassy_rp::otp::read_raw_word(super::otp_layout::BOOT_FLAGS_ROW as usize)
        .is_ok_and(|flags| flags & flag != 0)
}

#[cfg(port)]
fn locks() -> crate::port::Locks {
    crate::port::chip().locks()
}

/// The storage key is this chip's secret.
pub fn provisioned() -> bool {
    #[cfg(rp)]
    return super::otp::Otp::new().is_provisioned();
    #[cfg(port)]
    return locks().key_secret;
    #[cfg(not(any(rp, port)))]
    false
}

/// The same, as decided at boot: the storage key in use is secret.
pub fn storage_key_provisioned() -> bool {
    #[cfg(rp)]
    return super::otp::storage_key_provisioned();
    #[cfg(port)]
    return crate::port::storage_key_is_secret();
    #[cfg(not(any(rp, port)))]
    false
}

/// Everything that has to be locked for daily use is locked.
pub fn production_mode() -> bool {
    #[cfg(rp)]
    return boot_flag(super::otp_layout::BOOT_FLAG_PRODUCTION_MODE);
    #[cfg(port)]
    {
        let l = locks();
        l.debug_closed && l.loader_fixed && l.key_secret
    }
    #[cfg(not(any(rp, port)))]
    false
}

pub fn debug_closed() -> bool {
    #[cfg(rp)]
    return boot_flag(super::otp_layout::BOOT_FLAG_JTAG_DISABLED);
    #[cfg(port)]
    return locks().debug_closed;
    #[cfg(not(any(rp, port)))]
    false
}

/// No code after start-up can read what the storage key is made from.
pub fn storage_key_hidden() -> bool {
    #[cfg(rp)]
    return super::otp::key_page_locked();
    // The STM32U5's hardware key never leaves its cipher block.
    #[cfg(port)]
    return locks().key_secret;
    #[cfg(not(any(rp, port)))]
    false
}

/// Only signed firmware starts.
pub fn secure_boot() -> bool {
    #[cfg(rp)]
    return super::boot::is_secure_boot_enabled();
    #[cfg(port)]
    return locks().loader_fixed;
    #[cfg(not(any(rp, port)))]
    false
}

pub fn glitch_detector_armed() -> bool {
    #[cfg(rp)]
    return super::anti_glitch::is_glitch_detector_armed();
    #[cfg(port)]
    return locks().tamper_on;
    #[cfg(not(any(rp, port)))]
    false
}
