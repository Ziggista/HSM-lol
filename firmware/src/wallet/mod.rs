//! Bitcoin multisig signing (feature `wallet`).  Test networks only.
//!
//! The rules are in the `pico2hsm-wallet` crate: it decides from the bytes
//! of a PSBT and a registered wallet what a transaction does, and never sees
//! a private key.  This module has the two halves it doesn't know:
//!
//! - [`keys`]: the key, its 24 words and signing;
//! - [`screen`]: the pages on the board's screen and the two buttons.
//!
//! `protocol/sc_hsm/commands/wallet.rs` has the commands.
//!
//! A wallet key signs nothing but a transaction that passed the checks and
//! was approved page by page: `key_policy::authorize_use`, which every other
//! use of a stored key goes through, refuses it.

pub mod keys;
pub mod screen;
