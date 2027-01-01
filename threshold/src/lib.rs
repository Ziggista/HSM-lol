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
#![allow(clippy::chunks_exact_to_as_chunks)] // The sizes are in the calls.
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
mod repair;
mod ring;
#[doc(hidden)]
pub mod sets;
mod share;
mod sign;
mod simd;
#[allow(unsafe_code)]
mod slot;
mod steer;

use keygen::keygen;
pub use link::CHUNK;
pub use params::{Row, ROWS};
pub use repair::repair_code;
use repair::{help, restore};
pub use sets::{Parties, Party};
pub use share::{Share, SHARE};
use sign::sign;
pub use slot::{Ask, Slot, Status};

pub type Digest = [u8; 64];
pub type Key = [u8; 32];

/// Words of 64 bits that a session works in.
const SPACE: usize = 60 * 1024 / 8;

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

/// What a person is asked to approve.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Job {
    /// A new key.
    Make,
    /// A signature by these parties.
    Sign(Parties),
    /// A new box in the place of this party, which is lost. At the new box itself this is its own number.
    Replace(Party),
}

/// What a person approves, for a screen.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Show {
    /// The threshold, the number of parties and this party.
    pub t: u16,
    pub n: u16,
    pub party: Party,
    pub job: Job,
    /// The code of the key, the message or the new box. All boxes that take part and the PC show the same.
    pub code: [u8; CODE],
}

/// The bytes of a code on the screen. Nobody finds two keys or messages with one code of this length.
pub const CODE: usize = 15;
/// A code in the letters A to Z and the digits 2 to 7, which are hard to take for one another.
pub fn code_text(code: &[u8; CODE]) -> [u8; 24] {
    let mut out = [0; 24];
    for (b, out) in code.chunks_exact(5).zip(out.chunks_exact_mut(8)) {
        let x = b.iter().fold(0u64, |x, &b| x << 8 | u64::from(b));
        for (m, o) in out.iter_mut().enumerate() {
            *o = b"ABCDEFGHIJKLMNOPQRSTUVWXYZ234567"[(x >> (35 - 5 * m)) as usize % 32];
        }
    }
    out
}
/// The code of a message: the first bytes of SHAKE256 of the length of its context, the context and the message.
pub fn message_code(ctx: &[u8], msg: &[u8]) -> [u8; CODE] {
    let mut s = keccak::Xof::shake256();
    s.absorb(&[ctx.len() as u8]);
    s.absorb(ctx);
    s.absorb(msg);
    s.digest()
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
