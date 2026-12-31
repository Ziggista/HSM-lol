//! The SE052F.  Only asks it to restart its link, which it answers with a
//! description of itself: no key, counter or setting is touched.

use crate::{Delay, Step};

pub const ADDRESS: u8 = 0x48;

pub trait Bus: Delay {
    /// `false`: nobody answered at that address.
    fn write(&mut self, addr: u8, data: &[u8]) -> bool;
    fn read(&mut self, addr: u8, data: &mut [u8]) -> bool;
    /// Hold the chip in reset.
    fn reset(&mut self, on: bool);
    /// Are both wires high while nobody talks?
    fn idle_high(&mut self) -> bool;
}

/// CRC-16/X-25, as NXP's UM11225 has it, low byte first.
pub fn crc(data: &[u8]) -> [u8; 2] {
    let mut c = 0xFFFFu16;
    for &b in data {
        c ^= u16::from(b);
        for _ in 0..8 {
            c = (c >> 1) ^ (0x8408 * (c & 1));
        }
    }
    (!c).to_le_bytes()
}

const RESTART: [u8; 5] = [0x5A, 0xCF, 0x00, 0x37, 0x7F];

pub fn test(b: &mut impl Bus) -> Step {
    if !b.idle_high() {
        return Err("a wire is stuck low, or a pull-up is missing");
    }
    b.reset(true);
    b.delay_us(20_000);
    if b.write(ADDRESS, &RESTART) {
        b.reset(false);
        return Err("answers while held in reset: check its reset leg");
    }
    b.reset(false);
    b.delay_us(100_000);
    if !(0..20).any(|_| {
        b.delay_us(10_000);
        b.write(ADDRESS, &RESTART)
    }) {
        return Err("no answer");
    }
    let mut f = [0u8; 64];
    if !(0..200).any(|_| {
        b.delay_us(2_000);
        b.read(ADDRESS, &mut f)
    }) {
        return Err("takes a command but sends nothing");
    }
    let n = usize::from(f[2]);
    if f[..2] != [0xA5, 0xEF] || n == 0 || n > f.len() - 5 {
        return Err("sends nonsense");
    }
    if crc(&f[..3 + n]) != [f[3 + n], f[4 + n]] {
        return Err("sends damaged data");
    }
    Ok(())
}
