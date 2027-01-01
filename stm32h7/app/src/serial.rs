//! The serial command line's port: USART1 on PA9 (out) and PA10 (in), to
//! the USB-to-serial chip behind `SERIAL USB`; 115200 baud, 8 bits, no
//! parity.  docs/SERIAL_CLI.md says what can be typed there.
//!
//! Driven by its registers, because the library can't hand over each byte
//! from the interrupt and still send from a task.

use embassy_stm32::gpio::{AfType, Flex, OutputType, Pull, Speed};
use embassy_stm32::interrupt::{self, InterruptExt, Priority};
use embassy_stm32::pac::usart::regs;
use embassy_stm32::pac::{RCC, USART1};
use embassy_stm32::{peripherals, Peri};
use embassy_time::Timer;
use pico2hsm_firmware::port::serial;

const BAUD: u32 = 115_200;
/// Its clock is that of the bus APB2.
const CLOCK: u32 = 100_000_000;
const FUNCTION: u8 = 7;
/// Bytes that its own buffer holds.
const BUFFER: usize = 16;

pub fn init(tx: Peri<'static, peripherals::PA9>, rx: Peri<'static, peripherals::PA10>) {
    let mut tx = Flex::new(tx);
    tx.set_as_af_unchecked(FUNCTION, AfType::output(OutputType::PushPull, Speed::Low));
    // Quiet also while that chip has no power.
    let mut rx = Flex::new(rx);
    rx.set_as_af_unchecked(FUNCTION, AfType::input(Pull::Up));
    core::mem::forget((tx, rx));

    critical_section::with(|_| RCC.apb2enr().modify(|w| w.set_usart1en(true)));
    let _ = RCC.apb2enr().read();
    USART1.cr1().write(|_| {});
    USART1
        .brr()
        .write(|w| w.set_brr(((CLOCK + BAUD / 2) / BAUD) as u16));
    USART1.cr1().write(|w| {
        w.set_fifoen(true);
        w.set_rxneie(true);
        w.set_te(true);
        w.set_re(true);
        w.set_ue(true);
    });
    // Above everything else: a byte comes every 87 microseconds.
    interrupt::USART1.set_priority(Priority::P2);
    // SAFETY: the handler is below, and the port is set up.
    unsafe { interrupt::USART1.enable() };
}

#[embassy_stm32::interrupt]
unsafe fn USART1() {
    // At most one full buffer, so that noise can't keep the chip here.
    for _ in 0..BUFFER {
        let s = USART1.isr().read();
        if s.ore() || s.fe() || s.ne() {
            serial::damaged();
            USART1.icr().write_value({
                let mut w = regs::Icr(0);
                w.set_ore(true);
                w.set_fe(true);
                w.set_ne(true);
                w
            });
        }
        if !s.rxne() {
            break;
        }
        let byte = USART1.rdr().read().0 as u8;
        // A byte with a framing error is none.
        if !s.fe() {
            serial::received(byte);
        }
    }
}

/// Sends what the command line has to say.
#[embassy_executor::task]
pub async fn sender() {
    loop {
        serial::to_send().await;
        while USART1.isr().read().txe() {
            let Some(byte) = serial::next_to_send() else {
                break;
            };
            USART1.tdr().write_value(regs::Dr(byte.into()));
        }
        Timer::after_micros(500).await;
    }
}
