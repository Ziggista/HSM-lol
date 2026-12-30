//! SCP03 (GlobalPlatform 2.3 Amendment D) with AES-128 at its highest
//! level: commands and answers are both encrypted and authenticated.

use aes::cipher::block_padding::NoPadding;
use aes::cipher::{BlockDecryptMut, BlockEncrypt, BlockEncryptMut, KeyInit, KeyIvInit};
use aes::Aes128;
use cmac::{Cmac, Mac};
use subtle::ConstantTimeEq;
use zeroize::{Zeroize, ZeroizeOnDrop};

pub const KEY: usize = 16;
const MAC: usize = 8;
/// C-MAC, C-DECRYPTION, R-MAC and R-ENCRYPTION.
const LEVEL: u8 = 0x33;

/// The three keys of one key set.
#[derive(Clone, Default, PartialEq, Eq, Zeroize, ZeroizeOnDrop)]
pub struct Keys {
    pub enc: [u8; KEY],
    pub mac: [u8; KEY],
    pub dek: [u8; KEY],
}

pub fn block(key: &[u8; KEY], data: &[u8; 16]) -> [u8; 16] {
    let mut b = (*data).into();
    Aes128::new(key.into()).encrypt_block(&mut b);
    b.into()
}

fn mac(key: &[u8; KEY], parts: &[&[u8]]) -> [u8; 16] {
    let mut m = <Cmac<Aes128> as Mac>::new(key.into());
    for p in parts {
        m.update(p);
    }
    m.finalize().into_bytes().into()
}

/// The derivation of SCP03 4.1.5; `bits` is the length asked for.
pub fn derive(key: &[u8; KEY], constant: u8, bits: u8, challenges: &[u8; 16]) -> [u8; 16] {
    let mut label = [0u8; 16];
    label[11] = constant;
    label[14] = bits;
    label[15] = 1;
    mac(key, &[&label, challenges])
}

pub const CARD_CRYPTOGRAM: u8 = 0;
pub const HOST_CRYPTOGRAM: u8 = 1;
pub const S_ENC: u8 = 4;
pub const S_MAC: u8 = 6;
pub const S_RMAC: u8 = 7;

/// An open channel.  Any error closes it: drop it then.
#[derive(Zeroize, ZeroizeOnDrop)]
pub struct Channel {
    enc: [u8; KEY],
    mac: [u8; KEY],
    rmac: [u8; KEY],
    chain: [u8; 16],
    counter: u32,
}

/// The answer's MAC, padding or form is wrong.
#[derive(Debug)]
pub struct Tampered;

impl Channel {
    /// Check the chip's answer to INITIALIZE UPDATE against `keys`.  If it
    /// is right, this is the channel and the EXTERNAL AUTHENTICATE command
    /// that opens it.  If not, `None`: then **send nothing**, because the
    /// chip locks itself for good after 60 failed authentications.
    pub fn answer(keys: &Keys, host: &[u8; 8], answer: &[u8]) -> Option<(Self, [u8; 21])> {
        // Key diversification data (10), key information (3), challenge
        // (8), cryptogram (8) and, from some chips, a sequence counter (3).
        if !matches!(answer.len(), 29 | 32) {
            return None;
        }
        let mut ch = [0u8; 16];
        ch[..8].copy_from_slice(host);
        ch[8..].copy_from_slice(&answer[13..21]);
        let mut c = Channel {
            enc: derive(&keys.enc, S_ENC, 128, &ch),
            mac: derive(&keys.mac, S_MAC, 128, &ch),
            rmac: derive(&keys.mac, S_RMAC, 128, &ch),
            chain: [0; 16],
            counter: 1,
        };
        let card = derive(&c.mac, CARD_CRYPTOGRAM, 64, &ch);
        if !bool::from(card[..8].ct_eq(&answer[21..29])) {
            return None;
        }
        let mut cmd = [0u8; 21];
        cmd[..5].copy_from_slice(&[0x84, 0x82, LEVEL, 0, 16]);
        cmd[5..13].copy_from_slice(&derive(&c.mac, HOST_CRYPTOGRAM, 64, &ch)[..8]);
        c.chain = mac(&c.mac, &[&[0; 16], &cmd[..13]]);
        cmd[13..].copy_from_slice(&c.chain[..MAC]);
        Some((c, cmd))
    }

    fn iv(&self, answer: bool) -> [u8; 16] {
        let mut b = [0u8; 16];
        b[0] = u8::from(answer) << 7;
        b[12..].copy_from_slice(&self.counter.to_be_bytes());
        block(&self.enc, &b)
    }

    /// Protect a command in place: the header, a gap for Lc, and `len`
    /// bytes of data from `buf[5]` on, at least one.  Returns its new
    /// length, or `None` if it gets too long.
    pub fn wrap(&mut self, buf: &mut [u8], len: usize) -> Option<usize> {
        let padded = (len / 16 + 1) * 16;
        let end = 5 + padded;
        if end + MAC > buf.len().min(super::t1::MAX_INF) {
            return None;
        }
        buf[5 + len..end].fill(0);
        buf[5 + len] = 0x80;
        cbc::Encryptor::<Aes128>::new(&self.enc.into(), &self.iv(false).into())
            .encrypt_padded_mut::<NoPadding>(&mut buf[5..end], padded)
            .ok()?;
        buf[0] |= 4;
        buf[4] = (padded + MAC) as u8;
        self.chain = mac(&self.mac, &[&self.chain, &buf[..end]]);
        buf[end..end + MAC].copy_from_slice(&self.chain[..MAC]);
        Some(end + MAC)
    }

    /// Check and decrypt an answer in place.  Returns the length of the
    /// data and the status word.  **Only 9000 is authenticated**: the chip
    /// sends every other status bare.
    pub fn unwrap(&mut self, buf: &mut [u8]) -> Result<(usize, u16), Tampered> {
        let body = buf.len().checked_sub(2).ok_or(Tampered)?;
        let sw = u16::from_be_bytes([buf[body], buf[body + 1]]);
        let iv = self.iv(true);
        self.counter = self.counter.checked_add(1).ok_or(Tampered)?;
        if sw != 0x9000 {
            return if body == 0 {
                Ok((0, sw))
            } else {
                Err(Tampered)
            };
        }
        let data = body.checked_sub(MAC).ok_or(Tampered)?;
        let want = mac(&self.rmac, &[&self.chain, &buf[..data], &buf[body..]]);
        if !bool::from(want[..MAC].ct_eq(&buf[data..body])) {
            return Err(Tampered);
        }
        if data == 0 {
            return Ok((0, sw));
        }
        let clear = cbc::Decryptor::<Aes128>::new(&self.enc.into(), &iv.into())
            .decrypt_padded_mut::<NoPadding>(&mut buf[..data])
            .map_err(|_| Tampered)?;
        let n = clear.iter().rposition(|&b| b != 0).ok_or(Tampered)?;
        if clear[n] != 0x80 {
            return Err(Tampered);
        }
        Ok((n, sw))
    }
}
