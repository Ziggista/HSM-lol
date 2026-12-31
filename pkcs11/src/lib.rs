//! PKCS#11 3.2 module for the ML-DSA and ML-KEM keys of a pico2hsm.
//!
//! RSA and EC keys of the same device are for OpenSC's own module, which knows
//! the SmartCard-HSM commands.  ML-DSA and ML-KEM have no standard commands on
//! that card, so OpenSC can't use those keys; this module does nothing else.
//!
//! The device decides everything that matters: it checks the PIN and waits
//! for its APPROVE button before each signature and each decapsulation.  This module holds no key,
//! keeps no PIN and can't skip the press.
//!
//! `card.rs` talks to the device, `api.rs` is PKCS#11, `table.rs` the
//! function tables.

mod api;
mod card;
mod table;

pub use api::{C_GetFunctionList, C_GetInterface, C_GetInterfaceList};

/// `Err` is the PKCS#11 return value.
type Rv<T> = Result<T, cryptoki_sys::CK_RV>;
