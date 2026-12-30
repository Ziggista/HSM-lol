//! Bitcoin multisig signer logic for pico2hsm.  Test networks only.
//!
//! The PC is not trusted.  It sends a PSBT (BIP 174); this crate works out
//! from the bytes and from a wallet registered earlier ([`Policy`]) where the
//! money goes, and refuses whatever it can't prove or show:
//!
//! 1. [`Review::open`] reads the PSBT and matches every input and the change
//!    to the wallet.
//! 2. [`Review::add_prev`] takes the earlier transaction of each input (in
//!    pieces, through [`PrevTx`]), because a SegWit v0 signature does not
//!    prove the amounts of the other inputs.
//! 3. [`Review::finish`] gives a [`Checked`] transaction: what to show, and
//!    the hashes to sign after the user has approved it.
//!
//! [`Session`] keeps all of this between the short messages of a smart card
//! connection.
//!
//! Only native P2WSH `sortedmulti` wallets, 2-of-2 up to 5-of-5, are known.
//! Private keys never enter this crate.  No heap, no `unsafe`.
#![cfg_attr(not(test), no_std)]
#![forbid(unsafe_code)]

mod address;
mod policy;
mod psbt;
mod read;
mod review;
mod session;
mod tx;

pub use address::{base58check, Address, MAX_ADDRESS};
pub use policy::{fingerprint, Cosigner, Network, Policy, ACCOUNT_PATH, MAX_COSIGNERS};
pub use psbt::Psbt;
pub use review::{Checked, Destination, Output, Review, SignInput, MAX_CHANGE_GAP};
pub use session::{Session, MAX_PSBT};
pub use tx::{PrevTx, MAX_INPUTS, MAX_OUTPUTS};

/// Why a wallet or a transaction was refused.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Error {
    /// Cut off, trailing bytes, or not in the standard form.
    Malformed,
    /// The same key twice in one PSBT map.
    DuplicateKey,
    /// More inputs, outputs or records than this crate handles.
    TooLarge,
    /// A PSBT version other than 0.
    PsbtVersion,
    /// A transaction version other than 1 to 3.
    TxVersion,
    /// The same coin is spent twice.
    DuplicateInput,
    /// An input that is already final.
    AlreadyFinal,
    /// A signature type other than SIGHASH_ALL.
    SighashType,
    /// A relative time lock, which this crate doesn't show.
    RelativeLock,
    /// An input that isn't from the registered wallet.
    ForeignInput,
    /// The earlier transaction of an input is missing.
    PrevTxMissing,
    /// An earlier transaction whose hash or output doesn't match.
    PrevTxMismatch,
    /// An output type that can't be shown as an address.
    UnknownOutput,
    /// An impossible amount, or more going out than coming in.
    Amount,
    /// The number of signers or signatures is outside 2..=5, or M > N.
    Threshold,
    /// A signer's key is invalid, for another network or path, or a repeat.
    BadCosigner,
    /// This device's own key isn't in the wallet.
    NotOurWallet,
    /// A step that has to come after another one.
    OutOfOrder,
}
