//! Four bytes at a time in one word: the Cortex-M7 has instructions for this, and other machines take
//! plain code with the same results. For public data alone.

/// Defines an operation by its instruction and by its plain code on a byte.
macro_rules! bytes {
    ($name:ident, $instruction:literal, $plain:expr) => {
        #[inline(always)]
        #[allow(unsafe_code)]
        pub fn $name(a: u32, b: u32) -> u32 {
            #[cfg(dsp)]
            {
                let out: u32;
                // SAFETY: one instruction on registers. It may set flags, which the block does not claim to keep.
                unsafe {
                    core::arch::asm!(concat!($instruction, " {}, {}, {}"), out(reg) out, in(reg) a, in(reg) b,
                        options(pure, nomem, nostack))
                };
                out
            }
            #[cfg(not(dsp))]
            {
                let (a, b) = (a.to_le_bytes(), b.to_le_bytes());
                let f: fn(u8, u8) -> u8 = $plain;
                u32::from_le_bytes([f(a[0], b[0]), f(a[1], b[1]), f(a[2], b[2]), f(a[3], b[3])])
            }
        }
    };
}
bytes!(add, "uadd8", |a, b| a.wrapping_add(b));
bytes!(add_sat, "uqadd8", |a, b| a.saturating_add(b));
bytes!(sub_sat, "uqsub8", |a, b| a.saturating_sub(b));

/// The word at the start of b.
#[inline(always)]
pub fn load(b: &[u8]) -> u32 {
    u32::from_le_bytes([b[0], b[1], b[2], b[3]])
}
/// The same byte four times.
#[inline(always)]
pub fn four(x: u8) -> u32 {
    u32::from(x) * 0x0101_0101
}
/// The sum of the four bytes.
#[inline(always)]
pub fn sum(x: u32) -> u32 {
    let pairs = (x & 0x00ff_00ff) + ((x >> 8) & 0x00ff_00ff);
    (pairs & 0xffff) + (pairs >> 16)
}
/// The sum of the squares of the four bytes, for bytes below 128.
#[inline(always)]
pub fn squares(x: u32) -> u32 {
    x.to_le_bytes()
        .iter()
        .map(|&b| u32::from(b) * u32::from(b))
        .sum()
}
