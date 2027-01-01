//! Reading the two backup chips (M95P32) for the loader.  The firmware has
//! its own driver for them, which can also write.

use crate::start::{hand_over, output_high};
use pico2hsm_u5boot::outside::{Slot, IMAGE_AT, SECTOR};
use stm32_metapac::gpio::Gpio;
use stm32_metapac::spi::{regs, vals, Spi};
use stm32_metapac::{GPIOA, GPIOB, GPIOC, RCC, SPI2, SPI3};

const POLLS: u32 = 1_000_000;

pub struct Backup {
    spi: Spi,
    select: (Gpio, usize),
}

impl Backup {
    /// SPI2: PB13 clock, PB14 in, PB15 out, PB12 select.
    pub fn a() -> Self {
        RCC.apb1enr1().modify(|w| w.set_spi2en(true));
        let _ = RCC.apb1enr1().read();
        hand_over(GPIOB, &[13, 14, 15], 5);
        Self::new(SPI2, (GPIOB, 12))
    }
    /// SPI3: PC10 clock, PC11 in, PC12 out, PA15 select.
    pub fn b() -> Self {
        RCC.apb1enr1().modify(|w| w.set_spi3en(true));
        let _ = RCC.apb1enr1().read();
        hand_over(GPIOC, &[10, 11, 12], 6);
        Self::new(SPI3, (GPIOA, 15))
    }

    fn new(spi: Spi, select: (Gpio, usize)) -> Self {
        output_high(select.0, select.1);
        spi.cr1().write(|w| w.set_ssi(true));
        spi.cfg1().write(|w| {
            w.set_dsize(7);
            // 200 / 32 = 6.25 MHz.
            w.set_mbr(vals::Mbr::DIV32);
        });
        spi.cfg2().write(|w| {
            w.set_master(vals::Master::MASTER);
            w.set_ssm(true);
            w.set_afcntr(true);
        });
        spi.cr2().write(|w| w.set_tsize(0));
        spi.cr1().write(|w| {
            w.set_ssi(true);
            w.set_spe(true);
        });
        spi.cr1().modify(|w| w.set_cstart(true));
        Self { spi, select }
    }

    fn selected(&mut self, on: bool) {
        let (port, pin) = self.select;
        port.bsrr().write(|w| {
            if on {
                w.set_br(pin, true)
            } else {
                w.set_bs(pin, true)
            }
        });
        cortex_m::asm::delay(100);
    }

    fn byte(&mut self, out: u8) -> Option<u8> {
        if !crate::wait(POLLS, || self.spi.sr().read().txp()) {
            return None;
        }
        self.spi.txdr8().write_value(out);
        if !crate::wait(POLLS, || self.spi.sr().read().rxp()) {
            return None;
        }
        Some(self.spi.rxdr8().read())
    }

    fn command(&mut self, head: &[u8], buf: &mut [u8]) -> bool {
        self.selected(true);
        let ok = head.iter().all(|&b| self.byte(b).is_some())
            && buf
                .iter_mut()
                .all(|b| self.byte(0).map(|x| *b = x).is_some());
        self.selected(false);
        ok
    }

    /// Give the port back as it was after a reset, for the firmware.
    pub fn close(self) {
        self.spi.cr1().write_value(regs::Cr1(0));
    }
}

impl Slot for Backup {
    fn read(&mut self, at: u32, buf: &mut [u8]) -> bool {
        // It may still be writing, if only the main chip was reset.
        let idle = crate::wait(20_000, || {
            let mut s = [0xFF];
            self.command(&[0x05], &mut s) && s[0] & 1 == 0
        });
        let [_, a, b, c] = (IMAGE_AT + at).to_be_bytes();
        idle && self.command(&[0x03, a, b, c], buf)
    }
    fn replace(&mut self, _: u32, _: &[u8; SECTOR]) -> bool {
        false
    }
}
