//! Raspberry Pi Pico 2 board support (stock RP2350A, no external flash).
//!
//! Board variants:
//! - Pico 2 4MB (`pico2_4m` feature)
//!
//! # Hardware specifics
//! - Status LED: onboard GPIO 25 (simple GPIO, not WS2812B)
//! - SPI0: GPIO 18 (SCK), 19 (MOSI), 20 (MISO) — header pins, no flash attached
//!   Software CS lines: GPIO 17, 21, 22, 26
//! - SPI1: GPIO 10 (SCK), 11 (MOSI), 12 (MISO) — header pins, no flash attached
//!   Software CS lines: GPIO 9, 13, 14, 15
//!
//! # Notes
//! The stock Pico 2 has no external SPI flash chips. The SPI buses are
//! initialised on their standard header pins for bringup and testing, but
//! storage operations will fail gracefully (no devices on the bus).

#[cfg(feature = "pico2_4m")]
use super::Board;
use super::{LedController, LedStatus};

use embassy_rp::gpio::{Level, Output};

// ─── GPIO pin assignments ─────────────────────────────────────────────────────

/// Onboard LED pin (GPIO 25).
pub const LED_PIN: u8 = 25;

/// SPI0 SCK pin.
pub const SPI0_SCK: u8 = 18;
/// SPI0 MOSI pin.
pub const SPI0_MOSI: u8 = 19;
/// SPI0 MISO pin.
pub const SPI0_MISO: u8 = 20;
/// SPI0 software CS pins.
pub const SPI0_CS: [u8; 4] = [17, 21, 22, 26];

/// SPI1 SCK pin.
pub const SPI1_SCK: u8 = 10;
/// SPI1 MOSI pin.
pub const SPI1_MOSI: u8 = 11;
/// SPI1 MISO pin.
pub const SPI1_MISO: u8 = 12;
/// SPI1 software CS pins.
pub const SPI1_CS: [u8; 4] = [9, 13, 14, 15];

/// Conservative SPI frequency for bringup (no confirmed flash chips attached).
pub const SPI_FREQ_HZ: u32 = 10_000_000;

// ─── LED driver ──────────────────────────────────────────────────────────────

/// GPIO 25 onboard LED controller.
///
/// The Pico 2 has a single on/off LED. Any non-Off status lights it up.
/// The LED blinks to indicate different states via the on/off mapping:
/// - Off        → low
/// - Everything → high (on)
pub struct GpioLed {
    pin: Output<'static>,
}

impl GpioLed {
    pub fn new(pin: embassy_rp::Peri<'static, embassy_rp::peripherals::PIN_25>) -> Self {
        Self {
            pin: Output::new(pin, Level::Low),
        }
    }
}

impl LedController for GpioLed {
    fn set_status(&mut self, status: LedStatus) {
        match status {
            LedStatus::Off => {
                self.pin.set_low();
                defmt::debug!("Pico2 LED → off");
            }
            _ => {
                self.pin.set_high();
                defmt::debug!("Pico2 LED → on");
            }
        }
    }
}

// ─── SPI bus type aliases ─────────────────────────────────────────────────────

pub type Pico2Spi0 =
    embassy_rp::spi::Spi<'static, embassy_rp::peripherals::SPI0, embassy_rp::spi::Blocking>;
pub type Pico2Spi1 =
    embassy_rp::spi::Spi<'static, embassy_rp::peripherals::SPI1, embassy_rp::spi::Blocking>;

// ─── Board struct ─────────────────────────────────────────────────────────────

/// Concrete board representation for the stock Raspberry Pi Pico 2.
pub struct Pico2Board {
    led: GpioLed,
    pub spi0: Pico2Spi0,
    pub spi1: Pico2Spi1,
}

impl Pico2Board {
    /// Create a board from pre-constructed peripherals.
    pub fn new(
        led_pin: embassy_rp::Peri<'static, embassy_rp::peripherals::PIN_25>,
        spi0: Pico2Spi0,
        spi1: Pico2Spi1,
    ) -> Self {
        defmt::info!("Pico 2: board created (SPI0 + SPI1 @ {} Hz)", SPI_FREQ_HZ);
        Self {
            led: GpioLed::new(led_pin),
            spi0,
            spi1,
        }
    }
}

/// The RP2354A board with mirrored storage: green LED on GPIO 17 (status),
/// red on GPIO 18 (on: a storage copy needs attention, see STORE HEALTH).
/// Its SPI buses belong to the key store.
#[cfg(feature = "mirror")]
pub struct RaidBoard {
    green: GpioLed,
    red: Output<'static>,
}

#[cfg(feature = "mirror")]
impl RaidBoard {
    pub fn new(
        green: embassy_rp::Peri<'static, embassy_rp::peripherals::PIN_17>,
        red: embassy_rp::Peri<'static, embassy_rp::peripherals::PIN_18>,
    ) -> Self {
        Self {
            green: GpioLed {
                pin: Output::new(green, Level::Low),
            },
            red: Output::new(red, Level::Low),
        }
    }
    pub fn led(&mut self) -> &mut GpioLed {
        &mut self.green
    }
    /// Show whether the storage is whole.
    pub fn set_storage_ok(&mut self, ok: bool) {
        self.red
            .set_level(if ok { Level::Low } else { Level::High });
    }
}

#[cfg(feature = "pico2_4m")]
impl Board for Pico2Board {
    type Led = GpioLed;
    type Spi0 = Pico2Spi0;
    type Spi1 = Pico2Spi1;

    fn led(&mut self) -> &mut Self::Led {
        &mut self.led
    }
    fn spi0(&mut self) -> &mut Self::Spi0 {
        &mut self.spi0
    }
    fn spi1(&mut self) -> &mut Self::Spi1 {
        &mut self.spi1
    }
    fn spi0_cs_pins(&self) -> &[u8] {
        &SPI0_CS
    }
    fn spi1_cs_pins(&self) -> &[u8] {
        &SPI1_CS
    }
}

/// The SE052F's wires: I2C0 on GPIO 20 (SDA) and 21 (SCL), reset on GPIO 22.
///
/// embassy's own blocking calls wait for ever on a bus that something holds
/// low, or that has no chip and no pull-ups.  Every wait here has an end.
#[cfg(feature = "secure-chip")]
pub struct ChipBus {
    _i2c: embassy_rp::i2c::I2c<'static, embassy_rp::peripherals::I2C0, embassy_rp::i2c::Blocking>,
    /// Pulls low or lets go; never drives high.
    reset: embassy_rp::gpio::OutputOpenDrain<'static>,
}

/// Ordinary fast-mode I2C.  The chip can do more; the board needn't.
#[cfg(feature = "secure-chip")]
pub const I2C_FREQ_HZ: u32 = 400_000;

#[cfg(feature = "secure-chip")]
impl ChipBus {
    /// The longest frame takes 6 ms, and the chip may hold the clock.
    const LIMIT: embassy_time::Duration = embassy_time::Duration::from_millis(50);

    pub fn new(
        i2c: embassy_rp::Peri<'static, embassy_rp::peripherals::I2C0>,
        sda: embassy_rp::Peri<'static, embassy_rp::peripherals::PIN_20>,
        scl: embassy_rp::Peri<'static, embassy_rp::peripherals::PIN_21>,
        reset: embassy_rp::Peri<'static, embassy_rp::peripherals::PIN_22>,
    ) -> Self {
        let mut config = embassy_rp::i2c::Config::default();
        config.frequency = I2C_FREQ_HZ;
        Self {
            _i2c: embassy_rp::i2c::I2c::new_blocking(i2c, scl, sda, config),
            reset: embassy_rp::gpio::OutputOpenDrain::new(reset, Level::High),
        }
    }

    /// One transfer, from START to STOP.
    fn transfer(&mut self, mut data: Data<'_>) -> Result<(), crate::secure_chip::se05x::NoAnswer> {
        use crate::secure_chip::se05x::{NoAnswer, I2C_ADDRESS};
        let r = embassy_rp::pac::I2C0;
        let end = embassy_time::Instant::now() + Self::LIMIT;
        let wait = |done: &dyn Fn() -> bool| {
            while !done() {
                if embassy_time::Instant::now() > end {
                    // Switching off lets go of the bus and empties the FIFOs.
                    r.ic_enable().write(|w| w.set_enable(false));
                    return Err(NoAnswer);
                }
            }
            Ok(())
        };
        let aborted = || r.ic_raw_intr_stat().read().tx_abrt();

        r.ic_enable().write(|w| w.set_enable(false));
        r.ic_tar().write(|w| w.set_ic_tar(I2C_ADDRESS.into()));
        r.ic_enable().write(|w| w.set_enable(true));
        r.ic_clr_intr().read();
        let n = match &data {
            Data::Out(d) => d.len(),
            Data::In(d) => d.len(),
        };
        for i in 0..n {
            r.ic_data_cmd().write(|w| {
                w.set_stop(i + 1 == n);
                match &data {
                    Data::Out(d) => w.set_dat(d[i]),
                    Data::In(_) => w.set_cmd(true),
                }
            });
            match &mut data {
                // Empty once the byte has left the shift register.
                Data::Out(_) => wait(&|| aborted() || r.ic_raw_intr_stat().read().tx_empty())?,
                Data::In(d) => {
                    wait(&|| aborted() || r.ic_rxflr().read().rxflr() != 0)?;
                    if !aborted() {
                        d[i] = r.ic_data_cmd().read().dat();
                    }
                }
            }
            if aborted() {
                break;
            }
        }
        // The controller ends a refused transfer with a STOP of its own.
        wait(&|| r.ic_raw_intr_stat().read().stop_det())?;
        let failed = aborted();
        r.ic_clr_intr().read();
        if failed {
            Err(NoAnswer)
        } else {
            Ok(())
        }
    }
}

#[cfg(feature = "secure-chip")]
enum Data<'a> {
    Out(&'a [u8]),
    In(&'a mut [u8]),
}

#[cfg(feature = "secure-chip")]
impl crate::secure_chip::se05x::Bus for ChipBus {
    fn write(&mut self, data: &[u8]) -> Result<(), crate::secure_chip::se05x::NoAnswer> {
        self.transfer(Data::Out(data))
    }
    fn read(&mut self, data: &mut [u8]) -> Result<(), crate::secure_chip::se05x::NoAnswer> {
        self.transfer(Data::In(data))
    }
    fn sleep_ms(&mut self, ms: u32) {
        embassy_time::block_for(embassy_time::Duration::from_millis(ms.into()));
    }
    fn reset(&mut self) {
        self.reset.set_low();
        embassy_time::block_for(embassy_time::Duration::from_micros(100));
        self.reset.set_high();
    }
}
