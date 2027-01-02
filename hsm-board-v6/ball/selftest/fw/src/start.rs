//! Clocks, and what has to outlive a restart.
//!
//! A broken crystal must give a report, not a dead board.  So both crystals
//! are tried with a time limit before anything depends on them.

use embassy_stm32::pac::{self, rcc::vals::Rtcsel, PWR, RCC};
use embassy_stm32::rcc::*;
use embassy_stm32::time::Hertz;
use embassy_stm32::Peripherals;
use selftest_core::LEGS;

pub struct Start {
    pub p: Peripherals,
    /// This is the other kind of board than the program was built for.
    pub other: bool,
    /// The 24 MHz crystal runs.
    pub hse: bool,
    /// The 32.768 kHz crystal runs.
    pub lse: bool,
    pub cell: Cell,
    /// Somebody pressed RESET: nothing else started the chip over.
    pub button: bool,
}

/// What this start says about the coin cell.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Cell {
    /// Memory and clock lived through a power cut of at least 5 seconds.
    Kept,
    /// The power was off since they were set, and they are gone.
    Lost,
    /// Kept, but for too short a time to prove anything.
    Short,
    Unknown,
}

// Backup registers: they survive a restart, and a power cut on the coin cell.
#[derive(Clone, Copy)]
pub enum Keep {
    Mark = 16,
    Running,
    Hung,
    /// The clock's second of the day, written all the time.
    Alive,
    /// The operator's steps, as bits of `selftest_core::list::Test`.
    Done,
    Bad,
}
use Keep::*;
const MAGIC: u32 = 0x4853_4D36;

/// The register list in use has no TAMP block for this chip.  Its base and
/// the backup registers behind it are from ST's header stm32h7s3xx.h.
const BACKUP: usize = 0x5800_4400 + 0x100;
pub fn get(i: Keep) -> u32 {
    // SAFETY: a register of this chip that nothing else uses.
    unsafe { ((BACKUP + 4 * i as usize) as *const u32).read_volatile() }
}
pub fn set(i: Keep, v: u32) {
    // SAFETY: as above.
    unsafe { ((BACKUP + 4 * i as usize) as *mut u32).write_volatile(v) }
}

/// Note which test starts, so a hang can be pinned on it.
pub fn running(id: u32) {
    set(Running, id + 1);
}
pub fn done() {
    set(Running, 0);
}
pub fn hung(id: u32) -> bool {
    get(Hung) >> id & 1 == 1
}
pub fn forget_hangs() {
    set(Hung, 0);
}

/// Is this the chip with 100 legs?  `None`: neither board's chip, or ST left
/// no note of it.
fn package() -> Option<bool> {
    // SAFETY: ST's package number, as its LL_GetPackageType reads it.
    match unsafe { (0x08FF_F80C as *const u32).read_volatile() } >> 16 & 15 {
        2 => Some(true),
        12 | 13 => Some(false),
        _ => None,
    }
}

/// The clock's second of the day.
pub fn second() -> u32 {
    let _ = pac::RTC.ssr().read();
    let t = pac::RTC.tr().read();
    let _ = pac::RTC.dr().read(); // lets the next value in
    let two = |t: u8, u: u8| u32::from(t) * 10 + u32::from(u);
    (two(t.ht(), t.hu()) * 60 + two(t.mnt(), t.mnu())) * 60 + two(t.st(), t.su())
}

/// The last sector of the chip's own flash says that the backup registers
/// were set once; only loading a program with a full erase takes it away.
/// The flash test uses the same sector, and puts the note back.
pub const NOTE: u32 = 0x0800_E000;
pub fn noted() -> bool {
    // SAFETY: inside the chip's own 64 KB flash.
    unsafe { core::ptr::read_volatile(NOTE as *const u32) == MAGIC }
}
pub fn note() -> [u8; 16] {
    let mut b = [0; 16];
    b[..4].copy_from_slice(&MAGIC.to_le_bytes());
    b
}

/// About `ms` at the 64 MHz the chip starts with.
fn wait(ms: u32, mut ready: impl FnMut() -> bool) -> bool {
    for _ in 0..ms * 10 {
        if ready() {
            return true;
        }
        cortex_m::asm::delay(6400);
    }
    ready()
}

pub fn up() -> Start {
    RCC.apb4enr().modify(|w| w.set_rtcapben(true));
    let _ = RCC.apb4enr().read();
    PWR.cr1().modify(|w| w.set_dbp(true));

    let why = RCC.rsr().read();
    let power_cut = why.porrstf() || why.borrstf();
    let button = why.pinrstf() && !(power_cut || why.sftrstf() || why.iwdgrstf() || why.wwdgrstf() || why.lpwrrstf());
    RCC.rsr().modify(|w| w.set_rmvf(true));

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
        c.rcc.hse = Some(Hse { freq: Hertz(24_000_000), mode: HseMode::Oscillator });
        // The USB port needs the crystal's exact frequency.
        c.rcc.mux.usbphycsel = mux::Usbphycsel::HSE;
    }
    // 8 MHz x 100 = 800: /2 = 400 for the core, /4 = 200 for the SPI ports.
    // Well below the chip's 600, as no test needs more.
    c.rcc.pll1 = Some(Pll {
        source: if hse { PllSource::HSE } else { PllSource::HSI },
        prediv: if hse { PllPreDiv::DIV3 } else { PllPreDiv::DIV8 },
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
    // The ball board joins the chip's linear regulator to the core supply, so
    // only the switching one may run.  The 100-leg chip has only the linear
    // one.  So this goes by the chip, whatever the program was built for.
    let legs = package().unwrap_or(LEGS);
    c.rcc.supply_config = if legs { SupplyConfig::LDO } else { SupplyConfig::DirectSMPS };
    c.rcc.mux.spi1sel = mux::Spi123sel::PLL1_Q;
    c.rcc.mux.adcsel = mux::Adcsel::PER;
    c.rcc.ls = if lse { ls } else { LsConfig::default_lsi() };
    let p = embassy_stm32::init(c);

    // embassy may have closed it again.
    PWR.cr1().modify(|w| w.set_dbp(true));
    RCC.apb4enr().modify(|w| w.set_rtcapben(true));

    let marked = get(Mark) == MAGIC;
    if !marked {
        for k in [Done, Bad, Hung, Running] {
            set(k, 0);
        }
    }
    let cell = match (power_cut, marked && lse) {
        (true, true) => {
            let off = (second() + 86_400 - get(Alive) % 86_400) % 86_400;
            if off >= 5 { Cell::Kept } else { Cell::Short }
        }
        (true, false) if noted() => Cell::Lost,
        _ => Cell::Unknown,
    };
    if power_cut {
        // An unplugged board didn't hang.
        set(Running, 0);
        set(Hung, 0);
    }
    set(Mark, MAGIC);
    set(Alive, second());
    let was = get(Running);
    if (1..=32).contains(&was) {
        set(Hung, get(Hung) | 1 << (was - 1));
    }
    set(Running, 0);

    // Memory that is off after a restart, for the memory test.
    RCC.ahb2enr().modify(|w| {
        w.set_sram1en(true);
        w.set_sram2en(true);
    });
    RCC.ahb4enr().modify(|w| w.set_bkpramen(true));
    outside(false);
    // SAFETY: start-up, nothing else uses it.
    unsafe { cortex_m::Peripherals::steal() }.SCB.enable_icache();
    Start { p, other: legs != LEGS, hse, lse, cell, button }
}

/// Lets the processor at the outside memory's window, or keeps it out of all
/// outside memory.  It may otherwise read ahead there by itself, and that
/// stops it for good while the port isn't set up.
pub fn outside(open: bool) {
    // SAFETY: start-up code and the memory test only, never in an interrupt.
    let m = unsafe { cortex_m::Peripherals::steal() }.MPU;
    let set = |n: u32, base: u32, rasr: u32| unsafe {
        m.rnr.write(n);
        m.rasr.write(0);
        m.rbar.write(base);
        m.rasr.write(rasr);
    };
    const SIZE: fn(u32) -> u32 = |log2| (log2 - 1) << 1 | 1;
    const NO_CODE: u32 = 1 << 28;
    cortex_m::asm::dsb();
    // SAFETY: as above.
    unsafe { m.ctrl.write(0) };
    set(0, 0x6000_0000, NO_CODE | SIZE(29));
    set(1, 0x8000_0000, NO_CODE | SIZE(29));
    // All access, normal memory, not cached.
    set(2, 0x9000_0000, if open { NO_CODE | 3 << 24 | 1 << 19 | 1 << 18 | SIZE(if LEGS { 23 } else { 25 }) } else { 0 });
    // SAFETY: everything else keeps the processor's default map.
    unsafe { m.ctrl.write(0b101) };
    cortex_m::asm::dsb();
    cortex_m::asm::isb();
}
