//! The optional screen and NEXT button of board version 4 (feature `wallet`).
//!
//! | Signal | GPIO | |
//! |--------|------|-|
//! | backlight | 2 | low is on (P-channel transistor, off at reset) |
//! | reset | 3 | active low |
//! | data/command | 8 | |
//! | chip select | 9 | active low |
//! | clock, data | 10, 11 | PIO0: SPI1 belongs to storage copy A and the W72 |
//! | NEXT | 19 | to ground, with the chip's pull-up |
//!
//! Panel: ER-TFT1.14-2, ST7789, 240 x 135.  It can't be read back.  **Not
//! tried on a real panel**: the picture's offset and direction ([`FLIP`]) are
//! from other 1.14 inch ST7789 modules.

use embassy_rp::{
    gpio::{Input, Level, Output, Pull},
    peripherals::{PIN_10, PIN_11, PIN_19, PIN_2, PIN_3, PIN_8, PIN_9, PIO0},
    pio::{Common, Config, Direction, ShiftDirection, StateMachine},
    Peri,
};
use embassy_time::Timer;

/// Turn the picture by 180 degrees.
const FLIP: bool = false;
/// Row/column exchange with one mirror each, and where the 240 x 135 window
/// is in the controller's 320 x 240 memory: `(MADCTL, column, row)`.
const VIEW: (u8, u16, u16) = if FLIP { (0xA0, 40, 52) } else { (0x60, 40, 53) };

/// 15 MHz, the ST7789's limit for writing: two PIO cycles a bit at 150 MHz.
const PIO_DIVIDER: u16 = 5;

const SWRESET: u8 = 0x01;
const SLPIN: u8 = 0x10;
const SLPOUT: u8 = 0x11;
const NORON: u8 = 0x13;
const INVON: u8 = 0x21;
const DISPOFF: u8 = 0x28;
const DISPON: u8 = 0x29;
const CASET: u8 = 0x2A;
const RASET: u8 = 0x2B;
const RAMWR: u8 = 0x2C;
const MADCTL: u8 = 0x36;
const COLMOD: u8 = 0x3A;

pub struct ScreenPins {
    pub backlight: Peri<'static, PIN_2>,
    pub reset: Peri<'static, PIN_3>,
    pub dc: Peri<'static, PIN_8>,
    pub cs: Peri<'static, PIN_9>,
    pub clock: Peri<'static, PIN_10>,
    pub data: Peri<'static, PIN_11>,
    pub next: Peri<'static, PIN_19>,
}

pub struct V4Screen {
    sm: StateMachine<'static, PIO0, 0>,
    dc: Output<'static>,
    cs: Output<'static>,
    reset: Output<'static>,
    /// High is off.
    backlight: Output<'static>,
}

impl V4Screen {
    /// Set up the pins, dark.  Call before core 1 starts: it reads NEXT.
    pub fn new(
        common: &mut Common<'static, PIO0>,
        mut sm: StateMachine<'static, PIO0, 0>,
        pins: ScreenPins,
    ) -> Self {
        let backlight = Output::new(pins.backlight, Level::High);
        // Dropping it would switch the pin off.
        core::mem::forget(Input::new(pins.next, Pull::Up));

        // Data changes while the clock is low; the panel reads at its rise.
        let program = embassy_rp::pio::program::pio_asm!(
            ".side_set 1",
            ".wrap_target",
            "out pins, 1 side 0",
            "nop side 1",
            ".wrap",
        );
        let program = common.load_program(&program.program);
        let clock = common.make_pio_pin(pins.clock);
        let data = common.make_pio_pin(pins.data);
        let mut c = Config::default();
        c.use_program(&program, &[&clock]);
        c.set_out_pins(&[&data]);
        c.shift_out.auto_fill = true;
        c.shift_out.direction = ShiftDirection::Left;
        c.shift_out.threshold = 8;
        c.clock_divider = PIO_DIVIDER.into();
        sm.set_config(&c);
        sm.set_pins(Level::Low, &[&clock, &data]);
        sm.set_pin_dirs(Direction::Out, &[&clock, &data]);
        sm.set_enable(true);
        Self {
            sm,
            dc: Output::new(pins.dc, Level::Low),
            cs: Output::new(pins.cs, Level::High),
            reset: Output::new(pins.reset, Level::Low),
            backlight,
        }
    }

    /// Send, and wait until the last bit is out.  The state machine runs on
    /// its own, so the loops end.
    fn send(&mut self, bytes: &[u8]) {
        for b in bytes {
            while !self.sm.tx().try_push(u32::from(*b) << 24) {}
        }
        while !self.sm.tx().empty() {}
        // At most the last byte is still going out, for 0.6 us.  The
        // "stalled" flag is no use here: when the state machine is waiting
        // already, an emulated chip (rp2350sim) doesn't set it again.
        embassy_time::block_for(embassy_time::Duration::from_micros(2));
    }

    fn command(&mut self, command: u8, data: &[u8]) {
        self.cs.set_low();
        self.dc.set_low();
        self.send(&[command]);
        self.dc.set_high();
        self.send(data);
        self.cs.set_high();
    }

    fn window(&mut self, x: u16, y: u16, w: u16, h: u16) {
        for (command, from, len) in [(CASET, x, w), (RASET, y, h)] {
            let [a, b] = from.to_be_bytes();
            let [c, d] = (from + len - 1).to_be_bytes();
            self.command(command, &[a, b, c, d]);
        }
    }

    /// Start the panel, black, with the backlight still off.
    pub async fn init(&mut self) {
        self.reset.set_low();
        Timer::after_millis(10).await;
        self.reset.set_high();
        Timer::after_millis(150).await;
        self.command(SWRESET, &[]);
        Timer::after_millis(150).await;
        self.command(SLPOUT, &[]);
        Timer::after_millis(150).await;
        self.command(COLMOD, &[0x33]); // 12 bits a pixel
        self.command(MADCTL, &[VIEW.0]);
        // Memory next to the window can show at the edge.
        let black = [0u8; 320 * 3 / 2];
        for row in 0..240 {
            self.window(0, row, 320, 1);
            self.command(RAMWR, &black);
            embassy_futures::yield_now().await;
        }
        self.command(INVON, &[]);
        self.command(NORON, &[]);
        self.command(DISPON, &[]);
        Timer::after_millis(10).await;
    }
}

impl crate::display::Panel for V4Screen {
    /// 3 ms for 16 rows; USB can wait that long.
    async fn write_rows(&mut self, y0: u16, rows: u16, data: &[u8]) {
        self.window(VIEW.1, VIEW.2 + y0, 240, rows);
        self.command(RAMWR, data);
        embassy_futures::yield_now().await;
    }
    async fn sleep(&mut self) {
        self.backlight.set_high();
        self.command(DISPOFF, &[]);
        self.command(SLPIN, &[]);
        Timer::after_millis(5).await;
    }
    async fn wake(&mut self) {
        self.command(SLPOUT, &[]);
        Timer::after_millis(120).await;
        self.command(DISPON, &[]);
    }
    async fn backlight_on(&mut self) {
        self.backlight.set_low();
    }
}
