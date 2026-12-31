//! How far the chip has been locked down, from its option bytes.

use pico2hsm_u5boot::map;
use stm32_metapac::FLASH;

/// Read protection bytes.  Level 0 is open; level 2 has no debug access.
const RDP_0: u8 = 0xAA;
const RDP_2: u8 = 0xCC;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Options {
    pub trustzone: bool,
    /// Any protection level but 0: the hidden key is this chip's own.
    pub protected: bool,
    /// Protection level 2: no debugger, no boot ROM.
    pub debug_closed: bool,
    /// The chip always starts at the loader, which can't be written.
    pub loader_fixed: bool,
    /// The loader and the version log can be hidden, and are secure.
    pub loader_hides: bool,
}

pub fn read() -> Options {
    let optr = FLASH.optr().read();
    let rdp = optr.rdp().to_bits();
    let boot = FLASH.secbootadd0r().read();
    let wrp = FLASH.wrp1ar().read();
    let (wm, hdp) = (FLASH.secwm1r1().read(), FLASH.secwm1r2().read());
    let trustzone = optr.tzen();
    let written = |first: u8, last: u8| {
        u32::from(first) == map::LOADER && u32::from(last) == map::LOADER + map::LOADER_PAGES - 1
    };
    Options {
        trustzone,
        protected: rdp != RDP_0,
        debug_closed: rdp == RDP_2,
        loader_fixed: trustzone
            && boot.boot_lock()
            // The register holds address bits 31..7.
            && boot.secbootadd0() == crate::flash::BASE >> 7
            && !optr.swap_bank()
            && written(wrp.wrp1a_pstrt(), wrp.wrp1a_pend())
            && !wrp.unlock(),
        loader_hides: trustzone
            && wm.secwm1_pstrt() == 0
            && wm.secwm1_pend() == 0xFF
            && hdp.hdp1en()
            && u32::from(hdp.hdp1_pend()) == map::HIDDEN_PAGES - 1,
    }
}
