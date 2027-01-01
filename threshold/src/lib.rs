//! One signer of a threshold ML-DSA-87 key: t of n boxes make one ordinary ML-DSA-87 signature, and no box or PC ever
//! holds the whole key.
//!
//! The protocol is Rime's masked form in bound sessions (suite byte 131), from note 000001 of Anthropic's crypto-notes.
//! A box that runs this crate gives the same bytes as Rime's own library, which the tests in `threshold/pc` compare. The
//! library holds all of a session in memory, up to 2.7 MB. This crate keeps a few digests and makes the rest again when
//! it is needed: each nonce follows from a token of 64 bytes, and the PC sends public data a second time, which the box
//! checks against the hash of the first. See `README.md` for what this costs and what has not been reviewed.
#![cfg_attr(not(test), no_std)]
#![deny(unsafe_code)]
#![allow(clippy::needless_range_loop)] // Several arrays share most indices here.

mod gauss;
#[doc(hidden)]
pub mod hash;
mod keccak;
mod keycheck;
mod keygen;
mod link;
#[doc(hidden)]
pub mod params;
mod ring;
#[doc(hidden)]
pub mod sets;
mod share;
mod sign;
mod simd;
mod steer;

pub use gauss::Bench;
pub use keygen::{keygen, CODE};
pub use link::{Link, Want, CHUNK};
pub use params::{Row, ROWS};
pub use sets::{Parties, Party};
pub use share::{Share, SHARE};
pub use sign::sign;

pub type Digest = [u8; 64];
pub type Key = [u8; 32];

/// Words of 64 bits that a session works in, beside the [Bench] of a single draw.
pub const SPACE: usize = 59 * 1024 / 8;

/// Why a step ended. The session is over in each case.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Abort {
    /// Another party's value or a rare failure of chance. It does not show who is at fault.
    Nobody,
    /// The PC sent something that no honest PC sends.
    Coordinator,
    /// This party is at fault, or the PC.
    Party(Party),
    /// The request belongs to another session, key or step, or the person refused.
    Refused,
    /// The bytes do not decode.
    Malformed,
    /// The new key is one of the about one in a hundred that the key check refuses.
    KeyCheck,
}

/// What a person approves.
pub enum Show<'a> {
    /// The message that the device took last, by these signers.
    Sign { signers: Parties },
    /// A new key with a name that the PC gave, of which this box will be one party. All boxes must show one code.
    Group { t: u16, n: u16, party: Party, name: &'a [u8], code: [u8; CODE] },
}

/// What the box around a session gives it.
pub trait Device {
    /// Fills out with random bytes.
    fn random(&mut self, out: &mut [u8]);
    /// Takes the next piece of the message to sign, for the screen. An empty piece starts a message.
    fn message(&mut self, piece: &[u8]);
    /// Takes what a person has to see before they approve.
    fn show(&mut self, what: &Show<'_>);
    /// Calls f with room for one draw of a nonce: 97 KB, zeros before and after. The box chooses a place that is free
    /// between two calls, such as its stack.
    fn bench(&mut self, f: &mut dyn FnMut(&mut Bench));
}

/// The first T of the space, and the space after it.
fn take<T: bytemuck::Pod>(space: &mut [u64]) -> (&mut T, &mut [u64]) {
    let (head, rest) = space.split_at_mut(size_of::<T>().div_ceil(8));
    let bytes = &mut bytemuck::cast_slice_mut(head)[..size_of::<T>()];
    (bytemuck::from_bytes_mut(bytes), rest)
}

/// Whether two byte strings are equal, without telling where they differ.
fn same(a: &[u8], b: &[u8]) -> bool {
    a.len() == b.len() && bool::from(subtle::ConstantTimeEq::ct_eq(a, b))
}
fn xor(a: &mut [u8], b: &[u8]) {
    for (a, b) in a.iter_mut().zip(b) {
        *a ^= b;
    }
}

/// 64 bytes of SHAKE256.
pub fn shake256(x: &[u8]) -> Digest {
    let mut s = keccak::Xof::shake256();
    s.absorb(x);
    s.digest()
}
