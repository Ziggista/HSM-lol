//! The board's wires put to use, and the order of the tests.

use crate::start::{self, Cell, Keep, Start};
use crate::{own, usb};
use embassy_stm32::adc::{self, Adc, SampleTime};
use embassy_stm32::gpio::{AnyPin, Flex, Level, Output, Pull, Speed};
use embassy_stm32::hash::{self, Algorithm, DataType, Hash};
use embassy_stm32::i2c::{self, I2c};
use embassy_stm32::mode::Blocking;
use embassy_stm32::rng::{self, Rng};
use embassy_stm32::spi::{self, Spi};
use embassy_stm32::time::Hertz;
use embassy_stm32::usart::{self, Uart};
use embassy_stm32::wdg::IndependentWatchdog;
use embassy_stm32::xspi::{self, AddressSize, DummyCycles, TransferConfig, Xspi, XspiWidth};
use embassy_stm32::{bind_interrupts, pac, peripherals, Peri};
use embassy_time::{block_for, Duration, Instant};
use guide::{Ask, Guide, Now};
use note::Note;
use list::{Test, ALL, LIST, N};
use panel::{Lamp, Lines, Results, Verdict};
use selftest_core::*;
use static_cell::StaticCell;

bind_interrupts!(struct Irqs {
    RNG => rng::InterruptHandler<peripherals::RNG>;
    HASH => hash::InterruptHandler<peripherals::HASH>;
});

// ─── Report ──────────────────────────────────────────────────────────────────

pub struct Port(Uart<'static, Blocking>);
impl Port {
    /// Plain text, without the formatting code and its size.
    pub fn put(&mut self, parts: &[&[u8]]) {
        for p in parts {
            let _ = self.0.blocking_write(p);
        }
    }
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
waits!(Backup, Big, Work, Se<'_>, W72<'_>);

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

struct Big(Xspi<'static, peripherals::XSPI2, Blocking>);
impl quad::Flash for Big {
    fn command(&mut self, op: u8, addr: Option<u32>, dummy: u8, four: bool, d: quad::Data) -> bool {
        let t = TransferConfig {
            iwidth: XspiWidth::SING,
            instruction: Some(op.into()),
            adwidth: if addr.is_some() { XspiWidth::SING } else { XspiWidth::NONE },
            address: addr,
            adsize: AddressSize::_32bit,
            dwidth: match d {
                quad::Data::None => XspiWidth::NONE,
                _ if four => XspiWidth::QUAD,
                _ => XspiWidth::SING,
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

/// The 32 MB memory.
///
/// Registers and the eight-line data go as single commands.  On sixteen lines
/// the memory counts in words, and ST's port translates for it in its "AP
/// Memory 16 bits" mode.  ST's own code, and everybody else's that we found,
/// uses that only through the window at 9000_0000h, so this does too.
struct Work {
    port: Xspi<'static, peripherals::XSPI1, Blocking>,
    dog: &'static mut IndependentWatchdog<'static, peripherals::IWDG>,
    window: bool,
}
const WINDOW: u32 = 0x9000_0000;
impl Work {
    fn command(op: u32, at: u32) -> TransferConfig {
        TransferConfig {
            iwidth: XspiWidth::OCTO,
            instruction: Some(op),
            adwidth: XspiWidth::OCTO,
            address: Some(at),
            adsize: AddressSize::_32bit,
            addtr: true,
            ..Default::default()
        }
    }
    /// With data.  The memory starts with five waiting clocks for reading
    /// and writing; the port counts one less.  Reads follow its strobes, so
    /// they also fit when it needs longer.
    fn data(op: u32, at: u32, width: XspiWidth) -> TransferConfig {
        TransferConfig { dwidth: width, ddtr: true, dqse: true, dummy: DummyCycles::_4, ..Self::command(op, at) }
    }
    fn close(&mut self) {
        if self.window {
            cortex_m::asm::dsb();
            start::outside(false);
            // In the order of ST's driver: stop what runs, wait, then leave
            // the mode.
            let x = pac::XSPI1;
            x.cr().modify(|w| w.set_abort(true));
            let t = Instant::now();
            while (x.sr().read().busy() || x.cr().read().abort()) && t.elapsed().as_millis() < 100 {}
            x.fcr().write(|w| w.set_ctcf(true));
            x.cr().modify(|w| {
                w.set_tcen(false);
                w.set_fmode(pac::xspi::vals::Fmode::B_0X0);
            });
            self.window = false;
        }
    }
}
impl psram::Ram for Work {
    fn reset(&mut self) -> bool {
        self.close();
        let t = TransferConfig { addtr: false, ..Self::command(0xFF, 0) };
        let ok = self.port.blocking_command(&t).is_ok();
        Wait.delay_us(1000);
        ok
    }
    fn register(&mut self, r: u32) -> Option<u8> {
        let mut b = [0u8; 2];
        self.port.blocking_read(&mut b, Self::data(0x40, r, XspiWidth::OCTO)).ok()?;
        Some(b[0])
    }
    fn set_register(&mut self, r: u32, v: u8) -> bool {
        // No waiting clocks and no strobes here.
        let t = TransferConfig { dqse: false, dummy: DummyCycles::_0, ..Self::data(0xC0, r, XspiWidth::OCTO) };
        self.port.blocking_write(&[v, v], t).is_ok()
    }
    fn lines(&mut self, sixteen: bool) -> bool {
        self.close();
        let kind: u8 = if sixteen { xspi::MemoryType::APMemory16Bits } else { xspi::MemoryType::APMemory }.into();
        pac::XSPI1.cr().modify(|w| w.set_en(false));
        pac::XSPI1.dcr1().modify(|w| w.set_mtyp(pac::xspi::vals::Mtyp::from_bits(kind)));
        pac::XSPI1.cr().modify(|w| w.set_en(true));
        if sixteen {
            let (r, w) = (Self::data(0x20, 0, XspiWidth::HEXA), Self::data(0xA0, 0, XspiWidth::HEXA));
            let only = |t| TransferConfig { address: None, ..t };
            if self.port.enable_memory_mapped_mode(only(r), only(w)).is_err() {
                return false;
            }
            // Lets the memory go after 32 idle clocks, so it can refresh.
            pac::XSPI1.lptr().write(|w| w.set_timeout(32));
            pac::XSPI1.cr().modify(|w| w.set_tcen(true));
            self.window = true;
            start::outside(true);
        }
        true
    }
    fn read(&mut self, at: u32, b: &mut psram::Block) -> bool {
        if !self.window {
            return self.port.blocking_read(&mut b[..], Self::data(0x20, at, XspiWidth::OCTO)).is_ok();
        }
        for (i, c) in b.chunks_exact_mut(8).enumerate() {
            // SAFETY: inside the 32 MB window, which is open.
            let v = unsafe { ((WINDOW + at) as *const u64).add(i).read_volatile() };
            c.copy_from_slice(&v.to_le_bytes());
        }
        true
    }
    fn write(&mut self, at: u32, b: &psram::Block) -> bool {
        if !self.window {
            return self.port.blocking_write(&b[..], Self::data(0xA0, at, XspiWidth::OCTO)).is_ok();
        }
        for (i, c) in b.chunks_exact(8).enumerate() {
            let v = u64::from_le_bytes([c[0], c[1], c[2], c[3], c[4], c[5], c[6], c[7]]);
            // SAFETY: as above.
            unsafe { ((WINDOW + at) as *mut u64).add(i).write_volatile(v) };
        }
        cortex_m::asm::dsb();
        true
    }
    fn alive(&mut self) {
        self.dog.pet();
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
        // The port's own view of the pins: SCL is PB10, SDA is PB11.
        let i = pac::GPIOB.idr().read().0;
        i >> 10 & 3 == 3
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
    switch: Flex<'static>,
    strap: Flex<'static>,
}
fn w72_spi(mode: u8) -> spi::Config {
    let mut c = spi::Config::default();
    c.mode = if mode == 3 { spi::MODE_3 } else { spi::MODE_0 };
    c.frequency = Hertz(500_000);
    c.gpio_speed = Speed::Low;
    c
}
impl w72::Link for W72<'_> {
    fn switch_on(&mut self) -> bool {
        self.pins.switch.is_low()
    }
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
        self.spi = Some(Spi::new_blocking(p.SPI5, p.PM11, p.PM13, p.PM14, w72_spi(mode)));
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
    dog: &'static mut IndependentWatchdog<'static, peripherals::IWDG>,
    hse: bool,
    lse: bool,
    cell: Cell,
    adc: Adc<'static, peripherals::ADC1>,
    rng: Option<Peri<'static, peripherals::RNG>>,
    hash: Hash<'static, peripherals::HASH, Blocking>,
    a: Backup,
    b: Backup,
    lock: Flex<'static>,
    big: Big,
    work: Work,
    se: I2,
    se_reset: Flex<'static>,
    w72: W72Pins,
    keys: Keys,
    spare: Flex<'static>,
    case: Flex<'static>,
    lamp: Flex<'static>,
    approve: Flex<'static>,
    screen: I2,
    screen_at: Option<u8>,
    /// What the screen and the eight lights show now.
    shown: (Option<(Lines, bool)>, Option<u8>),
    results: Results,
    notes: [Note; N],
    guide: Guide,
    asked: Ask,
    serial: bool,
    wipe: bool,
    seed: u32,
}

fn i2c_config(khz: u32) -> i2c::Config {
    let mut c = i2c::Config::default();
    c.frequency = Hertz(khz * 1000);
    c.timeout = Duration::from_millis(50);
    c
}

impl Rig {
    pub fn new(s: Start) -> Rig {
        let p = s.p;
        let w = crate::pins::board_pins!(p);
        static DOG: StaticCell<IndependentWatchdog<'static, peripherals::IWDG>> = StaticCell::new();
        let dog = DOG.init(IndependentWatchdog::new(p.IWDG, 10_000_000));
        dog.unleash();
        // SAFETY: two users of one watchdog, never at the same time, and all
        // either does is feed it.
        let dog2 = unsafe { &mut *(dog as *mut _) };
        let Ok(u) = Uart::new_blocking(p.USART1, w.SER_RX, w.SER_TX, usart::Config::default()) else {
            panic!()
        };
        let id = uid();
        if s.hse {
            static ID: StaticCell<[u8; 24]> = StaticCell::new();
            usb::start(p.USB_OTG_HS, w.USB_DP, w.USB_DM, core::str::from_utf8(ID.init(id)).unwrap_or("?"));
        }

        let mut slow = spi::Config::default();
        slow.frequency = Hertz(8_000_000);
        let high = |p: Peri<'static, AnyPin>| Output::new(p, Level::High, Speed::Medium);
        // 200 / 4 = 50 MHz for both fast ports: proves the wiring, not the
        // speed.
        let mut o = xspi::Config::default();
        o.memory_type = xspi::MemoryType::Standard;
        o.device_size = xspi::MemorySize::_64MiB;
        o.chip_select_high_time = xspi::ChipSelectHighTime::_4Cycle;
        o.clock_prescaler = 3;
        o.sample_shifting = true;
        let mut m = xspi::Config::default();
        m.memory_type = xspi::MemoryType::APMemory;
        m.device_size = xspi::MemorySize::_32MiB;
        m.clock_prescaler = 3;
        m.fifo_threshold = xspi::FIFOThresholdLevel::_2Bytes;
        // The memory must be let go within a microsecond to refresh itself,
        // and a run must not cross its 1 KB rows.
        m.refresh = 45;
        m.chip_select_boundary = 10;

        let mut r = Rig {
            uart: Port(u),
            dog,
            hse: s.hse,
            lse: s.lse,
            cell: s.cell,
            adc: Adc::new_with_config(
                p.ADC1,
                adc::AdcConfig { averaging: Some(adc::Averaging::Samples16), ..Default::default() },
            ),
            rng: Some(p.RNG),
            hash: Hash::new_blocking(p.HASH, Irqs),
            a: Backup {
                cs: high(w.A_CS.into()),
                spi: Spi::new_blocking(p.SPI2, w.A_SCK, w.A_MOSI, w.A_MISO, slow),
            },
            b: Backup {
                cs: high(w.B_CS.into()),
                spi: Spi::new_blocking(p.SPI3, w.B_SCK, w.B_MOSI, w.B_MISO, slow),
            },
            lock: Flex::new(w.BK_W),
            big: Big(Xspi::new_blocking_quadspi(
                p.XSPI2, w.F_SCK, w.F_MOSI, w.F_MISO, w.F_IO2, w.F_IO3, w.F_CS, o,
            )),
            work: Work {
                port: Xspi::new_blocking_xspi_hexa_dqs_dual(
                    p.XSPI1, w.M_CLK, w.M_D0, w.M_D1, w.M_D2, w.M_D3, w.M_D4, w.M_D5, w.M_D6, w.M_D7, w.M_D8, w.M_D9,
                    w.M_D10, w.M_D11, w.M_D12, w.M_D13, w.M_D14, w.M_D15, w.M_CS, w.M_DQS0, w.M_DQS1, m,
                ),
                dog: dog2,
                window: false,
            },
            se: I2c::new_blocking(p.I2C2, w.SE_SCL, w.SE_SDA, i2c_config(100)),
            se_reset: Flex::new(w.SE_RST),
            w72: W72Pins {
                cs: Flex::new(w.W_CS),
                ready: Flex::new(w.W_IRQ),
                reset: Flex::new(w.W_RST),
                switch: Flex::new(w.W72_EN),
                strap: Flex::new(w.W_BOOT),
            },
            keys: Keys {
                col: [Flex::new(w.COL1), Flex::new(w.COL2), Flex::new(w.COL3)],
                row: [Flex::new(w.ROW1), Flex::new(w.ROW2), Flex::new(w.ROW3), Flex::new(w.ROW4)],
                ok: Flex::new(w.BTN_OK),
            },
            spare: Flex::new(w.SET7),
            case: Flex::new(w.CASE),
            lamp: Flex::new(w.LED),
            approve: Flex::new(w.AP_LIT),
            screen: I2c::new_blocking(p.I2C1, w.SCR_SCL, w.SCR_SDA, i2c_config(400)),
            screen_at: None,
            shown: (None, None),
            results: Results::default(),
            notes: [Note::default(); N],
            guide: Guide::new(start::get(Keep::Done), start::get(Keep::Bad)),
            asked: Ask::Nothing,
            serial: false,
            wipe: false,
            seed: u32::from_le_bytes([id[20], id[21], id[22], id[23]]),
        };
        // The board has no pull-ups on these three; the other two have.
        for p in [&mut r.keys.ok, &mut r.case, &mut r.spare] {
            p.set_as_input(Pull::Up);
        }
        r.w72.switch.set_as_input(Pull::None);
        pull(&mut r.lock, false);
        pull(&mut r.se_reset, false);
        r.approve(false);
        if s.button {
            r.guide.done |= Test::ResetButton.bit();
        }
        match s.cell {
            Cell::Kept => r.guide.done |= Test::CoinCell.bit(),
            Cell::Lost => r.guide.done &= !Test::CoinCell.bit(),
            _ => {}
        }
        // Each of the two needs a restart of its own, so both must last.
        r.keep();
        r.hold_to_start_over();
        r
    }

    /// APPROVE held for two seconds while the board starts: forget the
    /// operator's steps, and allow the memories to be wiped.
    fn hold_to_start_over(&mut self) {
        use keys::Lines;
        let down = |r: &mut Rig| !r.keys.ok() && keys::scan(&mut r.keys) & keys::ALL != keys::PLUG;
        let t = Instant::now();
        while t.elapsed().as_millis() < 2000 {
            self.dog.pet();
            if !down(self) {
                return;
            }
            block_for(Duration::from_millis(15));
        }
        self.start_over();
        self.wipe = true;
        self.approve(true);
        while down(self) && t.elapsed().as_secs() < 12 {
            self.dog.pet();
            block_for(Duration::from_millis(15));
        }
        self.approve(false);
    }

    pub fn start_over(&mut self) {
        start::forget_hangs();
        self.guide = Guide::default();
        self.keep();
    }
    fn keep(&self) {
        start::set(Keep::Done, self.guide.done);
        start::set(Keep::Bad, self.guide.bad);
    }

    // ─── Lights and screen ───────────────────────────────────────────────────

    fn lamp(&mut self, c: Lamp) {
        match c {
            Lamp::Off => return self.lamp.set_as_input(Pull::None),
            Lamp::Green => self.lamp.set_low(),
            Lamp::Red => self.lamp.set_high(),
        }
        self.lamp.set_as_output(Speed::Low);
    }

    /// Both APPROVE lights.
    fn approve(&mut self, on: bool) {
        self.approve.set_level(if on { Level::High } else { Level::Low });
        self.approve.set_as_output(Speed::Low);
    }

    fn eight(&mut self, bits: u8) {
        if self.shown.1 != Some(bits) && expander::show(&mut Lamps(&mut self.screen), bits) {
            self.shown.1 = Some(bits);
        }
    }

    /// Keeps the lights and the screen up to date, and watches what the
    /// operator does.  Call it all the time.
    pub fn idle(&mut self) {
        self.dog.pet();
        let ms = Instant::now().as_millis() as u32;
        if self.lse {
            start::set(Keep::Alive, start::second());
        }
        let on = ms % 1000 < 500;
        // After a failure the board is put aside, so nothing more is asked.
        let ask = if self.results.verdict() == Verdict::Fail { Ask::Nothing } else { self.guide.ask() };
        if ask == Ask::Look {
            let l = panel::look(ms);
            self.lamp(l.main);
            self.eight(l.eight);
            let _ = self.draw(&panel::lines(panel::LOOK_WORDS), l.white);
        } else {
            self.lamp(self.results.main(on));
            self.eight(self.results.eight(on));
            let words = self.results.screen(ask, ms as usize / 2000);
            let _ = self.draw(&words, false);
        }
        self.approve(ask != Ask::Nothing && on);

        let (_, _, fast) = usb::seen();
        let before = (self.guide.done, self.guide.bad);
        self.guide.tick(Now {
            places: keys::scan(&mut self.keys),
            approve: self.keys.ok.is_low(),
            switch: [self.w72.switch.is_low(), self.spare.is_low(), self.lock.is_low()],
            case: self.case.is_low(),
            serial: self.serial,
            pc: fast,
            looking: ask == Ask::Look,
            ms,
        });
        if before != (self.guide.done, self.guide.bad) {
            self.keep();
            self.steps(before.0 ^ self.guide.done | before.1 ^ self.guide.bad);
            self.verdict();
        }
        // Two tests wait for a switch.  Off to on takes the W72's supply a
        // moment, and its test gives it that.
        if self.results.get(Test::W72) == Skip(w72::OFF) && self.w72.switch.is_low() {
            self.step(Test::W72, Rig::signer);
            self.verdict();
        }
        if self.results.get(Test::BackupLock) == Skip(LOCK_ON) && self.lock.is_high() {
            self.step(Test::BackupLock, Rig::backup_lock);
            self.verdict();
        }
        if ask != self.asked {
            self.asked = ask;
            self.say_ask();
        }
        block_for(Duration::from_millis(10));
    }

    fn say_ask(&mut self) {
        self.uart.put(&[b"DO"]);
        if self.asked != Ask::Nothing {
            for w in self.asked.words() {
                let n = w.iter().rposition(|&c| c != b' ').map_or(0, |i| i + 1);
                self.uart.put(&[b" ", &w[..n]]);
            }
        }
        self.uart.put(&[b"\r\n"]);
    }

    /// One byte of a command, if there is one.
    pub fn key(&mut self) -> Option<u8> {
        embedded_hal_nb::serial::Read::read(&mut self.uart.0).ok()
    }
    /// A whole command arrived: the wire from the PC works.
    pub fn heard(&mut self) {
        self.serial = true;
    }
    pub fn allow_wipe(&mut self) {
        self.wipe = true;
    }

    // ─── Running and reporting ───────────────────────────────────────────────

    fn step(&mut self, t: Test, f: impl FnOnce(&mut Rig, &mut Note) -> Outcome) {
        let id = t as u32;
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
        self.found(t, o, n);
    }

    fn found(&mut self, t: Test, o: Outcome, n: Note) {
        self.results.set(t, o);
        self.notes[t as usize] = n;
        self.say(t);
        let bits = self.results.eight(true);
        self.eight(bits);
    }

    fn say(&mut self, t: Test) {
        let (w, why) = match self.results.get(t) {
            Pass => ("PASS", ""),
            Fail(w) => ("FAIL", w),
            Skip(w) => ("SKIP", w),
        };
        let n = self.notes[t as usize];
        let text = n.bytes();
        let gap: &[u8] = if why.is_empty() || text.is_empty() { b"" } else { b"; " };
        let name = LIST[t as usize].name;
        self.uart.put(&[w.as_bytes(), b" ", name.as_bytes(), b" ", why.as_bytes(), gap, text, b"\r\n"]);
    }

    fn head(&mut self) {
        self.uart.put(&[b"\r\nSELFTEST 2 HSM6B ", &uid(), b"\r\n"]);
    }

    fn verdict(&mut self) {
        let v = match self.results.verdict() {
            Verdict::Pass => b"PASS",
            Verdict::Todo => b"TODO",
            Verdict::Fail => b"FAIL",
        };
        self.uart.put(&[b"RESULT ", v, b"\r\n"]);
    }

    /// Everything known, again.
    pub fn report(&mut self) {
        self.head();
        for t in ALL {
            self.say(t);
        }
        self.verdict();
        self.say_ask();
    }

    /// All tests that need nobody, about 20 seconds.
    pub fn run(&mut self) {
        self.results = Results::default();
        self.notes = [Note::default(); N];
        self.shown = (None, None);
        self.lamp(Lamp::Off);
        self.approve(false);
        self.eight(0);
        // Says so itself if there is no screen.
        let _ = self.screen_on();
        let _ = self.draw(&panel::lines(["TESTING", "", "HANDS OFF", ""]), false);
        self.head();
        self.step(Test::CoreSupply, |_, _| outcome(switcher()));
        self.step(Test::Supply, Rig::supply);
        self.step(Test::MainCrystal, |r, _| if r.hse { Pass } else { Fail("24 MHz crystal doesn't start") });
        self.step(Test::TimeCrystal, Rig::crystals);
        self.step(Test::Memory, |_, n| outcome(ram(n)));
        let (seed, wipe) = (self.seed, self.wipe);
        self.step(Test::OwnFlash, |_, _| outcome(own::test(seed)));
        self.step(Test::Random, Rig::random);
        self.step(Test::Sha256, Rig::sha);
        self.step(Test::Ram32, |r, n| {
            let mut f = psram::Found::default();
            let o = psram::test(&mut r.work, psram::SIZE, &mut f);
            for i in (0..16).filter(|i| f.wires >> i & 1 == 1) {
                n.txt("D").num(i).txt(" ");
            }
            if let Some(at) = f.at {
                n.txt("at ").hex(at, 7);
            }
            outcome(o)
        });
        self.step(Test::Flash64, |r, n| {
            if let Ok(i) = quad::id(&mut r.big) {
                n.txt("id ").hex(i[0].into(), 2).hex(i[1].into(), 2).hex(i[2].into(), 2);
            }
            outcome(quad::test(&mut r.big, seed, wipe))
        });
        // Both are written before either is read back, so shared or swapped
        // wires show.
        let mut first = [Ok(()); 2];
        self.step(Test::BackupA, |r, n| {
            first = [memory::probe(&mut r.a, seed, wipe), memory::probe(&mut r.b, !seed, wipe)];
            if first[0].is_ok() {
                first[0] = memory::start(&mut r.a, seed);
            }
            if first[1].is_ok() {
                first[1] = memory::start(&mut r.b, !seed);
            }
            let i = memory::id(&mut r.a);
            n.txt("id ").hex(i[0].into(), 2).hex(i[1].into(), 2).hex(i[2].into(), 2);
            outcome(first[0].and_then(|()| memory::finish(&mut r.a, seed)))
        });
        self.step(Test::BackupB, |r, n| {
            let i = memory::id(&mut r.b);
            n.txt("id ").hex(i[0].into(), 2).hex(i[1].into(), 2).hex(i[2].into(), 2);
            outcome(first[1].and_then(|()| memory::finish(&mut r.b, !seed)))
        });
        self.step(Test::BackupLock, Rig::backup_lock);
        self.step(Test::Se052f, |r, _| {
            outcome(secure::test(&mut Se { bus: &mut r.se, reset: &mut r.se_reset }))
        });
        self.step(Test::W72, Rig::signer);
        self.step(Test::LightChip, |r, _| {
            r.shown.1 = None;
            outcome(expander::test(&mut Lamps(&mut r.screen)))
        });
        self.step(Test::ApproveWire, |r, _| {
            r.approve.set_as_input(Pull::Up);
            Wait.delay_us(200);
            let held = r.approve.is_low();
            r.approve(true);
            Wait.delay_us(200);
            let high = r.approve.is_high();
            r.approve(false);
            match (held, high) {
                (true, true) => Pass,
                (false, _) => Fail("the APPROVE lights' wire isn't held low: check R117"),
                (_, false) => Fail("the APPROVE lights' wire is stuck low"),
            }
        });
        self.step(Test::Screen, |r, _| {
            let o = r.screen_on();
            if o == Pass {
                r.draw(&panel::lines(panel::LOOK_WORDS), false)
            } else {
                o
            }
        });
        self.steps(u32::MAX);
        self.verdict();
        self.asked = Ask::Nothing;
        self.wipe = false;
    }

    /// The operator's steps among `which`, from what the guide has seen.
    fn steps(&mut self, which: u32) {
        let wait = |t| match t {
            Test::LightsSeen => "look at the lights and the screen, then press APPROVE",
            Test::Keys => "press all 20 keys and APPROVE, or fit the test plug",
            Test::Switches => "turn DIP switches 5 to 8 on and off, and leave only 6 on",
            Test::CaseSwitch => "open and close the case switch",
            Test::ResetButton => "press RESET",
            Test::SerialUsb => "nothing has come in from the PC yet",
            Test::PcUsb => "no computer has used it at high speed yet",
            _ => "unplug both USB cables for 10 seconds, then plug in again",
        };
        use Test::*;
        for t in [LightsSeen, Keys, Switches, CaseSwitch, ResetButton, SerialUsb, PcUsb, CoinCell] {
            if which & t.bit() == 0 {
                continue;
            }
            let mut n = Note::default();
            let seen = self.guide.done & t.bit() != 0;
            let o = match t {
                LightsSeen if self.guide.bad & t.bit() != 0 => Fail("the operator said no"),
                // Wires that are stuck or joined show without a key pressed.
                Keys if !seen => match keys::test(&mut self.keys) {
                    Pass => {
                        self.guide.done |= t.bit();
                        self.keep();
                        Pass
                    }
                    o => o,
                },
                PcUsb => {
                    let (bytes, set_up, fast) = usb::seen();
                    n.num(bytes as i32).txt(" bytes sent back");
                    match (seen, set_up, fast) {
                        (true, _, _) => Pass,
                        (_, true, false) => Fail("runs at full speed only"),
                        _ => Skip(wait(t)),
                    }
                }
                CoinCell if self.cell == Cell::Lost => Fail("memory or clock lost while unplugged: check the cell"),
                CoinCell if !seen && self.cell == Cell::Short => Skip("unplugged too short: it takes 10 seconds"),
                _ if seen => Pass,
                _ => Skip(wait(t)),
            };
            self.found(t, o, n);
        }
    }

    // ─── Single tests ────────────────────────────────────────────────────────

    fn backup_lock(&mut self, n: &mut Note) -> Outcome {
        for t in [Test::BackupA, Test::BackupB] {
            if self.results.get(t) != Pass {
                return Skip("needs both backup chips");
            }
        }
        if self.lock.is_low() {
            return Skip(LOCK_ON);
        }
        let (seed, w) = (self.seed, &mut self.lock);
        for (s, bad) in [(&mut self.a, "A"), (&mut self.b, "B")] {
            if let Err(e) = memory::lock(s, seed, |low| pull(w, low)) {
                n.txt("backup ").txt(bad);
                return Fail(e);
            }
        }
        Pass
    }

    fn signer(&mut self, n: &mut Note) -> Outcome {
        // R92 has to win against the main chip's weak pull-up, whether the
        // W72 has power or not.
        self.w72.strap.set_as_input(Pull::Up);
        Wait.delay_us(200);
        let high = self.w72.strap.is_high();
        self.w72.strap.set_as_analog();
        if high {
            return Fail("its loader wire isn't held low: check R92 and the pads JP6");
        }
        let (o, v) = w72::test(&mut W72 { pins: &mut self.w72, spi: None });
        if let Some(v) = v {
            n.txt("loader ").num(v[0].into()).txt(".").num(v[1].into()).txt(".").num(v[2].into());
        }
        o
    }

    fn supply(&mut self, n: &mut Note) -> Outcome {
        let mut v = self.adc.enable_vrefint();
        block_for(Duration::from_millis(1));
        self.adc.blocking_read(&mut v, SampleTime::CYCLES640_5);
        let got = self.adc.blocking_read(&mut v, SampleTime::CYCLES640_5);
        // SAFETY: ST's calibration word.
        let cal = unsafe { (0x08FF_F810 as *const u16).read_volatile() };
        match supply_mv(got, cal) {
            None => Skip("ST's calibration number is missing"),
            Some(mv) => {
                n.num(mv as i32).txt(" mV");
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
        const HALF: u32 = 200_000_000;
        n.num(took.wrapping_sub(HALF) as i32 / (HALF / 1_000_000) as i32).txt(" ppm apart");
        if within_ppm(took, HALF, 200) {
            Pass
        } else {
            Fail("the two crystals disagree")
        }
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

    fn screen_on(&mut self) -> Outcome {
        self.shown.0 = None;
        self.screen_at = None;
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
        if self.screen.blocking_write(at, &ON).is_err() {
            return Fail("the screen stops answering");
        }
        self.screen_at = Some(at);
        Pass
    }

    /// Four lines of text, or all white.  Only sends what changes.
    fn draw(&mut self, l: &Lines, white: bool) -> Outcome {
        let Some(at) = self.screen_at else {
            return Skip("no screen plugged in");
        };
        if self.shown.0 == Some((*l, white)) {
            return Pass;
        }
        let mut ok = true;
        for page in 0..8u8 {
            // The SH1106 has 132 columns and shows 2 to 129.
            ok &= self.screen.blocking_write(at, &[0x00, 0xB0 | page, 0x00, 0x10]).is_ok();
            let mut b = [if white { 0xFF } else { 0 }; 133];
            b[0] = 0x40;
            if !white {
                b[3..131].copy_from_slice(&font::line(&l[page as usize / 2])[page as usize % 2]);
            }
            ok &= self.screen.blocking_write(at, &b).is_ok();
        }
        ok &= self.screen.blocking_write(at, &[0x00, 0xA6, 0xAF]).is_ok();
        if !ok {
            self.screen_at = None;
            return Fail("the screen stops answering");
        }
        self.shown.0 = Some((*l, white));
        Pass
    }
}

const LOCK_ON: &str = "DIP switch 8, the backup lock, is on: turn it off";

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
            cortex_m::peripheral::DWT::unlock();
            p.DWT.enable_cycle_counter();
        }
    }
    cortex_m::peripheral::DWT::cycle_count()
}

/// The core on its switching supply, which needs the coil L2.  A board with
/// no coil never gets this far, and stays dark.
fn switcher() -> Step {
    let v = pac::PWR.csr2().read();
    if !v.sden() || v.ldoen() || v.bypass() {
        return Err("the core runs from the wrong supply");
    }
    if !pac::PWR.sr1().read().actvosrdy() {
        return Err("the core supply isn't steady: check L2");
    }
    Ok(())
}

/// All memory but the program's own 64 KB: each word gets a value that
/// belongs to its address, then the opposite.  In steps of 8 bytes, as the
/// chip checks the large block that wide.
fn ram(n: &mut Note) -> Step {
    let split = pac::FLASH.obw2sr().read();
    if split.itcm_axi_share() != 0 || split.dtcm_axi_share() != 0 {
        return Err("the chip's option bytes split its memory in another way");
    }
    const BLOCKS: [(usize, usize); 4] = [
        // Next to the processor, for code.  Its first 8 bytes are at address
        // 0, which the compiler can't use.
        (0x0000_0008, 64 * 1024 - 8),
        (0x2400_0000, 456 * 1024),
        (0x3000_0000, 32 * 1024),
        (0x3880_0000, 4 * 1024),
    ];
    let mix = |a: usize| {
        let w = (a as u32).wrapping_mul(0x9E37_79B1).rotate_left(7);
        u64::from(w) << 32 | u64::from(!w.rotate_left(13))
    };
    let mut total = 0;
    for (from, len) in BLOCKS {
        for flip in [0, u64::MAX] {
            // SAFETY: the linker keeps the program out of these (build.rs).
            for a in (from..from + len).step_by(8) {
                unsafe { (a as *mut u64).write_volatile(mix(a) ^ flip) };
            }
            cortex_m::asm::dsb();
            for a in (from..from + len).step_by(8) {
                if unsafe { (a as *const u64).read_volatile() } != mix(a) ^ flip {
                    n.txt("at ").hex(a as u32, 8);
                    return Err("read back wrong data");
                }
            }
        }
        total += len;
    }
    n.num(total.div_ceil(1024) as i32).txt(" KB");
    Ok(())
}
