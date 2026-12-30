//! The firmware image version: the IMAGE_DEF VERSION item the bootrom
//! compares between A/B slots (`image_def`), and the version GET
//! PROVISIONING STATUS reports.  Compiled on the host too.

/// Parse a decimal `u16` at compile time (values the build script passes).
pub(crate) const fn parse_u16(s: &str) -> u16 {
    let b = s.as_bytes();
    let mut i = 0;
    let mut v: u32 = 0;
    while i < b.len() {
        assert!(b[i].is_ascii_digit(), "decimal digit");
        v = v * 10 + (b[i] - b'0') as u32;
        assert!(v <= 0xFFFF, "decimal value too large for u16");
        i += 1;
    }
    v as u16
}

/// The rollback version, 0 in builds without the `rollback` feature.  With
/// secure boot on, the bootrom burns it into the fuses at the first start,
/// and refuses every image with a lower one from then on, whoever signed it.
/// Raise it only in a release that closes a security hole; at most
/// [`ROLLBACK_MAX`], for the life of a board.
pub const ROLLBACK: u16 = if cfg!(feature = "rollback") { 1 } else { 0 };
/// Fuses that hold it: DEFAULT_BOOT_VERSION0 and 1, the rows the RP2350 sets
/// aside for this; three copies each (majority), 24 bits.
pub const ROLLBACK_ROWS: [u16; 2] = [0x04E, 0x051];
pub const ROLLBACK_MAX: u16 = 24 * ROLLBACK_ROWS.len() as u16 - 1;
const _: () = assert!(ROLLBACK <= ROLLBACK_MAX);

/// Image version (build.rs: crate version, or `PICO2HSM_IMAGE_VERSION`):
/// with a partition table, the bootrom boots the higher of the A/B images.
pub const IMAGE_MAJOR: u16 = parse_u16(env!("PICO2HSM_IMAGE_MAJOR"));
/// Minor version: `minor * 256 + patch`.
pub const IMAGE_MINOR: u16 = parse_u16(env!("PICO2HSM_IMAGE_MINOR"));
