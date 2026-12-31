//! Where everything is on the STM32U5A5: 8 KiB pages from the start of its
//! 4 MiB.  Pages 0..256 are bank 1, which code runs from, 256..512 bank 2.

/// First-stage loader: write-protected for good, hidden once it has run.
pub const LOADER: u32 = 0;
pub const LOADER_PAGES: u32 = 8;
/// The lowest version the loader accepts ([`crate::version`]): hidden with
/// the loader, but writable by it.
pub const VERSION: u32 = LOADER + LOADER_PAGES;
pub const VERSION_PAGES: u32 = 2;
/// The installed image.
pub const IMAGE: u32 = VERSION + VERSION_PAGES;
pub const IMAGE_PAGES: u32 = 103;
/// A new image waits here until the loader has checked it.
pub const STAGING: u32 = IMAGE + IMAGE_PAGES;
/// Binding ring, PIN counters, RSA key pool, tag log.
pub const STORE: u32 = STAGING + IMAGE_PAGES;
/// Says that a wipe was confirmed and isn't finished (the firmware's
/// `port::zeroise`); blank in normal use.
pub const WIPE: u32 = 256;
/// The key store, the rest of bank 2.
pub const KEYSTORE: u32 = 257;
pub const END: u32 = 512;

/// Pages hidden after start-up.
pub const HIDDEN_PAGES: u32 = LOADER_PAGES + VERSION_PAGES;

const _: () = assert!(STORE == 216 && STORE + 40 == 256);
