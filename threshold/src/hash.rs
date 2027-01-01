//! Framed inputs of SHAKE256 and the keyed function F, as Rime defines them, taken in pieces.
use crate::keccak::{Stream, Xof};
use crate::{Digest, Key};
use zeroize::{Zeroize, Zeroizing};

/// A framed input: a head of 64 bytes, then each part after its length in eight bytes.
#[derive(Clone)]
pub struct Framed(Xof);

fn framed(form: &[u8], tag: &[u8]) -> Framed {
    let mut head = [0; 64];
    head[..form.len()].copy_from_slice(form);
    head[form.len()..form.len() + tag.len()].copy_from_slice(tag);
    let mut x = Xof::shake256();
    x.absorb(&head);
    Framed(x)
}
/// The hash of key generation's frame.
pub fn hk(tag: &[u8]) -> Framed {
    framed(b"rime/keygen/", tag)
}
/// The hash of the masked form at ML-DSA-87.
pub fn h(tag: &[u8]) -> Framed {
    framed(b"rime/masked-87/", tag)
}

impl Framed {
    /// Opens a part of len bytes, which calls of `more` then bring.
    pub fn open(&mut self, len: usize) {
        self.0.absorb(&(len as u64).to_le_bytes());
    }
    pub fn more(&mut self, x: &[u8]) {
        self.0.absorb(x);
    }
    pub fn part(mut self, x: &[u8]) -> Self {
        self.open(x.len());
        self.more(x);
        self
    }
    pub fn word(self, x: u16) -> Self {
        self.part(&x.to_le_bytes())
    }
    pub fn public<const N: usize>(self) -> [u8; N] {
        self.0.digest()
    }
    pub fn secret<const N: usize>(self) -> Zeroizing<[u8; N]> {
        let mut out = Zeroizing::new([0; N]);
        self.0.finish().squeeze(&mut out[..]);
        out
    }
    pub fn stream(self) -> Stream {
        self.0.finish()
    }
}

/// 136 bytes of F.
pub type Block = [u8; 136];

/// F under one key, purpose and label: KMACXOF256 on the purpose, a counter and the label, read to one block.
pub struct F {
    keyed: Xof,
    input: [u8; 69],
}
impl F {
    pub fn new(key: &Key, purpose: u8, label: &Digest) -> Self {
        let mut input = [purpose; 69];
        input[5..].copy_from_slice(label);
        Self {
            keyed: Xof::kmac256(key, b"rime"),
            input,
        }
    }
    pub fn block(&mut self, counter: u32, out: &mut [u8]) {
        self.input[1..5].copy_from_slice(&counter.to_le_bytes());
        let mut x = self.keyed.clone();
        x.absorb(&self.input);
        x.finish_kmac().squeeze(out);
    }
}
impl Drop for F {
    fn drop(&mut self) {
        self.input.zeroize();
    }
}

/// The purposes of F.
pub const ID: u8 = 1;
pub const NONCE: u8 = 2;
pub const MASK: u8 = 3;
pub const TAG: u8 = 4;
pub const COIN: u8 = 5;
pub const PIECE: u8 = 7;

/// The first counter of F for the parties i and j.
pub fn pair_number(i: u16, j: u16) -> u32 {
    (u32::from(i.min(j)) << 8) | (u32::from(i.max(j)) << 20)
}
