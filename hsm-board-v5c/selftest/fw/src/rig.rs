//! The board's wires, and the list of tests.

use crate::start::{self, Cell, Start};
use crate::usb;
use core::fmt::{self, Write};
use embassy_stm32::adc::{self, Adc, SampleTime};
use embassy_stm32::flash::Flash;
use embassy_stm32::gpio::{AnyPin, Flex, Level, Output, Pull, Speed};
use embassy_stm32::hash::{self, Algorithm, DataType, Hash};
use embassy_stm32::i2c::{self, I2c};
use embassy_stm32::mode::Blocking;
use embassy_stm32::ospi::{self, AddressSize, DummyCycles, Ospi, OspiWidth, TransferConfig};
use embassy_stm32::rng::{self, Rng};
use embassy_stm32::spi::{self, Spi};
use embassy_stm32::time::Hertz;
use embassy_stm32::usart::{self, Uart};
use embassy_stm32::wdg::IndependentWatchdog;
use embassy_stm32::{bind_interrupts, pac, peripherals, Peri};
use embassy_time::{block_for, Duration, Instant};
use selftest_core::*;
use static_cell::StaticCell;

bind_interrupts!(struct Irqs {
    RNG => rng::InterruptHandler<peripherals::RNG>;
    HASH => hash::InterruptHandler<peripherals::HASH>;
});

/// Code 7.  The driver's table names it 160.5 clocks; in ST's RM0456 it is
/// the longest one for this converter, 814 clocks.
const LONGEST: SampleTime = SampleTime::CYCLES160_5;

// ─── Report ──────────────────────────────────────────────────────────────────

pub struct Port(Uart<'static, Blocking>);
impl Write for Port {
    fn write_str(&mut self, s: &str) -> fmt::Result {
        self.0.blocking_write(s.as_bytes()).map_err(|_| fmt::Error)
    }
}

/// A short remark behind a result.
#[derive(Default)]
struct Note {
    b: heapless_text::Text,
}
mod heapless_text {
    pub struct Text(pub [u8; 72], pub usize);
    impl Default for Text {
        fn default() -> Self {
            Text([0; 72], 0)
        }
    }
    impl core::fmt::Write for Text {
        fn write_str(&mut self, s: &str) -> core::fmt::Result {
            for &c in s.as_bytes() {
                if self.1 < self.0.len() {
                    self.0[self.1] = c;
                    self.1 += 1;
                }
            }
            Ok(())
        }
    }
}
macro_rules! note {
    ($n:expr, $($a:tt)*) => { let _ = write!($n.b, $($a)*); };
}

// ─── Wires ───────────────────────────────────────────────────────────────────

struct Wait;
impl Delay for Wait {
    fn delay_us(&mut self, us: u32) {
        block_for(Duration::from_micros(us.into()));
    }
}
macro_rules! waits {
    ($($t:ty),*) => { $(impl Delay for $t { fn delay_us(&mut self, us: u32) { Wait.delay_us(us) } })* };
}
waits!(Backup, Big, Se<'_>, W72<'_>);

struct Backup {
    spi: Spi<'static, Blocking, spi::mode::Master>,
    cs: Output<'static>,
}
impl memory::Spi for Backup {
    fn frame(&mut self, b: &mut [u8]) {
        self.cs.set_low();
        let _ = self.spi.blocking_transfer_in_place(b);
        self.cs.set_high();
    }
}

struct Big(Ospi<'static, peripherals::OCTOSPI1, Blocking>);
impl quad::Flash for Big {
    fn command(&mut self, op: u8, addr: Option<u32>, dummy: u8, four: bool, d: quad::Data) -> bool {
        let width = |used| if used { OspiWidth::SING } else { OspiWidth::NONE };
        let t = TransferConfig {
            iwidth: OspiWidth::SING,
            instruction: Some(op.into()),
            adwidth: width(addr.is_some()),
            address: addr,
            adsize: AddressSize::_32bit,
            dwidth: match d {
                quad::Data::None => OspiWidth::NONE,
                _ if four => OspiWidth::QUAD,
                _ => OspiWidth::SING,
            },
            dummy: if dummy == 8 { DummyCycles::_8 } else { DummyCycles::_0 },
            ..Default::default()
        };
        match d {
            quad::Data::None => self.0.blocking_command(&t),
            quad::Data::Read(b) => self.0.blocking_read(b, t),
            quad::Data::Write(b) => self.0.blocking_write(b, t),
        }
        .is_ok()
    }
}

type I2 = I2c<'static, Blocking, i2c::Master>;

struct Se<'a> {
    bus: &'a mut I2,
    reset: &'a mut Flex<'static>,
}
impl secure::Bus for Se<'_> {
    fn write(&mut self, a: u8, d: &[u8]) -> bool {
        self.bus.blocking_write(a, d).is_ok()
    }
    fn read(&mut self, a: u8, d: &mut [u8]) -> bool {
        self.bus.blocking_read(a, d).is_ok()
    }
    fn reset(&mut self, on: bool) {
        pull(self.reset, on);
    }
    fn idle_high(&mut self) -> bool {
        // The port's own view of the pins: SCL is PB13, SDA is PB14.
        let i = pac::GPIOB.idr().read().0;
        i >> 13 & 3 == 3
    }
}

/// Low, or let go.  Never driven high.
fn pull(p: &mut Flex<'static>, low: bool) {
    p.set_low();
    p.set_as_input_output(Speed::Low);
    if low {
        p.set_low()
    } else {
        p.set_high()
    }
}

struct W72<'a> {
    pins: &'a mut W72Pins,
    spi: Option<Spi<'static, Blocking, spi::mode::Master>>,
}
pub struct W72Pins {
    cs: Flex<'static>,
    ready: Flex<'static>,
    reset: Flex<'static>,
}
fn w72_spi(mode: u8) -> spi::Config {
    let mut c = spi::Config::default();
    c.mode = if mode == 3 { spi::MODE_3 } else { spi::MODE_0 };
    c.frequency = Hertz(500_000);
    c.gpio_speed = Speed::Low;
    c
}
impl w72::Link for W72<'_> {
    fn powered(&mut self) -> bool {
        // Its 10 kOhm pull-up only works when its supply is on.
        self.pins.ready.set_as_input(Pull::Down);
        Wait.delay_us(200);
        self.pins.ready.is_high()
    }
    fn reset(&mut self, on: bool) {
        pull(&mut self.pins.reset, on);
    }
    fn mode(&mut self, mode: u8) {
        self.spi = None;
        // SAFETY: this port and its pins are used nowhere else, and the
        // former user was just dropped.
        let p = unsafe { embassy_stm32::Peripherals::steal() };
        self.spi = Some(Spi::new_blocking(p.SPI1, p.PA5, p.PB5, p.PB4, w72_spi(mode)));
        self.pins.cs.set_high();
        self.pins.cs.set_as_output(Speed::Low);
    }
    fn frame(&mut self, b: &mut [u8]) {
        self.pins.cs.set_low();
        Wait.delay_us(20);
        if let Some(s) = &mut self.spi {
            let _ = s.blocking_transfer_in_place(b);
        }
        Wait.delay_us(20);
        self.pins.cs.set_high();
    }
    fn ready_high(&mut self) -> bool {
        self.pins.ready.is_high()
    }
}
impl Drop for W72<'_> {
    /// Leave nothing driven, in case its supply goes away.
    fn drop(&mut self) {
        self.pins.cs.set_as_analog();
        pull(&mut self.pins.reset, false);
    }
}

struct Keys {
    col: [Flex<'static>; 3],
    row: [Flex<'static>; 4],
    ok: Flex<'static>,
}
impl Keys {
    fn low(p: &mut Flex<'static>) {
        p.set_low();
        p.set_as_output(Speed::Low);
        Wait.delay_us(50);
    }
}
impl keys::Lines for Keys {
    fn col_low(&mut self, c: usize) {
        self.release();
        Self::low(&mut self.col[c]);
    }
    fn row_low(&mut self, r: usize) {
        self.release();
        Self::low(&mut self.row[r]);
    }
    fn release(&mut self) {
        for p in self.col.iter_mut().chain(&mut self.row) {
            p.set_as_input(Pull::Up);
        }
        Wait.delay_us(50);
    }
    fn row(&mut self, r: usize) -> bool {
        self.row[r].is_high()
    }
    fn col(&mut self, c: usize) -> bool {
        self.col[c].is_high()
    }
    fn ok(&mut self) -> bool {
        self.ok.is_high()
    }
}

struct Lamps<'a>(&'a mut I2);
impl expander::Regs for Lamps<'_> {
    fn read(&mut self, reg: u8) -> Option<[u8; 2]> {
        let mut v = [0; 2];
        self.0.blocking_write_read(expander::ADDRESS, &[reg], &mut v).ok()?;
        Some(v)
    }
    fn write(&mut self, reg: u8, v: [u8; 2]) -> bool {
        self.0.blocking_write(expander::ADDRESS, &[reg, v[0], v[1]]).is_ok()
    }
}

// ─── The rig ─────────────────────────────────────────────────────────────────

pub struct Rig {
    pub uart: Port,
    dog: IndependentWatchdog<'static, peripherals::IWDG>,
    hse: bool,
    lse: bool,
    cell: Cell,
    adc: Adc<'static, peripherals::ADC1>,
    rng: Option<Peri<'static, peripherals::RNG>>,
    hash: Hash<'static, peripherals::HASH, Blocking>,
    flash: Flash<'static, embassy_stm32::flash::Blocking>,
    a: Backup,
    b: Backup,
    big: Big,
    se: I2,
    se_reset: Flex<'static>,
    w72: W72Pins,
    keys: Keys,
    case: Flex<'static>,
    lamp: Flex<'static>,
    screen: I2,
    keys_done: bool,
    case_done: bool,
    tally: Tally,
    seed: u32,
}

fn i2c_config() -> i2c::Config {
    let mut c = i2c::Config::default();
    c.frequency = Hertz(100_000);
    c.timeout = Duration::from_millis(50);
    c
}

impl Rig {
    pub fn new(s: Start) -> Rig {
        let p = s.p;
        let mut dog = IndependentWatchdog::new(p.IWDG, 10_000_000);
        dog.unleash();
        let u = Uart::new_blocking(p.USART1, p.PA10, p.PA9, usart::Config::default());
        let id = uid();
        static ID: StaticCell<[u8; 24]> = StaticCell::new();
        usb::start(p.USB_OTG_HS, p.PA12, p.PA11, core::str::from_utf8(ID.init(id)).unwrap_or("?"));

        let mut slow = spi::Config::default();
        slow.frequency = Hertz(8_000_000);
        let high = |p: Peri<'static, AnyPin>| Output::new(p, Level::High, Speed::Medium);
        let mut o = ospi::Config::default();
        o.memory_type = ospi::MemoryType::Standard;
        o.device_size = ospi::MemorySize::_64MiB;
        o.chip_select_high_time = ospi::ChipSelectHighTime::_4Cycle;
        o.clock_prescaler = 3; // 160 / 4 = 40 MHz
        o.sample_shifting = true;
        let mut adc = Adc::new_with_config(
            p.ADC1,
            adc::AdcConfig {
                averaging: Some(adc::Averaging::Samples16),
                ..Default::default()
            },
        );
        let mut vref = adc.enable_vrefint();
        block_for(Duration::from_millis(1));
        adc.blocking_read(&mut vref, LONGEST);

        let mut r = Rig {
            uart: Port(match u {
                Ok(u) => u,
                Err(_) => panic!(),
            }),
            dog,
            hse: s.hse,
            lse: s.lse,
            cell: s.cell,
            adc,
            rng: Some(p.RNG),
            hash: Hash::new_blocking(p.HASH, Irqs),
            flash: Flash::new_blocking(p.FLASH),
            a: Backup {
                cs: high(p.PC0.into()),
                spi: Spi::new_blocking(p.SPI2, p.PB10, p.PC3, p.PC2, slow),
            },
            b: Backup {
                cs: high(p.PD2.into()),
                spi: Spi::new_blocking(p.SPI3, p.PC10, p.PC12, p.PC11, slow),
            },
            big: Big(Ospi::new_blocking_quadspi(
                p.OCTOSPI1, p.PA3, p.PB1, p.PB0, p.PA7, p.PA6, p.PA2, o,
            )),
            se: I2c::new_blocking(p.I2C2, p.PB13, p.PB14, i2c_config()),
            se_reset: Flex::new(p.PC6),
            w72: W72Pins {
                cs: Flex::new(p.PA4),
                ready: Flex::new(p.PB2),
                reset: Flex::new(p.PC9),
            },
            keys: Keys {
                col: [Flex::new(p.PA0), Flex::new(p.PA1), Flex::new(p.PB8)],
                row: [Flex::new(p.PA8), Flex::new(p.PC7), Flex::new(p.PC8), Flex::new(p.PB15)],
                ok: Flex::new(p.PC1),
            },
            case: Flex::new(p.PC13),
            lamp: Flex::new(p.PA15),
            screen: I2c::new_blocking(p.I2C1, p.PB6, p.PB7, i2c_config()),
            keys_done: false,
            case_done: false,
            tally: Tally::default(),
            seed: u32::from_le_bytes([id[20], id[21], id[22], id[23]]),
        };
        r.keys.ok.set_as_input(Pull::Up);
        r.case.set_as_input(Pull::Up);
        pull(&mut r.se_reset, false);
        r
    }

    /// Green, red, or off.
    pub fn light(&mut self, c: Option<bool>) {
        match c {
            None => self.lamp.set_as_input(Pull::None),
            Some(green) => {
                if green {
                    self.lamp.set_low()
                } else {
                    self.lamp.set_high()
                }
                self.lamp.set_as_output(Speed::Low);
            }
        }
    }

    pub fn idle(&mut self) {
        self.dog.pet();
        self.show(self.tally.verdict(), Instant::now().as_millis() % 1000 < 500);
    }

    pub fn key(&mut self) -> Option<u8> {
        embedded_hal_nb::serial::Read::read(&mut self.uart.0).ok()
    }

    fn step(&mut self, id: u32, name: &str, f: impl FnOnce(&mut Rig, &mut Note) -> Outcome) {
        self.dog.pet();
        let mut n = Note::default();
        let o = if start::hung(id) {
            Fail("the chip stopped here, so this test was left out")
        } else {
            start::running(id);
            let o = f(self, &mut n);
            start::done();
            o
        };
        self.tally.add(o);
        let (w, why) = match o {
            Pass => ("PASS", ""),
            Fail(w) => ("FAIL", w),
            Skip(w) => ("SKIP", w),
        };
        let text = core::str::from_utf8(&n.b.0[..n.b.1]).unwrap_or("");
        let gap = if why.is_empty() || text.is_empty() { "" } else { "; " };
        let _ = writeln!(self.uart, "{w} {name} {why}{gap}{text}\r");
    }

    pub fn run(&mut self) {
        self.tally = Tally::default();
        self.light(None);
        let id = uid();
        let _ = writeln!(
            self.uart,
            "\r\nSELFTEST 1 HSM5c {}\r",
            core::str::from_utf8(&id).unwrap_or("?")
        );
        self.step(0, "core-supply", |_, _| outcome(switcher()));
        self.step(1, "supply", Rig::supply);
        self.step(2, "main-crystal", |r, _| if r.hse { Pass } else { Fail("16 MHz crystal doesn't start") });
        self.step(3, "time-crystal", Rig::crystals);
        self.step(4, "memory", |_, n| outcome(ram(n)));
        self.step(5, "own-flash", Rig::own_flash);
        self.step(6, "random", Rig::random);
        self.step(7, "sha256", Rig::sha);
        // Both are written before either is read back, so shared or swapped
        // wires show.
        let seed = self.seed;
        let mut first = [Ok(()); 2];
        self.step(8, "backup-a", |r, n| {
            first = [memory::start(&mut r.a, seed), memory::start(&mut r.b, !seed)];
            let i = memory::id(&mut r.a);
            note!(n, "id {:02X}{:02X}{:02X}", i[0], i[1], i[2]);
            outcome(first[0].and_then(|()| memory::finish(&mut r.a, seed)))
        });
        self.step(9, "backup-b", |r, n| {
            let i = memory::id(&mut r.b);
            note!(n, "id {:02X}{:02X}{:02X}", i[0], i[1], i[2]);
            outcome(first[1].and_then(|()| memory::finish(&mut r.b, !seed)))
        });
        self.step(10, "flash-64mb", |r, n| {
            if let Ok(i) = quad::id(&mut r.big) {
                note!(n, "id {:02X}{:02X}{:02X}", i[0], i[1], i[2]);
            }
            outcome(quad::test(&mut r.big, seed))
        });
        self.step(11, "se052f", |r, _| {
            outcome(secure::test(&mut Se { bus: &mut r.se, reset: &mut r.se_reset }))
        });
        self.step(12, "w72", |r, n| {
            let (o, v) = w72::test(&mut W72 { pins: &mut r.w72, spi: None });
            if let Some(v) = v {
                note!(n, "loader {}.{}.{}", v[0], v[1], v[2]);
            }
            o
        });
        self.step(13, "debug-lights", |r, n| match expander::test(&mut Lamps(&mut r.screen)) {
            Ok(b) => {
                let on = |b| if b { "on" } else { "off" };
                note!(n, "W72 power {}, loader {}, switch 7 {}, backup lock {}", on(b.w72_on), on(b.loader), on(b.spare), on(b.locked));
                Pass
            }
            Err(e) => Fail(e),
        });
        self.step(14, "screen", |r, _| r.draw(false));
        self.step(15, "keys", |r, _| match keys::test(&mut r.keys) {
            _ if r.keys_done => Pass,
            o => o,
        });
        self.step(16, "case-switch", |r, n| {
            note!(n, "now {}", if r.case.is_low() { "closed" } else { "open" });
            if r.case_done {
                Pass
            } else {
                Skip("send KT, then open and close it")
            }
        });
        self.step(17, "coin-cell", Rig::cell);
        self.step(18, "usb-pc", |_, n| {
            let (bytes, fast) = usb::seen();
            note!(n, "{bytes} bytes");
            match (bytes >= 4096, fast) {
                (true, true) => Pass,
                (true, false) => Fail("runs at full speed only"),
                _ => Skip("the PC's test program hasn't used it yet"),
            }
        });
        let t = self.tally;
        let v = match t.verdict() {
            Verdict::Pass => "PASS",
            Verdict::Partial => "PARTIAL",
            Verdict::Fail => "FAIL",
        };
        let _ = writeln!(self.uart, "RESULT {v} pass={} fail={} skip={}\r", t.pass, t.fail, t.skip);
    }

    fn supply(&mut self, n: &mut Note) -> Outcome {
        let mut v = self.adc.enable_vrefint();
        block_for(Duration::from_millis(1));
        let got = self.adc.blocking_read(&mut v, LONGEST);
        // SAFETY: ST's calibration bytes, one at a time as the address is odd.
        let cal = unsafe {
            let p = 0x0BFA_07A5 as *const u8;
            u16::from_le_bytes([p.read_volatile(), p.add(1).read_volatile()])
        };
        match supply_mv(got, cal) {
            None => Skip("ST's calibration number is missing"),
            Some(mv) => {
                note!(n, "{mv} mV");
                if (3150..=3450).contains(&mv) {
                    Pass
                } else {
                    Fail("3.3 V is out of range")
                }
            }
        }
    }

    /// Time half a second of the small crystal with the big one.
    fn crystals(&mut self, n: &mut Note) -> Outcome {
        if !self.lse {
            return Fail("32.768 kHz crystal doesn't start");
        }
        if !self.hse {
            return Skip("nothing to compare it with");
        }
        // 256 steps a second, counting down.
        let ticks = || {
            let s = pac::RTC.ssr().read().ss() as u8;
            let _ = pac::RTC.dr().read(); // lets the next value in
            s
        };
        let edge = || {
            let (t, s) = (Instant::now(), ticks());
            while ticks() == s {
                if t.elapsed().as_millis() > 100 {
                    return None;
                }
            }
            Some((ticks(), cycles()))
        };
        let Some((s0, c0)) = edge() else {
            return Fail("the clock doesn't tick");
        };
        while s0.wrapping_sub(ticks()) < 128 {}
        let took = cycles().wrapping_sub(c0);
        const HALF: u32 = 80_000_000;
        note!(n, "{} ppm apart", (i64::from(took) - i64::from(HALF)) * 1_000_000 / i64::from(HALF));
        if within_ppm(took, HALF, 200) {
            Pass
        } else {
            Fail("the two crystals disagree")
        }
    }

    fn own_flash(&mut self, n: &mut Note) -> Outcome {
        const LAST: u32 = 0x40_0000 - 0x2000;
        // SAFETY: ST's size word.
        let kb = unsafe { (0x0BFA_07A0 as *const u16).read_volatile() };
        note!(n, "{kb} KB");
        if kb != 4096 {
            return Fail("wrong size");
        }
        let mut b = [0u8; 256];
        let end = LAST + 0x2000;
        if self.flash.blocking_erase(LAST, end).is_err() {
            return Fail("doesn't erase");
        }
        for at in (LAST..end).step_by(256) {
            for (i, x) in b.iter_mut().enumerate() {
                *x = pattern(self.seed, at + i as u32);
            }
            if self.flash.blocking_write(at, &b).is_err() {
                return Fail("doesn't write");
            }
        }
        for at in (LAST..end).step_by(256) {
            if self.flash.blocking_read(at, &mut b).is_err()
                || b.iter().enumerate().any(|(i, x)| *x != pattern(self.seed, at + i as u32))
            {
                return Fail("read back wrong data");
            }
        }
        let _ = self.flash.blocking_erase(LAST, end);
        if start::needs_note() {
            let _ = self.flash.blocking_erase(start::NOTE, start::NOTE + 0x2000);
            let _ = self.flash.blocking_write(start::NOTE, &start::note());
        }
        Pass
    }

    fn random(&mut self, _: &mut Note) -> Outcome {
        // Made here and not at start-up: a dead one never finishes, and then
        // the watchdog names it.
        if let Some(p) = self.rng.take() {
            let mut r = Rng::new(p, Irqs);
            let (mut a, mut b) = ([0u8; 64], [0u8; 64]);
            r.fill_bytes(&mut a);
            r.fill_bytes(&mut b);
            drop(r);
            // SAFETY: its only user was just dropped.
            self.rng = Some(unsafe { peripherals::RNG::steal() });
            let ones: u32 = a.iter().chain(&b).map(|x| x.count_ones()).sum();
            // 1024 bits: 512 ones, give or take 6 times 16.
            if a == b || !(416..=608).contains(&ones) {
                return Fail("doesn't look random");
            }
        }
        Pass
    }

    fn sha(&mut self, _: &mut Note) -> Outcome {
        const ABC: [u8; 32] = [
            0xba, 0x78, 0x16, 0xbf, 0x8f, 0x01, 0xcf, 0xea, 0x41, 0x41, 0x40, 0xde, 0x5d, 0xae, 0x22, 0x23, 0xb0, 0x03,
            0x61, 0xa3, 0x96, 0x17, 0x7a, 0x9c, 0xb4, 0x10, 0xff, 0x61, 0xf2, 0x00, 0x15, 0xad,
        ];
        let mut d = [0; 32];
        let mut c = self.hash.start(Algorithm::SHA256, DataType::Width8, None);
        self.hash.update_blocking(&mut c, b"abc");
        self.hash.finish_blocking(c, &mut d);
        if d == ABC {
            Pass
        } else {
            Fail("wrong answer")
        }
    }

    fn cell(&mut self, _: &mut Note) -> Outcome {
        match self.cell {
            Cell::Kept => Pass,
            Cell::Lost => Fail("memory or clock lost while unplugged: check the cell"),
            Cell::Unknown => Skip("unplug both USB cables for 10 seconds, then plug in again"),
        }
    }

    // ─── Screen, lights, keys ────────────────────────────────────────────────

    fn draw(&mut self, white: bool) -> Outcome {
        let i = pac::GPIOB.idr().read().0;
        if i >> 6 & 3 != 3 {
            return Fail("a screen wire is stuck low");
        }
        let Some(at) = [0x3C, 0x3D].into_iter().find(|&a| self.screen.blocking_write(a, &[0x00, 0xE3]).is_ok()) else {
            return Skip("no screen plugged in");
        };
        // Works for the SH1106 and the SSD1306: page mode, both charge pumps.
        const ON: [u8; 24] = [
            0x00, 0xAE, 0xD5, 0x80, 0xA8, 0x3F, 0xD3, 0x00, 0x40, 0x8D, 0x14, 0xAD, 0x8B, 0xA1, 0xC8, 0xDA, 0x12, 0x81,
            0x80, 0xD9, 0x22, 0xDB, 0x35, 0xA4,
        ];
        let mut ok = self.screen.blocking_write(at, &ON).is_ok();
        let text = font::line(b"0O 1I 8B");
        for page in 0..8u8 {
            // The SH1106 has 132 columns and shows 2 to 129.
            ok &= self.screen.blocking_write(at, &[0x00, 0xB0 | page, 0x00, 0x10]).is_ok();
            let mut b = [if white { 0xFF } else { 0 }; 133];
            b[0] = 0x40;
            if !white && (3..5).contains(&page) {
                b[3..131].copy_from_slice(&text[page as usize - 3]);
            }
            ok &= self.screen.blocking_write(at, &b).is_ok();
        }
        ok &= self.screen.blocking_write(at, &[0x00, 0xA6, 0xAF]).is_ok();
        if ok {
            Pass
        } else {
            Fail("the screen stops answering")
        }
    }

    /// For the operator's eyes: 1.5 s each.
    pub fn lights(&mut self) {
        let look = |r: &mut Rig, what: &str| {
            r.dog.pet();
            let _ = writeln!(r.uart, "LOOK {what}\r");
            block_for(Duration::from_millis(1500));
        };
        self.light(Some(true));
        look(self, "green light");
        self.light(Some(false));
        look(self, "red light");
        self.light(None);
        look(self, "both lights off");
        for i in 0..8 {
            expander::show(&mut Lamps(&mut self.screen), 1 << i, false);
            block_for(Duration::from_millis(200));
        }
        expander::show(&mut Lamps(&mut self.screen), 0xFF, false);
        look(self, "all eight debug lights");
        expander::show(&mut Lamps(&mut self.screen), 0, true);
        look(self, "APPROVE light, and the key board's if it is fitted");
        expander::show(&mut Lamps(&mut self.screen), 0, false);
        self.draw(true);
        look(self, "white screen");
        self.draw(false);
        look(self, "screen shows 0O 1I 8B");
        let _ = writeln!(self.uart, "DONE LT\r");
    }

    /// Every key, OK and the case switch, for up to three minutes.  Any
    /// letter stops it.
    pub fn keys(&mut self) {
        use keys::Lines;
        let (t, mut seen, mut last) = (Instant::now(), 0, 0);
        let (mut ok, mut case, mut arm) = (false, [false; 2], [false; 2]);
        let _ = writeln!(self.uart, "KEYS press all 20, then OK or APPROVE, turn DIP switch 5 on and off, then open and close the case switch\r");
        while t.elapsed().as_secs() < 180 && self.key().is_none_or(|c| c == b'\n' || c == b'\r') {
            self.dog.pet();
            let p = keys::scan(&mut self.keys);
            let a = (p & keys::ARM != 0) as usize;
            let p = p & keys::ALL;
            if !arm[a] {
                arm[a] = true;
                let _ = writeln!(self.uart, "ARM {}\r", ["off", "on"][a]);
            }
            if p != last && p.count_ones() == 1 && seen & p == 0 {
                let i = p.trailing_zeros() as usize;
                seen |= p;
                let _ = writeln!(
                    self.uart,
                    "KEY {}{} row {}, {} left\r",
                    i % 12 / 4 + 1,
                    if i < 12 { 'A' } else { 'B' },
                    i % 4 + 1,
                    (keys::ALL & !seen).count_ones()
                );
            }
            last = p;
            if !ok && !self.keys.ok() {
                ok = true;
                let _ = writeln!(self.uart, "KEY OK\r");
            }
            let c = self.case.is_low() as usize;
            if !case[c] {
                case[c] = true;
                let _ = writeln!(self.uart, "CASE {}\r", ["open", "closed"][c]);
            }
            self.keys_done |= seen & keys::ALL == keys::ALL && ok && arm == [true; 2] && a == 0;
            self.case_done |= case == [true; 2];
            if self.keys_done && self.case_done {
                break;
            }
            block_for(Duration::from_millis(15));
        }
        let word = |b| if b { "PASS" } else { "FAIL" };
        let _ = writeln!(
            self.uart,
            "DONE KT keys={} case={}\r",
            word(self.keys_done),
            word(self.case_done)
        );
    }
}

fn uid() -> [u8; 24] {
    let mut o = [0; 24];
    for (i, b) in embassy_stm32::uid::uid().iter().enumerate() {
        o[2 * i] = b"0123456789ABCDEF"[(b >> 4) as usize];
        o[2 * i + 1] = b"0123456789ABCDEF"[(b & 15) as usize];
    }
    o
}

fn cycles() -> u32 {
    // SAFETY: turning on and reading a counter nobody else uses.
    unsafe {
        let mut p = cortex_m::Peripherals::steal();
        if !cortex_m::peripheral::DWT::cycle_counter_enabled() {
            p.DCB.enable_trace();
            p.DWT.enable_cycle_counter();
        }
    }
    cortex_m::peripheral::DWT::cycle_count()
}

/// The core on its switching supply, which needs the coil L1.
fn switcher() -> Step {
    use pac::pwr::vals::Regsel;
    pac::PWR.cr3().modify(|w| w.set_regsel(Regsel::SMPS));
    let t = Instant::now();
    while pac::PWR.svmsr().read().regs() != Regsel::SMPS {
        if t.elapsed().as_millis() > 50 {
            return Err("the switching supply doesn't start: check L1");
        }
    }
    Ok(())
}

/// All memory above the program's own 64 KB: each word gets a value that
/// belongs to its address, then the opposite.
fn ram(n: &mut Note) -> Step {
    const FROM: usize = 0x2001_0000;
    const TO: usize = 0x2000_0000 + 2496 * 1024;
    let mix = |a: usize| (a as u32).wrapping_mul(0x9E37_79B1).rotate_left(7);
    for flip in [0, u32::MAX] {
        // SAFETY: the linker keeps the program out of this range (build.rs).
        for a in (FROM..TO).step_by(4) {
            unsafe { (a as *mut u32).write_volatile(mix(a) ^ flip) };
        }
        for a in (FROM..TO).step_by(4) {
            if unsafe { (a as *const u32).read_volatile() } != mix(a) ^ flip {
                note!(n, "at {a:08X}");
                return Err("read back wrong data");
            }
        }
    }
    note!(n, "{} KB", (TO - FROM) / 1024);
    Ok(())
}
