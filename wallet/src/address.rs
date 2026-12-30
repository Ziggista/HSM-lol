//! Output scripts as the address text the user compares.

use crate::{policy::checksum, Network};

/// Longest address: `bcrt1` with a 32-byte program.
pub const MAX_ADDRESS: usize = 64;

/// An address as ASCII text.
#[derive(Clone, Copy, PartialEq, Eq)]
pub struct Address {
    text: [u8; MAX_ADDRESS],
    len: usize,
}

impl core::fmt::Debug for Address {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.write_str(self.as_str())
    }
}

impl Address {
    pub fn as_str(&self) -> &str {
        core::str::from_utf8(&self.text[..self.len]).unwrap_or("")
    }

    /// `None` for a script that has no address, `OP_RETURN` included.
    pub fn from_script(script: &[u8], network: Network) -> Option<Self> {
        match script {
            [0x00, 20, p @ ..] if p.len() == 20 => Some(segwit(0, p, network)),
            [0x00, 32, p @ ..] if p.len() == 32 => Some(segwit(0, p, network)),
            [0x51, 32, p @ ..] if p.len() == 32 => Some(segwit(1, p, network)),
            [0x76, 0xA9, 20, h @ .., 0x88, 0xAC] if h.len() == 20 => base58(0x6F, h),
            [0xA9, 20, h @ .., 0x87] if h.len() == 20 => base58(0xC4, h),
            _ => None,
        }
    }
}

fn base58(version: u8, hash: &[u8]) -> Option<Address> {
    let mut data = [0; 21];
    data[0] = version;
    data[1..].copy_from_slice(hash);
    let mut text = [0; MAX_ADDRESS];
    let len = base58check(&data, &mut text)?;
    Some(Address { text, len })
}

/// Base58 with a checksum, for addresses and `tpub...` keys (up to 78 bytes).
/// Returns the length written, or `None` if `out` is too short.
pub fn base58check(data: &[u8], out: &mut [u8]) -> Option<usize> {
    const ALPHABET: &[u8; 58] = b"123456789ABCDEFGHJKLMNPQRSTUVWXYZabcdefghijkmnopqrstuvwxyz";
    let mut len = 0;
    for &byte in data.iter().chain(&checksum(data)) {
        let mut carry = u32::from(byte);
        for d in &mut out[..len] {
            carry += u32::from(*d) << 8;
            *d = (carry % 58) as u8;
            carry /= 58;
        }
        while carry > 0 {
            *out.get_mut(len)? = (carry % 58) as u8;
            carry /= 58;
            len += 1;
        }
    }
    for _ in data.iter().take_while(|&&b| b == 0) {
        *out.get_mut(len)? = 0;
        len += 1;
    }
    out[..len].reverse();
    for d in &mut out[..len] {
        *d = ALPHABET[usize::from(*d)];
    }
    Some(len)
}

/// Bech32 (version 0, BIP 173) or Bech32m (version 1, BIP 350).
fn segwit(version: u8, program: &[u8], network: Network) -> Address {
    const ALPHABET: &[u8; 32] = b"qpzry9x8gf2tvdw0s3jn54khce6mua7l";
    let prefix: &[u8] = match network {
        Network::Test => b"tb",
        Network::Regtest => b"bcrt",
    };
    let mut a = Address {
        text: [0; MAX_ADDRESS],
        len: 0,
    };
    let mut check = 1u32;
    for &c in prefix {
        step(&mut check, c >> 5);
        a.push(c);
    }
    step(&mut check, 0);
    for &c in prefix {
        step(&mut check, c & 31);
    }
    a.push(b'1');
    let mut put = |a: &mut Address, v: u8| {
        step(&mut check, v);
        a.push(ALPHABET[usize::from(v)]);
    };
    put(&mut a, version);
    let (mut bits, mut held) = (0u32, 0);
    for &b in program {
        bits = (bits << 8 | u32::from(b)) & 0xFFF;
        held += 8;
        while held >= 5 {
            held -= 5;
            put(&mut a, (bits >> held & 31) as u8);
        }
    }
    if held > 0 {
        put(&mut a, (bits << (5 - held) & 31) as u8);
    }
    for _ in 0..6 {
        step(&mut check, 0);
    }
    check ^= if version == 0 { 1 } else { 0x2BC8_30A3 };
    for i in (0..6).rev() {
        a.push(ALPHABET[(check >> (5 * i) & 31) as usize]);
    }
    a
}

fn step(check: &mut u32, value: u8) {
    const GENERATOR: [u32; 5] = [
        0x3B6A_57B2,
        0x2650_8E6D,
        0x1EA1_19FA,
        0x3D42_33DD,
        0x2A14_62B3,
    ];
    let top = *check >> 25;
    *check = (*check & 0x1FF_FFFF) << 5 ^ u32::from(value);
    for (i, g) in GENERATOR.iter().enumerate() {
        if top >> i & 1 == 1 {
            *check ^= g;
        }
    }
}

impl Address {
    /// Never past the end: `MAX_ADDRESS` is the longest result.
    fn push(&mut self, c: u8) {
        if let Some(t) = self.text.get_mut(self.len) {
            *t = c;
            self.len += 1;
        }
    }
}
