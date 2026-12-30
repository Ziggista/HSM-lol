//! Internal flash as an STM32U5 offers it.

/// Programming unit: written once per erase, a second time only with zeros.
pub const QUAD: usize = 16;
/// Erase unit.
pub const PAGE: u32 = 8192;

/// Memory-mapped flash.  Addresses are offsets from the start of internal
/// flash.
pub trait PageFlash: Sync {
    /// Read `buf.len()` bytes; `false` if any of them is uncorrectable
    /// (the content of `buf` is then unspecified).
    fn read(&self, at: u32, buf: &mut [u8]) -> bool;
    /// Program one aligned quad-word and read it back.
    fn program(&self, at: u32, quad: &[u8; QUAD]) -> bool;
    fn erase(&self, page: u32) -> bool;
}
