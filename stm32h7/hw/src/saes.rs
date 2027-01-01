//! The hidden per-chip key (DHUK), which only the SAES block can use.
//!
//! The storage key is made from two blocks encrypted under it.  Before the
//! chip is "Closed" the hidden key is the same in every chip, so this is a
//! secret only on a closed one, and closing changes it.

use crate::{get, set};
use stm32_metapac::RCC;

const POLLS: u32 = 2_000_000;
const SAES: usize = 0x4802_1000;
const CR: usize = SAES;
const SR: usize = SAES + 0x04;
const DINR: usize = SAES + 0x08;
const DOUTR: usize = SAES + 0x0C;
/// Words 0 to 3 of the key, the last one of the key first; 4 to 7 are at 0x30.
const KEYR: usize = SAES + 0x10;
const ISR: usize = SAES + 0x304;
const ICR: usize = SAES + 0x308;

const EN: u32 = 1;
const KEY_256: u32 = 1 << 18;
const KEY_DHUK: u32 = 1 << 28;
const BUSY: u32 = 1 << 3;
const KEYVALID: u32 = 1 << 7;
const CCF: u32 = 1;
/// Read or write error, key error, no random masks.
const ERRORS: u32 = 0b1110;

/// AES-256, FIPS 197 appendix C.3.
const TEST_KEY: [u32; 8] = [
    0x0001_0203,
    0x0405_0607,
    0x0809_0A0B,
    0x0C0D_0E0F,
    0x1011_1213,
    0x1415_1617,
    0x1819_1A1B,
    0x1C1D_1E1F,
];
const TEST_IN: [u8; 16] = 0x0011_2233_4455_6677_8899_AABB_CCDD_EEFF_u128.to_be_bytes();
const TEST_OUT: [u8; 16] = 0x8EA2_B7CA_5167_45BF_EAFC_4990_4B49_6089_u128.to_be_bytes();

/// Encrypt one block under `key`, or under the hidden key.
fn block(key: Option<&[u32; 8]>, input: &[u8; 16], out: &mut [u8]) -> bool {
    // Setting up fetches random masks from the noise source.
    if !crate::wait(POLLS, || get(SR) & BUSY == 0) || get(ISR) & ERRORS != 0 {
        return false;
    }
    // Encryption, one block by itself, no swapping.
    let mode = KEY_256 | if key.is_none() { KEY_DHUK } else { 0 };
    set(CR, mode);
    if let Some(key) = key {
        for (i, w) in key.iter().rev().enumerate() {
            set(KEYR + 4 * i + if i < 4 { 0 } else { 0x10 }, *w);
        }
    }
    if !crate::wait(POLLS, || get(SR) & (BUSY | KEYVALID) == KEYVALID) {
        return false;
    }
    set(CR, mode | EN);
    for w in input.chunks(4) {
        set(DINR, u32::from_be_bytes([w[0], w[1], w[2], w[3]]));
    }
    let done = crate::wait(POLLS, || get(ISR) & CCF != 0);
    for o in out.chunks_mut(4) {
        o.copy_from_slice(&get(DOUTR).to_be_bytes());
    }
    let ok = done && get(ISR) & ERRORS == 0;
    set(ICR, CCF);
    set(CR, mode);
    ok
}

/// Run `f` with the block on, and clear it afterwards.
fn on<R>(f: impl FnOnce() -> R) -> R {
    RCC.ahb3enr().modify(|w| w.set_saesen(true));
    let _ = RCC.ahb3enr().read();
    let r = f();
    RCC.ahb3rstr().modify(|w| w.set_saesrst(true));
    RCC.ahb3rstr().modify(|w| w.set_saesrst(false));
    r
}

/// A known answer from this AES, which no software test covers.
fn self_test() -> bool {
    let mut out = [0u8; 16];
    on(|| block(Some(&TEST_KEY), &TEST_IN, &mut out)) && out == TEST_OUT
}

fn derive(out: &mut [u8; 32]) -> bool {
    let (a, b) = out.split_at_mut(16);
    on(|| block(None, b"hsm-h7 storage 0", a) && block(None, b"hsm-h7 storage 1", b))
}

/// 32 bytes only this chip can compute (once closed).  Done twice and
/// compared, as ST advises against glitches; the noise source must run.
/// Not before the block has passed its own test.
pub fn chip_secret(out: &mut [u8; 32]) -> bool {
    let mut again = [0u8; 32];
    let ok = self_test() && derive(out) && derive(&mut again) && *out == again && *out != [0; 32];
    if !ok {
        out.fill(0);
    }
    for b in &mut again {
        // SAFETY: a valid byte; volatile so that the wipe stays.
        unsafe { core::ptr::write_volatile(b, 0) };
    }
    ok
}
