//! What "Large" rev C has and version 5 hasn't (hsm-board-v5c/README.md in
//! the project's files).
//!
//! | What | Legs |
//! | --- | --- |
//! | One light, two colours | PA15: low is green, high red, let go off |
//! | Screen, light chip TCA9555 | I2C1: PB6 clock, PB7 data |
//! | Keys | rows PA8, PC7, PC8, PB15; columns PA0, PA1, PB8 |
//! | 64 MB flash | OCTOSPI1: PA3 clock, PA2 select, data PB1, PB0, PA7, PA6 |
//! | W72 (not driven here) | PA4, PA5, PB2, PB4, PB5, PC9 |
//!
//! DIP switch 5 (ZEROISE ARM) is a key place that no key can reach: column
//! 3 to row 4, through a diode of its own.  Switches 6 and 8 and the
//! APPROVE lights are on the light chip.

use crate::board::LIGHTS;
use core::sync::atomic::Ordering::SeqCst;
use embassy_stm32::gpio::{AnyPin, Flex, Pull, Speed};
use embassy_stm32::i2c::{self, I2c};
use embassy_stm32::mode::Blocking;
use embassy_stm32::ospi::{self, AddressSize, DummyCycles, Ospi, OspiWidth, TransferConfig};
use embassy_stm32::time::Hertz;
use embassy_stm32::{pac, peripherals, Peri};
use embassy_time::{block_for, Duration, Instant};
use pico2hsm_firmware::port::keypad::{self, Matrix};
use pico2hsm_firmware::port::panel::{self, Panel, Switches};
use pico2hsm_firmware::port::screen::{self, Lines};
use pico2hsm_firmware::port::zeroise::Bulk;
use pico2hsm_firmware::port::{flash::PAGE, marker};
use pico2hsm_u5boot::map;
use static_cell::StaticCell;

pub struct Pins {
    pub light: Peri<'static, peripherals::PA15>,
    pub w72_out: Peri<'static, peripherals::PB4>,
    pub rows: [Peri<'static, AnyPin>; 4],
    pub columns: [Peri<'static, AnyPin>; 3],
    pub i2c: Peri<'static, peripherals::I2C1>,
    pub scl: Peri<'static, peripherals::PB6>,
    pub sda: Peri<'static, peripherals::PB7>,
    pub ospi: Peri<'static, peripherals::OCTOSPI1>,
    pub clk: Peri<'static, peripherals::PA3>,
    pub d: (
        Peri<'static, peripherals::PB1>,
        Peri<'static, peripherals::PB0>,
        Peri<'static, peripherals::PA7>,
        Peri<'static, peripherals::PA6>,
    ),
    pub nss: Peri<'static, peripherals::PA2>,
}

// ─── The light ───────────────────────────────────────────────────────────────

/// Red wins.  Inside a critical section.
pub fn drive_lights() {
    use pac::gpio::vals::Moder;
    const PIN: usize = 15;
    let [green, red] = [0, 1].map(|i| LIGHTS[i].load(SeqCst));
    pac::GPIOA.bsrr().write(|w| {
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
    pac::GPIOA.moder().modify(|w| w.set_moder(PIN, mode));
}

// ─── The front panel ─────────────────────────────────────────────────────────

/// Drives nothing on the W72's wires: its power may be off (switch 6), and
/// a wire held high would feed it.
struct Front {
    rows: [Flex<'static>; 4],
    columns: [Flex<'static>; 3],
    i2c: I2c<'static, Blocking, i2c::Master>,
    /// What is wrong, for the debug lights.
    errors: u8,
    /// The light chip took this APPROVE light and debug lights, at that time.
    light: Option<(bool, u8, Instant)>,
    shown: Option<Lines>,
    /// Don't ask a screen that isn't there before this.
    next_try: Instant,
}

const EXPANDER: u8 = 0x20;
const SCREENS: [u8; 2] = [0x3C, 0x3D];
/// Light chip, second port: the only leg of it that is an output.  All of
/// the first port are: the debug lights.
const APPROVE: u8 = 0x10;

impl Front {
    fn registers(&mut self, first: u8, v: [u8; 2]) -> bool {
        self.i2c
            .blocking_write(EXPANDER, &[first, v[0], v[1]])
            .is_ok()
    }
}

/// Hold a key wire low, or let it go.
fn hold(wire: &mut Flex<'static>, low: bool) {
    if low {
        wire.set_low();
        wire.set_as_output(Speed::Low);
    } else {
        wire.set_as_input(Pull::Up);
    }
    block_for(Duration::from_micros(50));
}

impl Matrix for Front {
    fn row(&mut self, row: usize, low: bool) {
        hold(&mut self.rows[row], low);
    }
    fn column(&mut self, column: usize, low: bool) {
        hold(&mut self.columns[column], low);
    }
    fn row_is_low(&mut self, row: usize) -> bool {
        self.rows[row].is_low()
    }
    fn column_is_low(&mut self, column: usize) -> bool {
        self.columns[column].is_low()
    }
}

impl Panel for Front {
    fn armed(&mut self) -> bool {
        const ROW: usize = 3;
        const COLUMN: usize = 2;
        // With every wire let go the column is high; if not, it is shorted.
        if self.columns[COLUMN].is_low() {
            return false;
        }
        self.row(ROW, true);
        let on = self.column_is_low(COLUMN);
        self.row(ROW, false);
        on
    }

    fn switches(&mut self) -> Option<Switches> {
        let mut v = [0u8; 2];
        self.i2c.blocking_write_read(EXPANDER, &[0], &mut v).ok()?;
        // Its last leg is grounded on rev C.
        (v[1] & 0x80 == 0).then_some(Switches {
            w72_on: v[1] & 1 == 0,
            backup_lock: v[1] & 4 == 0,
            pin_to_w72: false,
        })
    }

    fn approve_light(&mut self, on: bool) -> bool {
        // Told again every second, in case the chip lost it.
        if self.light.is_some_and(|(is, errors, at)| {
            is == on && errors == self.errors && at.elapsed() < Duration::from_secs(1)
        }) {
            return true;
        }
        // The level first, then the direction.  The debug lights are
        // on when low.
        let image = (hw_u5::flash::BASE + map::IMAGE * PAGE) as *const u8;
        // SAFETY: the installed image's header, in flash and page-aligned.
        let debug = !unsafe { marker::stamp(self.errors, image) };
        let level = if on { 0xFF } else { !APPROVE };
        let ok = self.registers(2, [debug, level]) && self.registers(6, [0, !APPROVE]);
        self.light = ok.then(|| (on, self.errors, Instant::now()));
        ok
    }

    fn errors(&mut self, errors: u8) {
        // Goes out with the APPROVE light, which is told again all the time.
        self.errors = errors;
    }

    fn show(&mut self, lines: &Lines) {
        if self.shown.as_ref() == Some(lines) || Instant::now() < self.next_try {
            return;
        }
        let ok = SCREENS
            .into_iter()
            .any(|at| screen::draw(lines, |b| self.i2c.blocking_write(at, b).is_ok()));
        self.shown = ok.then(|| lines.clone());
        if !ok {
            self.next_try = Instant::now() + Duration::from_secs(2);
        }
    }

    fn update(&mut self, lines: &Lines) {
        // Which of the two addresses answers is not known here; the other
        // costs only its first byte.
        if let Some(old) = self.shown.take() {
            let i2c = &mut self.i2c;
            let ok = SCREENS
                .into_iter()
                .any(|at| screen::redraw(&old, lines, |b| i2c.blocking_write(at, b).is_ok()));
            self.shown = ok.then(|| lines.clone());
        }
        // Everything, if that didn't work.
        self.show(lines);
    }

    fn keys(&mut self) -> Option<u32> {
        Some(keypad::scan(self))
    }
}

// ─── The 64 MB flash ─────────────────────────────────────────────────────────

/// Winbond W25Q512JV (or the 32 MB one).  Nothing is stored on it yet; this
/// is only for the wipe.
struct Big(Ospi<'static, peripherals::OCTOSPI1, Blocking>);

impl Big {
    fn plain(op: u8) -> TransferConfig {
        TransferConfig {
            iwidth: OspiWidth::SING,
            instruction: Some(op.into()),
            ..Default::default()
        }
    }
    fn command(&mut self, op: u8) -> bool {
        self.0.blocking_command(&Self::plain(op)).is_ok()
    }
    fn answer(&mut self, op: u8, buf: &mut [u8]) -> bool {
        let t = TransferConfig {
            dwidth: OspiWidth::SING,
            ..Self::plain(op)
        };
        self.0.blocking_read(buf, t).is_ok()
    }
}

impl Bulk for Big {
    fn probe(&mut self) -> Option<u32> {
        let mut id = [0u8; 3];
        if !self.answer(0x9F, &mut id) {
            return None;
        }
        match id {
            [0xEF, 0x40 | 0x70, 0x20] => Some(64 << 20),
            [0xEF, 0x40 | 0x70, 0x19] => Some(32 << 20),
            _ => None,
        }
    }
    fn read(&mut self, at: u32, buf: &mut [u8]) -> bool {
        let t = TransferConfig {
            adwidth: OspiWidth::SING,
            address: Some(at),
            adsize: AddressSize::_32bit,
            dwidth: OspiWidth::QUAD,
            dummy: DummyCycles::_8,
            ..Self::plain(0x6C)
        };
        self.0.blocking_read(buf, t).is_ok()
    }
    fn erase(&mut self) -> bool {
        self.command(0x06) && self.command(0xC7)
    }
    fn busy(&mut self) -> bool {
        let mut s = [0u8];
        self.answer(0x05, &mut s) && s[0] & 1 != 0
    }
    fn sleep_ms(&mut self, ms: u32) {
        block_for(Duration::from_millis(ms.into()));
    }
}

// ─── Start-up ────────────────────────────────────────────────────────────────

pub fn init(p: Pins) -> &'static mut (dyn Bulk + Send) {
    // Both have a pull-up from the debug port after a reset.
    let mut light = Flex::new(p.light);
    light.set_low();
    light.set_as_analog();
    core::mem::forget(light);
    let mut w72_out = Flex::new(p.w72_out);
    w72_out.set_as_analog();
    core::mem::forget(w72_out);

    let key = |p| {
        let mut f = Flex::new(p);
        f.set_as_input(Pull::Up);
        f
    };
    let mut c = i2c::Config::default();
    c.frequency = Hertz(100_000);
    // Nothing plugged in must not hold anything up.
    c.timeout = Duration::from_millis(50);
    static FRONT: StaticCell<Front> = StaticCell::new();
    let front = FRONT.init(Front {
        rows: p.rows.map(key),
        columns: p.columns.map(key),
        i2c: I2c::new_blocking(p.i2c, p.scl, p.sda, c),
        errors: 0,
        light: None,
        shown: None,
        next_try: Instant::MIN,
    });
    // The light chip isn't reset with this one.
    front.approve_light(false);
    panel::install(front);

    let mut o = ospi::Config::default();
    o.memory_type = ospi::MemoryType::Standard;
    o.device_size = ospi::MemorySize::_64MiB;
    o.chip_select_high_time = ospi::ChipSelectHighTime::_4Cycle;
    o.clock_prescaler = 3; // 160 / 4 = 40 MHz
    o.sample_shifting = true;
    static BIG: StaticCell<Big> = StaticCell::new();
    BIG.init(Big(Ospi::new_blocking_quadspi(
        p.ospi, p.clk, p.d.0, p.d.1, p.d.2, p.d.3, p.nss, o,
    )))
}
