//! Persistent storage (docs/STORAGE_V2.md).
//!
//! ```text
//! keystore region (QMI flash or the SD card)   store_v2.rs   journal, snapshots, objects
//!    ↑                                         keystore_v2.rs  KeyStore over it (BoardKeyStore)
//! internal flash, every board:                 binding.rs      the binding block ring
//!                                              retry_counter.rs counter log v2 (retry counters,
//!                                                              device values, the anchor)
//!                                              rsa_pool.rs     the RSA key pool
//! ```
//!
//! `flash_layout.rs` places the internal-flash regions; `flash_chip.rs`
//! and `sdcard.rs` are the drivers.  The 1.x filesystem, RAID-1, WAL and
//! multi-chip layers were removed in 2.0 (STORAGE_V2 §12).

pub mod binding;
pub mod crc32;
pub mod flash_layout;
#[cfg(any(feature = "stm32h7s3", test))]
pub mod health_log;
pub mod keystore;
pub mod keystore_v2;
pub mod mirror;
#[cfg(test)]
mod mirror_tests;
pub mod retry_counter;
#[cfg(feature = "rsa")]
pub mod rsa_pool;
pub mod store_v2;
#[cfg(test)]
mod store_v2_tests;
pub mod twin_log;
#[cfg(any(feature = "stm32h7s3", test))]
pub mod vouched;
#[cfg(any(feature = "stm32h7s3", test))]
pub mod vouched_store;
pub mod wear;
pub use keystore::{KeyStore, SoPin, SoPinHome, StoreReport, StoreState};

pub use keystore::NullKeyStore;

// The following sub-modules use embassy-rp / embassy-time / defmt and can
// only compile for ARM bare-metal targets.
#[cfg(rp)]
pub mod board_chips;
#[cfg(rp)]
pub mod flash_chip;
#[cfg(rp)]
pub mod integrity;
#[cfg(rp)]
pub mod sdcard;

#[cfg(rp)]
pub use board_chips::BoardChip;
#[cfg(rp)]
pub use board_chips::{BoardKeyStore, BoardStoreChip};

/// The retry-counter log on internal flash, as every board uses it.
#[cfg(all(rp, not(feature = "mirror")))]
pub type BoardCounterLog = retry_counter::CounterLog<flash_chip::QmiCounterFlash>;
/// The same on a mirrored board: two copies.
#[cfg(all(rp, feature = "mirror"))]
pub type BoardCounterLog =
    retry_counter::CounterLog<twin_log::TwinLog<flash_chip::QmiLogCopyA, flash_chip::QmiLogCopyB>>;

/// The same store on another chip (`crate::port`).
#[cfg(all(port, feature = "rsa"))]
pub use crate::port::run::BoardPoolRegion;
#[cfg(port)]
pub use crate::port::run::{BoardCounterLog, BoardKeyStore, BoardStoreChip};

/// The RSA key pool region on internal flash, as every board uses it.
#[cfg(all(rp, feature = "rsa"))]
pub type BoardPoolRegion = rsa_pool::PoolRegion<flash_chip::QmiPoolFlash>;
