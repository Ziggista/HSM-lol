//! USART1 on PA9 (out) and PA10 (in) to `SERIAL USB`, without interrupts:
//! 115200 baud, 8 bits, no parity.  For the program that fills a new board;
//! the firmware has its own.

use crate::start::hand_over;
use stm32_metapac::gpio::vals::Pupdr;
use stm32_metapac::rcc::vals::Usart1sel;
use stm32_metapac::usart::regs;
use stm32_metapac::{GPIOA, RCC, USART1};

/// The bus APB2 (`start::clocks`).
const CLOCK: u32 = 100_000_000;
const BAUD: u32 = 115_200;
/// Several times longer than a byte takes, and than a USB adapter pauses
/// between two: at least 50 ms.
const QUIET: u32 = 1_000_000;

pub fn open() {
    RCC.apb2enr().modify(|w| w.set_usart1en(true));
    let _ = RCC.apb2enr().read();
    RCC.apb2rstr().modify(|w| w.set_usart1rst(true));
    RCC.apb2rstr().modify(|w| w.set_usart1rst(false));
    RCC.apb2perckselr()
        .modify(|w| w.set_usart1sel(Usart1sel::PCLK2));
    hand_over(GPIOA, &[9, 10], 7);
    // Quiet also while the adapter has no power.
    GPIOA.pupdr().modify(|w| w.set_pupdr(10, Pupdr::PULL_UP));
    USART1
        .brr()
        .write(|w| w.set_brr(((CLOCK + BAUD / 2) / BAUD) as u16));
    USART1.cr1().write(|w| {
        w.set_fifoen(true);
        w.set_te(true);
        w.set_re(true);
        w.set_ue(true);
    });
}

/// The next byte; `None`: none came for a while, or it was damaged.
pub fn receive() -> Option<u8> {
    let mut damaged = false;
    let came = crate::wait(QUIET, || {
        let s = USART1.isr().read();
        damaged = s.ore() || s.fe() || s.ne();
        damaged || s.rxne()
    });
    if damaged {
        let mut w = regs::Icr(0);
        w.set_ore(true);
        w.set_fe(true);
        w.set_ne(true);
        USART1.icr().write_value(w);
        let _ = USART1.rdr().read();
        return None;
    }
    came.then(|| USART1.rdr().read().0 as u8)
}

pub fn send(byte: u8) {
    if crate::wait(QUIET, || USART1.isr().read().txe()) {
        USART1.tdr().write_value(regs::Dr(byte.into()));
    }
}

/// Until the last byte is on the wire.
pub fn finish() {
    let _ = crate::wait(QUIET, || USART1.isr().read().tc());
}
