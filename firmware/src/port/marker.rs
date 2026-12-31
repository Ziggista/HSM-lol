//! The build marker: four bytes that `image.py make` puts in the signed
//! header of an image, and the two debug lights that show its checksum.
//!
//! A label, not protection: whoever has an image can read its marker, and
//! one other marker in four has the same checksum.  It changes two lights
//! and nothing else, never what the firmware does.

use pico2hsm_u5boot::image::MARKER_AT;

/// Debug lights 6 and 7, which have no other meaning.
pub const SHIFT: u32 = 6;
const _: () = assert!(super::panel::ERRORS >> SHIFT == 0);

/// The last step before the lights' byte (1 = lit) leaves the chip:
/// `errors`, with the checksum of the marker in the image that starts at
/// `image` in the top two bits.
///
/// The checksum is the marker's 16 pairs of bits, all XORed together.  Any
/// one bit changed changes it, and no marker (zeros, or blank flash) gives
/// 0: both lights dark.
///
/// # Safety
/// `image` is aligned to 4 and its header can be read.
#[cfg(target_arch = "arm")]
#[unsafe(naked)]
pub unsafe extern "C" fn stamp(errors: u8, image: *const u8) -> u8 {
    core::arch::naked_asm!(
        "ldr r2, [r1, #{at}]",
        "eor r2, r2, r2, lsr #16",
        "eor r2, r2, r2, lsr #8",
        "eor r2, r2, r2, lsr #4",
        "eor r2, r2, r2, lsr #2",
        "bfi r0, r2, #{shift}, #2",
        "bx lr",
        at = const MARKER_AT,
        shift = const SHIFT,
    )
}
