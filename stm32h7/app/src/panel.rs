//! The front panel: keys, screen, switches and lights.
//!
//! | What | Balls |
//! | --- | --- |
//! | Lights beside both APPROVE buttons, on when high | PA12 |
//! | APPROVE, to ground | PB1 (read in `board`) |
//! | Keys | rows PA1, PA2, PA3, PB0; columns PC0, PC1, PA0 |
//! | Switch 6, W72 power; 7, PIN for the W72; 8, backup lock | PB8, PB4, PB9, low when on |
//! | Screen, debug light chip TCA9555 | I2C1: PB6 clock, PB7 data |
//!
//! DIP switch 5 (ZEROISE ARM) is a key place that no key can reach: column
//! 3 to row 4, through a diode of its own.

use embassy_stm32::gpio::{AnyPin, Flex, Input, Level, Output, Pull, Speed};
use embassy_stm32::i2c::{self, I2c};
use embassy_stm32::mode::Blocking;
use embassy_stm32::time::Hertz;
use embassy_stm32::{peripherals, Peri};
use embassy_time::{block_for, Duration, Instant};
use pico2hsm_firmware::port::keypad::{self, Matrix};
use pico2hsm_firmware::port::marker;
use pico2hsm_firmware::port::panel::{self, Panel, Switches};
use pico2hsm_firmware::port::screen::{self, Lines};
use static_cell::StaticCell;

pub struct Pins {
    pub approve_lights: Peri<'static, peripherals::PA12>,
    pub rows: [Peri<'static, AnyPin>; 4],
    pub columns: [Peri<'static, AnyPin>; 3],
    pub w72_switch: Peri<'static, peripherals::PB8>,
    pub pin_switch: Peri<'static, peripherals::PB4>,
    pub lock_switch: Peri<'static, peripherals::PB9>,
    pub i2c: Peri<'static, peripherals::I2C1>,
    pub scl: Peri<'static, peripherals::PB6>,
    pub sda: Peri<'static, peripherals::PB7>,
}

struct Front {
    rows: [Flex<'static>; 4],
    columns: [Flex<'static>; 3],
    i2c: I2c<'static, Blocking, i2c::Master>,
    /// What is wrong, for the debug lights.
    errors: u8,
    /// The lights beside both APPROVE buttons, on when high.
    approve: Output<'static>,
    /// DIP switches 6 to 8, on when low.
    w72: Input<'static>,
    pin: Input<'static>,
    lock: Input<'static>,
    /// The light chip took these debug lights, at that time.
    light: Option<(u8, Instant)>,
    shown: Option<Lines>,
    /// Don't ask a screen that isn't there before this.
    next_try: Instant,
}

const EXPANDER: u8 = 0x20;
const SCREENS: [u8; 2] = [0x3C, 0x3D];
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
        // Straight to the main chip, so they can always be read.
        Some(Switches {
            w72_on: self.w72.is_low(),
            pin_to_w72: self.pin.is_low(),
            backup_lock: self.lock.is_low(),
        })
    }

    fn approve_light(&mut self, on: bool) -> bool {
        self.approve
            .set_level(if on { Level::High } else { Level::Low });
        // The debug lights go along.  Told again every second, in case the
        // light chip lost them; without it only they are missing.
        if self.light.is_none_or(|(errors, at)| {
            errors != self.errors || at.elapsed() >= Duration::from_secs(1)
        }) {
            // SAFETY: the running image's header, page-aligned.
            let debug = !unsafe { marker::stamp(self.errors, crate::board::image().as_ptr()) };
            // The level first, then the direction; the second port, with a
            // grounded leg, stays an input.
            let _ = self.registers(2, [debug, 0xFF]) && self.registers(6, [0, 0xFF]);
            self.light = Some((self.errors, Instant::now()));
        }
        true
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

pub fn init(p: Pins) {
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
        approve: Output::new(p.approve_lights, Level::Low, Speed::Low),
        // 6 and 8 have pull-ups on the board, 7 has none.
        w72: Input::new(p.w72_switch, Pull::None),
        pin: Input::new(p.pin_switch, Pull::Up),
        lock: Input::new(p.lock_switch, Pull::None),
        light: None,
        shown: None,
        next_try: Instant::MIN,
    });
    // The light chip isn't reset with this one.
    front.approve_light(false);
    panel::install(front);
}
