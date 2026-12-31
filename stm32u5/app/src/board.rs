//! Board version 5: which leg does what.
//!
//! | What | Legs |
//! | --- | --- |
//! | Memory chip A (M95P08) | SPI2: PB10 clock, PC2 in, PC3 out, PC0 select |
//! | Memory chip B (M95P08) | SPI3: PC10 clock, PC11 in, PC12 out, PD2 select |
//! | Secure chip (SE052F) | I2C2: PB13 clock, PB14 data, PC6 reset |
//! | Buttons, to ground | APPROVE PC1, NEXT PA1 |
//! | Lights, on when low | green PA2, red PA3 |
//! | Case switch, to ground | PC13 |
//! | USB | PA11, PA12, crystal 16 MHz |
//! | Screen (no driver yet) | SPI1: PA5, PA7, PA4, PA6, PB0, PB1 |
//!
//! "Large" rev C has the same legs for the memory chips, the secure chip,
//! APPROVE, the case switch, USB and the crystal.  The rest is in `large`.

use core::sync::atomic::{AtomicBool, AtomicU8, Ordering::SeqCst};
use embassy_stm32::gpio::{Flex, Input, Level, Output, Pull, Speed};
use embassy_stm32::i2c::{self, I2c};
use embassy_stm32::mode::Blocking;
use embassy_stm32::spi::{self, Spi};
use embassy_stm32::time::Hertz;
use embassy_stm32::{pac, peripherals, Peri};
use hw_u5::{cache, flash::Internal, locks, rng, saes, tamp, watchdog};
use pico2hsm_core::error::StorageError;
use pico2hsm_firmware::port::flash::PageFlash;
use pico2hsm_firmware::port::run::{ChipWires, Parts, Wires};
use pico2hsm_firmware::port::{Chip, Light, Locks};
use pico2hsm_firmware::secure_chip::se05x::{Bus, NoAnswer, I2C_ADDRESS};
use pico2hsm_firmware::storage::mirror::SpiPort;
use pico2hsm_u5boot::flash::PAGE;
use pico2hsm_u5boot::{image, map};
use static_cell::StaticCell;
use zeroize::Zeroizing;

pub struct UsbPins {
    pub usb: Peri<'static, peripherals::USB_OTG_HS>,
    pub dp: Peri<'static, peripherals::PA12>,
    pub dm: Peri<'static, peripherals::PA11>,
}

// ─── Clocks ──────────────────────────────────────────────────────────────────

fn clocks() -> embassy_stm32::Config {
    use embassy_stm32::rcc::*;
    let mut c = embassy_stm32::Config::default();
    c.rcc.hse = Some(Hse {
        freq: Hertz(16_000_000),
        mode: HseMode::Oscillator,
    });
    // 16 / 2 x 60 = 480 MHz: /3 = 160 for the core, /15 = 32 for USB.
    c.rcc.pll1 = Some(Pll {
        source: PllSource::HSE,
        prediv: PllPreDiv::DIV2,
        mul: PllMul::MUL60,
        divr: Some(PllDiv::DIV3),
        divq: Some(PllDiv::DIV10),
        divp: Some(PllDiv::DIV15),
    });
    c.rcc.mux.otghssel = mux::Otghssel::PLL1_P;
    // For the noise source.
    c.rcc.hsi48 = Some(Hsi48Config::default());
    c.rcc.voltage_range = VoltageScale::RANGE1;
    c.rcc.sys = Sysclk::PLL1_R;
    c
}

/// Take the core's power from the switching regulator (the coil is fitted).
fn use_smps() {
    use pac::pwr::vals::Regsel;
    pac::PWR.cr3().modify(|w| w.set_regsel(Regsel::SMPS));
    let t = embassy_time::Instant::now();
    while pac::PWR.svmsr().read().regs() != Regsel::SMPS {
        // It runs on the linear regulator too, only warmer.
        if t.elapsed().as_millis() > 20 {
            break;
        }
    }
}

// ─── The chip ────────────────────────────────────────────────────────────────

struct U5 {
    approve: Input<'static>,
    by_watchdog: bool,
    by_software: bool,
    locks: Locks,
}

pub static LIGHTS: [AtomicBool; 2] = [const { AtomicBool::new(false) }; 2];

/// Green and red on port A.
#[cfg(not(feature = "large"))]
fn drive_lights() {
    for (light, pin) in LIGHTS.iter().zip([2, 3]) {
        // The set/reset register changes one pin at a time, from anywhere.
        pac::GPIOA.bsrr().write(|w| {
            if light.load(SeqCst) {
                w.set_br(pin, true);
            } else {
                w.set_bs(pin, true);
            }
        });
    }
}
#[cfg(feature = "large")]
use crate::large::drive_lights;

impl Chip for U5 {
    fn id(&self) -> u64 {
        hw_u5::chip_id()
    }
    fn noise(&self, out: &mut [u8]) -> bool {
        rng::fill(out)
    }
    fn locks(&self) -> Locks {
        Locks {
            tamper_on: tamp::armed(),
            ..self.locks
        }
    }
    fn watchdog_start(&self, timeout_ms: u32) {
        watchdog::start(timeout_ms);
    }
    fn watchdog_feed(&self) {
        watchdog::feed();
    }
    fn last_reset(&self) -> (bool, bool) {
        (self.by_watchdog, self.by_software)
    }
    fn scratch(&self, word: usize) -> u32 {
        tamp::word(word)
    }
    fn set_scratch(&self, word: usize, value: u32) {
        tamp::set_word(word, value);
    }
    fn reset(&self) -> ! {
        cortex_m::peripheral::SCB::sys_reset()
    }
    fn button_down(&self) -> bool {
        self.approve.is_low()
    }
    fn light(&self, light: Light, on: bool) {
        // Thread mode and the USB side both come here.
        critical_section::with(|_| {
            LIGHTS[light as usize].store(on, SeqCst);
            drive_lights();
        });
    }
    fn light_is_on(&self, light: Light) -> bool {
        LIGHTS[light as usize].load(SeqCst)
    }
    fn image(&self) -> &'static [u8] {
        let start = hw_u5::flash::BASE + map::IMAGE * PAGE;
        let len = image::header(&Internal, map::IMAGE, map::IMAGE_PAGES)
            .map_or(image::VECTORS, |h| h.len());
        // SAFETY: the installed image, which nothing writes to while it runs.
        unsafe { core::slice::from_raw_parts(start as *const u8, len as usize) }
    }
    fn update_mode(&self) -> ! {
        // The boot ROM's USB mode needs the BOOT0 button (and an open chip);
        // updates go through the firmware (docs/STM32U5.md).
        self.reset()
    }
    fn staging(&self) -> Option<&'static dyn PageFlash> {
        Some(&Internal)
    }
}

// ─── Memory chips ────────────────────────────────────────────────────────────

struct Memory {
    spi: Spi<'static, Blocking, spi::mode::Master>,
    cs: Output<'static>,
}

impl SpiPort for Memory {
    fn select(&mut self, on: bool) {
        self.cs.set_level(if on { Level::Low } else { Level::High });
    }
    fn transfer(&mut self, buf: &mut [u8]) -> Result<(), StorageError> {
        self.spi
            .blocking_transfer_in_place(buf)
            .map_err(|_| StorageError::ReadError)
    }
    fn delay_us(&mut self, us: u32) {
        embassy_time::block_for(embassy_time::Duration::from_micros(us.into()));
    }
}

fn spi_config() -> spi::Config {
    let mut c = spi::Config::default();
    // Mode 0, as the M95P08 wants; 80 MHz / 8.
    c.frequency = Hertz(10_000_000);
    c.gpio_speed = Speed::High;
    c
}

// ─── Secure chip ─────────────────────────────────────────────────────────────

struct Secure {
    i2c: I2c<'static, Blocking, i2c::mode::Master>,
    /// Open drain: the chip pulls its reset pin up by itself.
    reset: Flex<'static>,
}

impl Bus for Secure {
    fn write(&mut self, data: &[u8]) -> Result<(), NoAnswer> {
        self.i2c
            .blocking_write(I2C_ADDRESS, data)
            .map_err(|_| NoAnswer)
    }
    fn read(&mut self, data: &mut [u8]) -> Result<(), NoAnswer> {
        self.i2c
            .blocking_read(I2C_ADDRESS, data)
            .map_err(|_| NoAnswer)
    }
    fn sleep_ms(&mut self, ms: u32) {
        embassy_time::block_for(embassy_time::Duration::from_millis(ms.into()));
    }
    fn reset(&mut self) {
        self.reset.set_low();
        embassy_time::block_for(embassy_time::Duration::from_micros(100));
        self.reset.set_high(); // lets go: the pin is open drain
    }
}

// ─── Start-up ────────────────────────────────────────────────────────────────

/// 1: the last start ended in a tamper alarm (for the log).
static ALARM: AtomicU8 = AtomicU8::new(0);

pub fn init() -> (Parts, UsbPins) {
    // The loader has cleared an alarm already; without one, do it here.
    tamp::open();
    ALARM.store(tamp::clear().into(), SeqCst);
    let csr = pac::RCC.csr().read();
    pac::RCC.csr().modify(|w| w.set_rmvf(true));

    let p = embassy_stm32::init(clocks());
    tamp::open();
    // Before PB14 is used: it switches the USB-C dead-battery resistors.
    pac::PWR.ucpdr().modify(|w| w.set_ucpd_dbdis(true));
    use_smps();
    cache::enable();
    watchdog::feed();

    let options = locks::read();
    // Lights off before the pins are outputs.
    #[cfg(not(feature = "large"))]
    {
        core::mem::forget(Output::new(p.PA2, Level::High, Speed::Low));
        core::mem::forget(Output::new(p.PA3, Level::High, Speed::Low));
    }
    #[cfg(feature = "large")]
    let bulk = crate::large::init(crate::large::Pins {
        light: p.PA15,
        w72_out: p.PB4,
        rows: [p.PA8.into(), p.PC7.into(), p.PC8.into(), p.PB15.into()],
        columns: [p.PA0.into(), p.PA1.into(), p.PB8.into()],
        i2c: p.I2C1,
        scl: p.PB6,
        sda: p.PB7,
        ospi: p.OCTOSPI1,
        clk: p.PA3,
        d: (p.PB1, p.PB0, p.PA7, p.PA6),
        nss: p.PA2,
    });

    static CHIP: StaticCell<U5> = StaticCell::new();
    let chip = CHIP.init(U5 {
        approve: Input::new(p.PC1, Pull::Up),
        by_watchdog: csr.iwdgrstf(),
        by_software: csr.sftrstf() && !csr.iwdgrstf(),
        locks: Locks {
            debug_closed: options.debug_closed,
            loader_fixed: options.loader_fixed && options.loader_hides,
            key_secret: options.protected,
            tamper_on: false,
        },
    });
    pico2hsm_firmware::port::install(chip);

    let mut hardware_key = Zeroizing::new([0u8; 32]);
    let has_key = rng::start() && saes::chip_secret(&mut hardware_key);
    if options.protected {
        tamp::arm();
        // SAFETY: its handler is the default one, which resets the chip.
        unsafe { cortex_m::peripheral::NVIC::unmask(pac::Interrupt::TAMP) };
    }

    static A: StaticCell<Memory> = StaticCell::new();
    static B: StaticCell<Memory> = StaticCell::new();
    static S: StaticCell<Secure> = StaticCell::new();
    let a = A.init(Memory {
        cs: Output::new(p.PC0, Level::High, Speed::High),
        spi: Spi::new_blocking(p.SPI2, p.PB10, p.PC3, p.PC2, spi_config()),
    });
    let b = B.init(Memory {
        cs: Output::new(p.PD2, Level::High, Speed::High),
        spi: Spi::new_blocking(p.SPI3, p.PC10, p.PC12, p.PC11, spi_config()),
    });
    let mut reset = Flex::new(p.PC6);
    reset.set_high();
    reset.set_as_input_output(Speed::Low);
    let mut i2c_config = i2c::Config::default();
    i2c_config.frequency = Hertz(400_000);
    // A chip that isn't there must not hold anything up.
    i2c_config.timeout = embassy_time::Duration::from_millis(50);
    let s = S.init(Secure {
        i2c: I2c::new_blocking(p.I2C2, p.PB13, p.PB14, i2c_config),
        reset,
    });
    (
        Parts {
            flash: &Internal,
            chip_a: Wires(a),
            chip_b: Wires(b),
            secure_chip: ChipWires(s),
            #[cfg(feature = "large")]
            bulk: Some(bulk),
            #[cfg(not(feature = "large"))]
            bulk: None,
            hardware_key: has_key.then_some(hardware_key),
        },
        UsbPins {
            usb: p.USB_OTG_HS,
            dp: p.PA12,
            dm: p.PA11,
        },
    )
}
