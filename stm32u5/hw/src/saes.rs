//! The hidden per-chip key (DHUK), which only the SAES block can use.
//!
//! The storage key is made from two blocks encrypted under it.  At
//! protection level 0 every chip has the *same* DHUK, so this is a secret
//! only on a locked chip, and locking changes it.

use stm32_metapac::saes::vals::{Chmod, Datatype, Keysel, Keysize, Kmod, Mode};
use stm32_metapac::{RCC, SAES};

const POLLS: u32 = 2_000_000;

fn block(input: &[u8; 16], out: &mut [u8]) -> bool {
    // Setting up fetches random masks from the RNG.
    if !crate::wait(POLLS, || !SAES.sr().read().busy()) || SAES.isr().read().rngeif() {
        return false;
    }
    SAES.cr().write(|w| {
        w.set_mode(Mode::ENCRYPTION);
        w.set_chmod(Chmod::ECB);
        w.set_datatype(Datatype::NONE);
        w.set_keysize(Keysize::BITS256);
        w.set_kmod(Kmod::NORMAL);
        w.set_keysel(Keysel::DHUK);
        // No reading back or partial overwriting of the key registers.
        w.set_keyprot(true);
    });
    if !crate::wait(POLLS, || {
        let s = SAES.sr().read();
        !s.busy() && s.keyvalid()
    }) {
        return false;
    }
    SAES.cr().modify(|w| w.set_en(true));
    for w in input.chunks(4) {
        SAES.dinr()
            .write_value(u32::from_be_bytes([w[0], w[1], w[2], w[3]]));
    }
    let done = crate::wait(POLLS, || SAES.isr().read().ccf());
    for o in out.chunks_mut(4) {
        o.copy_from_slice(&SAES.doutr().read().to_be_bytes());
    }
    let isr = SAES.isr().read();
    let ok = done && !isr.keif() && !isr.rweif() && !isr.rngeif();
    SAES.icr().write(|w| w.set_ccf(true));
    SAES.cr().modify(|w| w.set_en(false));
    ok
}

fn derive(out: &mut [u8; 32]) -> bool {
    RCC.cr().modify(|w| w.set_shsion(true));
    if !crate::wait(POLLS, || RCC.cr().read().shsirdy()) {
        return false;
    }
    RCC.ahb2enr1().modify(|w| w.set_saesen(true));
    let _ = RCC.ahb2enr1().read();
    let (a, b) = out.split_at_mut(16);
    let ok = block(b"hsm-u5 storage 0", a) && block(b"hsm-u5 storage 1", b);
    RCC.ahb2rstr1().modify(|w| w.set_saesrst(true));
    RCC.ahb2rstr1().modify(|w| w.set_saesrst(false));
    ok
}

/// 32 bytes only this chip can compute (once locked).  Done twice and
/// compared, as ST advises against glitches; the RNG must be running.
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
