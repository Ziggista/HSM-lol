//! The noise source, in ST's certified configuration A, with bounded waits.

use stm32_metapac::rcc::Rcc;
use stm32_metapac::rng::vals::{Clkdiv, Htcfg, Nistc, RngConfig1, RngConfig2, RngConfig3};
use stm32_metapac::{RCC, RNG};

const POLLS: u32 = 2_000_000;

fn clock(rcc: Rcc) -> bool {
    rcc.cr().modify(|w| w.set_hsi48on(true));
    let ok = crate::wait(POLLS, || rcc.cr().read().hsi48rdy());
    rcc.ahb2enr1().modify(|w| w.set_rngen(true));
    let _ = rcc.ahb2enr1().read();
    ok
}

/// Turn it on.  Also needed by the SAES, which takes its masks from here.
pub fn start() -> bool {
    if !clock(RCC) {
        return false;
    }
    let config = |w: &mut stm32_metapac::rng::regs::Cr, reset: bool| {
        w.set_condrst(reset);
        w.set_nistc(Nistc::CUSTOM);
        w.set_rng_config1(RngConfig1::CONFIG_A);
        w.set_clkdiv(Clkdiv::NO_DIV);
        w.set_rng_config2(RngConfig2::CONFIG_A_B);
        w.set_rng_config3(RngConfig3::CONFIG_A);
        // Clock error detection stays on (the bit turns it off).
        w.set_ced(false);
    };
    RNG.cr().write(|w| config(w, true));
    if !crate::wait(POLLS, || RNG.cr().read().condrst()) {
        return false;
    }
    // The key must come right before each write; only during the reset.
    RNG.htcr().write(|w| w.set_htcfg(Htcfg::MAGIC));
    RNG.htcr().write(|w| w.set_htcfg(Htcfg::RECOMMENDED));
    RNG.cr().write(|w| {
        config(w, false);
        w.set_rngen(true);
    });
    if !crate::wait(POLLS, || !RNG.cr().read().condrst()) {
        return false;
    }
    RNG.sr().write(|w| {
        w.set_seis(false);
        w.set_ceis(false);
    });
    // The first number is thrown away.
    word().is_some()
}

/// One number; `None`: a health test failed, or nothing came.
pub fn word() -> Option<u32> {
    let bad = || {
        let s = RNG.sr().read();
        s.seis() || s.secs() || s.ceis() || s.cecs()
    };
    if !crate::wait(POLLS, || RNG.sr().read().drdy() || bad()) || bad() {
        return None;
    }
    let w = RNG.dr().read();
    // Zero is what a failed source reads as (RM0456).
    (w != 0 && !bad()).then_some(w)
}

/// Fill `out`.  After a failure the source is started again once.
pub fn fill(out: &mut [u8]) -> bool {
    let mut restarted = false;
    for chunk in out.chunks_mut(4) {
        let w = match word() {
            Some(w) => w,
            None if !restarted => {
                restarted = true;
                if !start() {
                    return false;
                }
                match word() {
                    Some(w) => w,
                    None => return false,
                }
            }
            None => return false,
        };
        chunk.copy_from_slice(&w.to_le_bytes()[..chunk.len()]);
    }
    true
}
