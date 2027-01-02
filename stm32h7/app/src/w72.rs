//! The wires to the NXP W72, which makes and uses signing keys of its own
//! (`w72/README.md`).
//!
//! | Wire | Ball |
//! | --- | --- |
//! | Clock, select, to the W72, from it | SPI5: PM11, PM12, PM13, PM14 |
//! | READY, from the W72, pulled up | PA8 |
//! | Reset, pulled up inside the W72 | PA11 |
//! | BOOT_CONFIG, low for a normal start | PM8 |
//!
//! DIP switch 6 takes the W72's power away, and a wire that is held high
//! would feed it then.  So all of them float unless the W72 is in use, and
//! are let go at once when the switch goes off.

use embassy_stm32::gpio::{Flex, Pull, Speed};
use embassy_stm32::mode::Blocking;
use embassy_stm32::spi::{self, Spi};
use embassy_stm32::time::Hertz;
use embassy_stm32::{pac, peripherals, Peri};
use embassy_time::{block_for, Duration};
use pico2hsm_firmware::secure_chip::w72::{Port, Wires};
use static_cell::StaticCell;

pub struct Pins {
    pub ready: Peri<'static, peripherals::PA8>,
    pub reset: Peri<'static, peripherals::PA11>,
    pub boot: Peri<'static, peripherals::PM8>,
    pub select: Peri<'static, peripherals::PM12>,
}

struct Link {
    /// While the W72 is in use.
    spi: Option<Spi<'static, Blocking, spi::mode::Master>>,
    select: Flex<'static>,
    ready: Flex<'static>,
    reset: Flex<'static>,
    boot: Flex<'static>,
}

/// DIP switch 6, which `panel` has set up.  Read past it, as the panel may
/// be in use.
fn has_power() -> bool {
    pac::GPIOB.idr().read().idr(8) == pac::gpio::vals::Idr::LOW
}

fn config() -> spi::Config {
    let mut c = spi::Config::default();
    // Mode 0; 100 MHz / 64.  The W72 takes each byte by program, at 48 MHz.
    c.frequency = Hertz(1_562_500);
    c.gpio_speed = Speed::Low;
    c
}

/// The W72 sees the select wire some clocks after it has changed.
fn settle() {
    block_for(Duration::from_micros(2));
}

impl Port for Link {
    fn begin(&mut self) -> bool {
        if !has_power() {
            return false;
        }
        self.ready.set_as_input(Pull::None);
        self.select.set_high();
        self.select.set_as_output(Speed::Low);
        self.boot.set_low();
        self.boot.set_as_output(Speed::Low);
        // SAFETY: nothing else uses these four, and the last driver of them
        // ended in `end`.
        let (port, clock, to, from) = unsafe {
            (
                peripherals::SPI5::steal(),
                peripherals::PM11::steal(),
                peripherals::PM13::steal(),
                peripherals::PM14::steal(),
            )
        };
        self.spi = Some(Spi::new_blocking(port, clock, to, from, config()));
        true
    }

    fn end(&mut self) {
        // This lets go of its three pins too.
        self.spi = None;
        for pin in [&mut self.select, &mut self.boot, &mut self.reset] {
            pin.set_as_analog();
        }
    }

    fn reset(&mut self) {
        self.reset.set_low();
        self.reset.set_as_output(Speed::Low);
        block_for(Duration::from_millis(1));
        // Let go; never driven high.
        self.reset.set_as_analog();
        settle();
    }

    fn ready(&mut self) -> bool {
        self.ready.is_high()
    }

    fn select(&mut self, on: bool) {
        settle();
        if on {
            self.select.set_low();
        } else {
            self.select.set_high();
        }
        settle();
    }

    fn send(&mut self, bytes: &[u8]) {
        // What goes wrong here, the seal on each frame finds.
        if let Some(spi) = &mut self.spi {
            let _ = spi.blocking_write(bytes);
        }
    }

    fn read(&mut self, buf: &mut [u8]) {
        buf.fill(0);
        if let Some(spi) = &mut self.spi {
            let _ = spi.blocking_read(buf);
        }
    }

    fn wait_ms(&mut self, ms: u32) {
        if !has_power() {
            self.end();
        }
        block_for(Duration::from_millis(ms.into()));
    }
}

pub fn init(p: Pins) -> Wires {
    static LINK: StaticCell<Link> = StaticCell::new();
    // A new `Flex` floats.
    LINK.init(Link {
        spi: None,
        select: Flex::new(p.select),
        ready: Flex::new(p.ready),
        reset: Flex::new(p.reset),
        boot: Flex::new(p.boot),
    })
}
