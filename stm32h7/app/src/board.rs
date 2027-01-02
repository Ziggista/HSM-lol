//! Family 6, ball version: which ball does what (`design6b.py` beside the
//! board's files has the same list).
//!
//! | What | Balls |
//! | --- | --- |
//! | Backup chip A (M95P32) | SPI2: PB13 clock, PB14 in, PB15 out, PB12 select |
//! | Backup chip B (M95P32) | SPI3: PC10 clock, PC11 in, PC12 out, PA15 select |
//! | 64 MB flash, 32 MB working memory | XSPI ports, see `hw_h7::xspi` |
//! | Secure chip (SE052F) | I2C2: PB10 clock, PB11 data, PB2 reset |
//! | One light, two colours | PB5: low is green, high red, let go off |
//! | Case switch, to ground | PC13 |
//! | USB | PM6, PM5, crystal 24 MHz |
//! | Clock crystal | PC14, PC15 |
//! | Panel | see `panel` |
//! | Serial port | USART1: PA9 out, PA10 in, see `serial` |
//! | W72 | PM11 to PM14, PA8, PA11, PM8, see `w72` |

use core::sync::atomic::{AtomicBool, Ordering::SeqCst};
use embassy_stm32::gpio::{Flex, Input, Level, Output, Pull, Speed};
use embassy_stm32::i2c::{self, I2c};
use embassy_stm32::mode::Blocking;
use embassy_stm32::spi::{self, Spi};
use embassy_stm32::time::Hertz;
use embassy_stm32::{pac, peripherals, Peri};
use hw_h7::{flash::Internal, locks, mpu, rng, rtc, saes, tamp, watchdog, xspi};
use pico2hsm_core::error::StorageError;
#[cfg(feature = "serial-cli")]
use pico2hsm_firmware::cli::time::Date;
use pico2hsm_firmware::port::flash::PageFlash;
use pico2hsm_firmware::port::nor::NorPort;
use pico2hsm_firmware::port::run::{self, ChipWires, FlashWires, Parts, Wires};
use pico2hsm_firmware::port::{Chip, Light, Locks};
use pico2hsm_firmware::secure_chip::se05x::{Bus, NoAnswer, I2C_ADDRESS};
use pico2hsm_firmware::storage::mirror::SpiPort;
use pico2hsm_u5boot::image::HEADER;
use pico2hsm_u5boot::outside::{parse, IMAGE_MAX};
use static_cell::StaticCell;
use zeroize::Zeroizing;

include!(concat!(env!("OUT_DIR"), "/keys.rs"));

pub struct UsbPins {
    pub usb: Peri<'static, peripherals::USB_OTG_HS>,
    pub dp: Peri<'static, peripherals::PM6>,
    pub dm: Peri<'static, peripherals::PM5>,
}

// ─── Clocks ──────────────────────────────────────────────────────────────────

/// About `ms` at the loader's 400 MHz.
fn wait(ms: u32, ready: impl Fn() -> bool) -> bool {
    for _ in 0..ms * 10 {
        if ready() {
            return true;
        }
        cortex_m::asm::delay(40_000);
    }
    ready()
}

/// Both crystals are tried with a time limit before anything depends on
/// them, because the library waits for a dead one for ever.
fn crystals() -> (bool, bool) {
    use embassy_stm32::rcc::LseDrive;
    let rcc = pac::RCC;
    rcc.cr().modify(|w| w.set_hseon(true));
    let fast = wait(100, || rcc.cr().read().hserdy());
    if !fast {
        rcc.cr().modify(|w| w.set_hseon(false));
    }
    // The coin cell keeps this one going, so it mostly runs already.  The
    // same settings as the library's, or it would clear the backup domain.
    rcc.bdcr().modify(|w| {
        if !w.lseon() {
            w.set_lsedrv(LseDrive::MediumHigh.into());
            w.set_lseon(true);
        }
    });
    let slow = wait(2000, || rcc.bdcr().read().lserdy());
    (fast, slow)
}

/// The same speeds as the loader's (`hw_h7::start::clocks`): this program
/// runs from the working memory, whose clock hangs on them.
fn clocks(fast: bool, slow: bool) -> embassy_stm32::Config {
    use embassy_stm32::rcc::*;
    let mut c = embassy_stm32::Config::default();
    if fast {
        c.rcc.hse = Some(Hse {
            freq: Hertz(24_000_000),
            mode: HseMode::Oscillator,
        });
        // The USB port needs the crystal's exact frequency.
        c.rcc.mux.usbphycsel = mux::Usbphycsel::HSE;
    }
    // 8 MHz x 100 = 800: / 2 = 400 for the core, / 4 = 200 for the SPI ports.
    c.rcc.pll1 = Some(Pll {
        source: if fast { PllSource::HSE } else { PllSource::HSI },
        prediv: if fast {
            PllPreDiv::DIV3
        } else {
            PllPreDiv::DIV8
        },
        mul: PllMul::MUL100,
        divp: Some(PllDiv::DIV2),
        divq: Some(PllDiv::DIV4),
        divr: None,
        divs: None,
        divt: None,
    });
    c.rcc.sys = Sysclk::PLL1_P;
    c.rcc.ahb_pre = AHBPrescaler::DIV2;
    c.rcc.apb1_pre = APBPrescaler::DIV2;
    c.rcc.apb2_pre = APBPrescaler::DIV2;
    c.rcc.apb4_pre = APBPrescaler::DIV2;
    c.rcc.apb5_pre = APBPrescaler::DIV2;
    c.rcc.voltage_scale = VoltageScale::LOW;
    // The board joins the chip's linear regulator to the core supply, so
    // only the switching one may run.
    c.rcc.supply_config = SupplyConfig::DirectSMPS;
    // For the noise source.
    c.rcc.hsi48 = Some(Hsi48Config::default());
    c.rcc.ls = if slow {
        LsConfig::default_lse()
    } else {
        LsConfig::default_lsi()
    };
    // The library writes this field twice, the second time from here.
    c.rcc.mux.rtcsel = c.rcc.ls.rtc;
    c
}

// ─── The chip ────────────────────────────────────────────────────────────────

struct H7 {
    approve: Input<'static>,
    by_watchdog: bool,
    by_software: bool,
    locks: Locks,
    /// The battery clock's crystal runs.
    #[cfg_attr(not(feature = "serial-cli"), allow(dead_code))]
    clock: bool,
}

pub static LIGHTS: [AtomicBool; 2] = [const { AtomicBool::new(false) }; 2];

/// Red wins.  Inside a critical section.
fn drive_lights() {
    use pac::gpio::vals::Moder;
    const PIN: usize = 5;
    let [green, red] = [0, 1].map(|i| LIGHTS[i].load(SeqCst));
    pac::GPIOB.bsrr().write(|w| {
        if red {
            w.set_bs(PIN, true);
        } else {
            w.set_br(PIN, true);
        }
    });
    let mode = if red || green {
        Moder::OUTPUT
    } else {
        Moder::ANALOG
    };
    pac::GPIOB.moder().modify(|w| w.set_moder(PIN, mode));
}

/// The image this program runs from.
pub fn image() -> &'static [u8] {
    let at = mpu::WINDOW as *const u8;
    // SAFETY: the first megabyte of the working memory is open to read and
    // closed to writes for as long as this program runs.
    let all = unsafe { core::slice::from_raw_parts(at, IMAGE_MAX as usize) };
    let len = all
        .first_chunk::<HEADER>()
        .and_then(parse)
        .map_or(HEADER, |h| h.len() as usize);
    all.get(..len).unwrap_or(all)
}

impl Chip for H7 {
    fn id(&self) -> u64 {
        hw_h7::chip_id()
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
    fn read_image(&self, from: &[u8], to: &mut [u8]) {
        inside_h7::read_outside(from, to);
    }
    fn image(&self) -> &'static [u8] {
        image()
    }
    fn update_mode(&self) -> ! {
        // The chip's own USB loader isn't on this board's USB pins; updates
        // go through the firmware (docs/STM32H7.md).
        self.reset()
    }
    fn staging(&self) -> Option<&'static dyn PageFlash> {
        run::staging()
    }
    #[cfg(feature = "serial-cli")]
    fn utc(&self) -> Option<u64> {
        if !self.clock {
            return None;
        }
        let [year, month, day, hour, minute, second] = rtc::read()?;
        Date {
            year,
            month,
            day,
            hour,
            minute,
            second,
        }
        .seconds()
    }
    #[cfg(feature = "serial-cli")]
    fn set_utc(&self, t: u64) -> bool {
        let d = Date::of(t);
        self.clock && rtc::write([d.year, d.month, d.day, d.hour, d.minute, d.second])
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
    // Mode 0, as the M95P32 wants; 200 MHz / 32.
    c.frequency = Hertz(6_250_000);
    c.gpio_speed = Speed::High;
    c
}

/// The port to the 64 MB flash.
struct Big(xspi::Flash);

impl NorPort for Big {
    fn now_us(&mut self) -> u32 {
        embassy_time::Instant::now().as_micros() as u32
    }
    fn send(&mut self, op: u8, at: Option<u32>, data: &[u8]) -> bool {
        self.0.send(op, at, data)
    }
    fn answer(&mut self, op: u8, buf: &mut [u8]) -> bool {
        self.0.answer(op, buf)
    }
    fn read(&mut self, at: u32, buf: &mut [u8]) -> bool {
        self.0.read(at, buf)
    }
    fn delay_us(&mut self, us: u32) {
        embassy_time::block_for(embassy_time::Duration::from_micros(us.into()));
    }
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

pub fn init() -> (Parts, Option<UsbPins>) {
    // The chip's own flash is read past the cache (see `hw_h7::flash`).  The
    // other rules are `inside_h7::mpu`'s, and hold already.
    // SAFETY: start-up, interrupts are off; a region nobody else uses.
    unsafe {
        use inside_h7::mpu::{region, size, ALL, NO_CODE, PLAIN};
        region(8, hw_h7::flash::BASE, ALL | NO_CODE | PLAIN | size(1 << 16));
    }
    // SAFETY: start-up; nothing else uses the caches' registers.
    let mut core = unsafe { cortex_m::Peripherals::steal() };
    core.SCB.enable_icache();
    core.SCB.enable_dcache(&mut core.CPUID);

    // The loader has cleared an alarm already; without one, do it here.
    tamp::open();
    tamp::clear();
    let why = pac::RCC.rsr().read();
    pac::RCC.rsr().modify(|w| w.set_rmvf(true));
    watchdog::feed();

    let (fast, slow) = crystals();
    let p = embassy_stm32::init(clocks(fast, slow));
    // The library may have closed it again.
    tamp::open();
    watchdog::feed();

    let options = locks::read();
    crate::panel::init(crate::panel::Pins {
        approve_lights: p.PA12,
        rows: [p.PA1.into(), p.PA2.into(), p.PA3.into(), p.PB0.into()],
        columns: [p.PC0.into(), p.PC1.into(), p.PA0.into()],
        w72_switch: p.PB8,
        pin_switch: p.PB4,
        lock_switch: p.PB9,
        i2c: p.I2C1,
        scl: p.PB6,
        sda: p.PB7,
    });

    static CHIP: StaticCell<H7> = StaticCell::new();
    let chip = CHIP.init(H7 {
        approve: Input::new(p.PB1, Pull::Up),
        by_watchdog: why.iwdgrstf(),
        by_software: why.sftrstf() && !why.iwdgrstf(),
        locks: Locks {
            debug_closed: options.closed,
            loader_fixed: options.loader_fixed && options.loader_hides,
            key_secret: options.closed,
            tamper_on: false,
        },
        clock: slow,
    });
    pico2hsm_firmware::port::install(chip);

    #[cfg(feature = "serial-cli")]
    crate::serial::init(p.PA9, p.PA10);

    let mut hardware_key = Zeroizing::new([0u8; 32]);
    let has_key = rng::start() && saes::chip_secret(&mut hardware_key);
    // The case switch keeps its pull-up while nothing watches it.
    core::mem::forget(Input::new(p.PC13, Pull::Up));
    if options.closed {
        tamp::arm();
        // SAFETY: its handler is the default one, which resets the chip.
        unsafe { cortex_m::peripheral::NVIC::unmask(pac::Interrupt::TAMP) };
    }

    static A: StaticCell<Memory> = StaticCell::new();
    static B: StaticCell<Memory> = StaticCell::new();
    static S: StaticCell<Secure> = StaticCell::new();
    static G: StaticCell<Big> = StaticCell::new();
    let a = A.init(Memory {
        cs: Output::new(p.PB12, Level::High, Speed::High),
        spi: Spi::new_blocking(p.SPI2, p.PB13, p.PB15, p.PB14, spi_config()),
    });
    let b = B.init(Memory {
        cs: Output::new(p.PA15, Level::High, Speed::High),
        spi: Spi::new_blocking(p.SPI3, p.PC10, p.PC12, p.PC11, spi_config()),
    });
    let mut reset = Flex::new(p.PB2);
    reset.set_high();
    reset.set_as_input_output(Speed::Low);
    let mut i2c_config = i2c::Config::default();
    i2c_config.frequency = Hertz(400_000);
    // A chip that isn't there must not hold anything up.
    i2c_config.timeout = embassy_time::Duration::from_millis(50);
    let s = S.init(Secure {
        i2c: I2c::new_blocking(p.I2C2, p.PB10, p.PB11, i2c_config),
        reset,
    });
    (
        Parts {
            flash: &Internal,
            chip_a: Wires(a),
            chip_b: Wires(b),
            secure_chip: ChipWires(s),
            big: FlashWires(G.init(Big(xspi::Flash::open()))),
            boot_keys: &KEYS,
            #[cfg(feature = "w72")]
            w72: Some(crate::w72::init(crate::w72::Pins {
                ready: p.PA8,
                reset: p.PA11,
                boot: p.PM8,
                select: p.PM12,
            })),
            hardware_key: has_key.then_some(hardware_key),
        },
        fast.then_some(UsbPins {
            usb: p.USB_OTG_HS,
            dp: p.PM6,
            dm: p.PM5,
        }),
    )
}
