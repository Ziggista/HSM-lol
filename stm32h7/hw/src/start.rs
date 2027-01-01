//! Power, clock and pins for the loader, without any outside library.

use stm32_metapac::gpio::{vals, Gpio};
use stm32_metapac::{pwr, rcc, FLASH, PWR, RCC};

/// 400 MHz from the internal oscillator, 200 MHz for the buses, at the
/// lower of the two core voltages.  The firmware uses the same, from the
/// crystal.
pub fn clocks() {
    // The board joins the chip's linear regulator to the core supply, so
    // only the switching one may run.  Can be set once after power-on.
    PWR.csr2().modify(|w| {
        w.set_sdexthp(false);
        w.set_sden(true);
        w.set_ldoen(false);
        w.set_bypass(false);
    });
    while !PWR.sr1().read().actvosrdy() {}
    PWR.csr4().modify(|w| w.set_vos(pwr::vals::Vos::LOW));
    while !PWR.csr4().read().vosrdy() {}
    FLASH.acr().write(|w| {
        w.set_wrhighfreq(2);
        w.set_latency(5);
    });
    while FLASH.acr().read().latency() != 5 {}

    use rcc::vals::*;
    // 64 / 8 x 100 = 800 MHz; P: / 2 for the core, Q: / 4 for the SPI ports.
    RCC.pllckselr().modify(|w| {
        w.set_pllsrc(Pllsrc::HSI);
        w.set_divm(0, Pllm::DIV8);
    });
    RCC.pllcfgr().modify(|w| {
        w.set_pllvcosel(0, Pllvcosel::WIDE_VCO);
        w.set_pllrge(0, Pllrge::RANGE8);
        w.set_divpen(0, true);
        w.set_divqen(0, true);
    });
    RCC.plldivr(0).write(|w| {
        w.set_plln(Plln::MUL100);
        w.set_pllp(Plldiv::DIV2);
        w.set_pllq(Plldiv::DIV4);
        w.set_pllr(Plldiv::DIV2);
    });
    RCC.cr().modify(|w| w.set_pllon(0, true));
    while !RCC.cr().read().pllrdy(0) {}
    RCC.bmcfgr().modify(|w| w.set_bmpre(Hpre::DIV2));
    RCC.apbcfgr().modify(|w| {
        w.set_ppre1(Ppre::DIV2);
        w.set_ppre2(Ppre::DIV2);
        w.set_ppre4(Ppre::DIV2);
        w.set_ppre5(Ppre::DIV2);
    });
    RCC.cfgr().modify(|w| w.set_sw(Sw::PLL1_P));
    while RCC.cfgr().read().sws() != Sw::PLL1_P {}
}

/// Every port the loader uses gets its clock.
pub fn ports() {
    RCC.ahb4enr().modify(|w| {
        w.set_gpioaen(true);
        w.set_gpioben(true);
        w.set_gpiocen(true);
        w.set_gpionen(true);
        w.set_gpiooen(true);
        w.set_gpiopen(true);
    });
    let _ = RCC.ahb4enr().read();
}

/// Hand pins over to a unit in the chip.
pub(crate) fn hand_over(port: Gpio, pins: &[usize], function: u8) {
    for &n in pins {
        port.ospeedr()
            .modify(|w| w.set_ospeedr(n, vals::Ospeedr::VERY_HIGH_SPEED));
        port.otyper().modify(|w| w.set_ot(n, vals::Ot::PUSH_PULL));
        port.pupdr()
            .modify(|w| w.set_pupdr(n, vals::Pupdr::FLOATING));
        port.afr(n / 8).modify(|w| w.set_afr(n % 8, function));
        port.moder()
            .modify(|w| w.set_moder(n, vals::Moder::ALTERNATE));
    }
}

/// An output, high.
pub(crate) fn output_high(port: Gpio, pin: usize) {
    port.bsrr().write(|w| w.set_bs(pin, true));
    port.otyper().modify(|w| w.set_ot(pin, vals::Ot::PUSH_PULL));
    port.moder()
        .modify(|w| w.set_moder(pin, vals::Moder::OUTPUT));
}

/// The red half of the status light, PB5: high is red, low green, let go
/// off.
pub fn red(on: bool) {
    let port = stm32_metapac::GPIOB;
    port.bsrr().write(|w| w.set_bs(5, true));
    port.pupdr()
        .modify(|w| w.set_pupdr(5, vals::Pupdr::FLOATING));
    let mode = if on {
        vals::Moder::OUTPUT
    } else {
        vals::Moder::ANALOG
    };
    port.moder().modify(|w| w.set_moder(5, mode));
}
