//! Post-quantum additions for pico2hsm.
//!
//! - [`mldsa`]: ML-DSA-65 (FIPS 204) where the stored private key is only
//!   the 32-byte seed.
//! - [`shamir`]: a T-of-N split of the DKEK, so that no single person or
//!   file can restore a key backup.
#![cfg_attr(not(test), no_std)]
#![deny(unsafe_op_in_unsafe_fn)]

pub mod mldsa;
pub mod shamir;
