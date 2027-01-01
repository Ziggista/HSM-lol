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

fn block(input: &[u8; 16], out: &mut [u8]) -> bool {
    // Setting up fetches random masks from the noise source.
    if !crate::wait(POLLS, || get(SR) & BUSY == 0) || get(ISR) & ERRORS != 0 {
        return false;
    }
    // Encryption, one block by itself, no swapping.
    let mode = KEY_256 | KEY_DHUK;
    set(CR, mode);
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

fn derive(out: &mut [u8; 32]) -> bool {
    RCC.ahb3enr().modify(|w| w.set_saesen(true));
    let _ = RCC.ahb3enr().read();
    let (a, b) = out.split_at_mut(16);
    let ok = block(b"hsm-h7 storage 0", a) && block(b"hsm-h7 storage 1", b);
    RCC.ahb3rstr().modify(|w| w.set_saesrst(true));
    RCC.ahb3rstr().modify(|w| w.set_saesrst(false));
    ok
}

/// 32 bytes only this chip can compute (once closed).  Done twice and
/// compared, as ST advises against glitches; the noise source must run.
pub fn chip_secret(out: &mut [u8; 32]) -> bool {
    let mut again = [0u8; 32];
    let ok = derive(out) && derive(&mut again) && *out == again && *out != [0; 32];
    if !ok {
        out.fill(0);
    }
    for b in &mut again {
        // SAFETY: a valid byte; volatile so that the wipe stays.
        unsafe { core::ptr::write_volatile(b, 0) };
    }
    ok
}
