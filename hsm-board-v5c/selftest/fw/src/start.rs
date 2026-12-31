//! Clocks, and what has to outlive a restart.
//!
//! A broken crystal must give a report, not a dead board.  So both crystals
//! are tried with a time limit before anything depends on them.

use embassy_stm32::pac::{self, rcc::vals::Rtcsel, PWR, RCC, TAMP};
use embassy_stm32::rcc::*;
use embassy_stm32::time::Hertz;
use embassy_stm32::Peripherals;

pub struct Start {
    pub p: Peripherals,
    /// The 16 MHz crystal runs.
    pub hse: bool,
    /// The 32.768 kHz crystal runs.
    pub lse: bool,
    pub cell: Cell,
}

/// What this start says about the coin cell.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Cell {
    /// Memory and clock lived through a power cut, now or at an earlier start.
    Kept,
    /// The power was off since they were set, and they are gone.
    Lost,
    Unknown,
}

// Backup registers: they survive a restart, and a power cut on the coin cell.
const MARK: usize = 16;
const RUNNING: usize = 17;
const HUNG: usize = 18;
const KEPT: usize = 19;
const MAGIC: u32 = 0x4C52_4743;

fn get(i: usize) -> u32 {
    TAMP.bkpr(i).read().bkp()
}
fn set(i: usize, v: u32) {
    TAMP.bkpr(i).write(|w| w.set_bkp(v));
}

/// Note which test starts, so a hang can be pinned on it.
pub fn running(id: u32) {
    set(RUNNING, id + 1);
}
pub fn done() {
    set(RUNNING, 0);
}
pub fn hung(id: u32) -> bool {
    get(HUNG) >> id & 1 == 1
}
pub fn forget_hangs() {
    set(HUNG, 0);
}

/// The last but one page of the main chip's flash says that the backup
/// registers were set once; it survives everything but loading a program
/// with a full erase.
pub const NOTE: u32 = 0x40_0000 - 0x4000;
fn noted() -> bool {
    // SAFETY: inside the chip's own 4 MB flash.
    unsafe { core::ptr::read_volatile((0x0800_0000 + NOTE) as *const u32) == MAGIC }
}
pub fn note() -> [u8; 16] {
    let mut b = [0; 16];
    b[..4].copy_from_slice(&MAGIC.to_le_bytes());
    b
}
pub fn needs_note() -> bool {
    !noted()
}

/// About `ms` at the 4 MHz the chip starts with.
fn wait(ms: u32, mut ready: impl FnMut() -> bool) -> bool {
    for _ in 0..ms * 10 {
        if ready() {
            return true;
        }
        cortex_m::asm::delay(400);
    }
    ready()
}

pub fn up() -> Start {
    RCC.ahb3enr().modify(|w| w.set_pwren(true));
    RCC.apb3enr().modify(|w| w.set_rtcapben(true));
    let _ = RCC.apb3enr().read();
    PWR.dbpcr().modify(|w| w.set_dbp(true));

    let power_cut = RCC.csr().read().borrstf();
    RCC.csr().modify(|w| w.set_rmvf(true));

    RCC.cr().modify(|w| w.set_hseon(true));
    let hse = wait(100, || RCC.cr().read().hserdy());
    if !hse {
        RCC.cr().modify(|w| w.set_hseon(false));
    }

    // The same settings embassy wants, or it would clear the backup domain.
    let ls = LsConfig::default_lse();
    RCC.bdcr().modify(|w| {
        if !w.lseon() {
            w.set_lsedrv(LseDrive::MediumHigh.into());
            w.set_lseon(true);
        }
    });
    let lse = wait(3000, || RCC.bdcr().read().lserdy());
    if lse && RCC.bdcr().read().rtcsel() == Rtcsel::DISABLE {
        RCC.bdcr().modify(|w| {
            w.set_rtcsel(Rtcsel::LSE);
            w.set_rtcen(true);
        });
    }

    let mut c = embassy_stm32::Config::default();
    if hse {
        c.rcc.hse = Some(Hse {
            freq: Hertz(16_000_000),
            mode: HseMode::Oscillator,
        });
    } else {
        c.rcc.hsi = true;
    }
    // 16 / 2 x 60 = 480 MHz: /3 = 160 for the core, /15 = 32 for USB.
    c.rcc.pll1 = Some(Pll {
        source: if hse { PllSource::HSE } else { PllSource::HSI },
        prediv: PllPreDiv::DIV2,
        mul: PllMul::MUL60,
        divr: Some(PllDiv::DIV3),
        divq: Some(PllDiv::DIV10),
        divp: Some(PllDiv::DIV15),
    });
    c.rcc.mux.otghssel = mux::Otghssel::PLL1_P;
    c.rcc.hsi48 = Some(Hsi48Config::default());
    c.rcc.voltage_range = VoltageScale::RANGE1;
    c.rcc.sys = Sysclk::PLL1_R;
    c.rcc.ls = if lse { ls } else { LsConfig::default_lsi() };
    // Off by default, and it has to be: pins PB14 and PB15 are in use.
    c.enable_ucpd1_dead_battery = false;
    let p = embassy_stm32::init(c);

    // embassy may have closed it again.
    PWR.dbpcr().modify(|w| w.set_dbp(true));
    RCC.apb3enr().modify(|w| w.set_rtcapben(true));

    let marked = get(MARK) == MAGIC;
    if power_cut {
        // An unplugged board didn't hang.
        set(RUNNING, 0);
        set(HUNG, 0);
        set(KEPT, (marked && lse) as u32);
    }
    let cell = match () {
        _ if marked && get(KEPT) == 1 => Cell::Kept,
        _ if !marked && power_cut && noted() => Cell::Lost,
        _ => Cell::Unknown,
    };
    set(MARK, MAGIC);
    let was = get(RUNNING);
    if (1..=32).contains(&was) {
        set(HUNG, get(HUNG) | 1 << (was - 1));
    }
    set(RUNNING, 0);

    // Memory blocks 2, 3 and 5, for the memory test.
    pac::RCC.ahb2enr1().modify(|w| {
        w.set_sram2en(true);
        w.set_sram3en(true);
    });
    pac::RCC.ahb2enr2().modify(|w| w.set_sram5en(true));
    Start { p, hse, lse, cell }
}
