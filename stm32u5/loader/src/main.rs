//! First-stage loader: the only code the chip can start (BOOT_LOCK), in
//! pages that can't be written (WRP) and are hidden once it is done (HDP).
//!
//! It installs a waiting signed image, checks the installed one and starts
//! it (`pico2hsm_u5boot::install`).  If nothing may start it blinks the red
//! light: once = no good image, twice = too old, three times = the flash
//! failed, four times = this loader wasn't hidden or the chip isn't set up,
//! five times = the signature check itself doesn't work.
#![no_std]
#![no_main]

use cortex_m_rt::{entry, exception};
use hw_u5::{cache, flash, locks, pac, rng, tamp, watchdog};
use pico2hsm_u5boot::flash::{PageFlash, PAGE};
use pico2hsm_u5boot::image::{self_test, VECTORS};
use pico2hsm_u5boot::install::{start, Refused};
use pico2hsm_u5boot::map;

include!(concat!(env!("OUT_DIR"), "/keys.rs"));

/// Long enough for the slowest step between two feeds: a check of a full
/// image, about a second.
const WATCHDOG_MS: u32 = 16_000;

/// 48 MHz from the internal oscillator, core voltage range 3: enough to
/// hash the image quickly, without the voltage booster.
fn clocks() {
    use pac::pwr::vals::Vos;
    use pac::rcc::vals::*;
    let (rcc, pwr) = (pac::RCC, pac::PWR);
    rcc.ahb3enr().modify(|w| w.set_pwren(true));
    let _ = rcc.ahb3enr().read();
    pwr.vosr().modify(|w| w.set_vos(Vos::RANGE3));
    while !pwr.vosr().read().vosrdy() {}
    pac::FLASH.acr().modify(|w| w.set_latency(1));
    while pac::FLASH.acr().read().latency() != 1 {}
    rcc.cr().modify(|w| w.set_hsion(true));
    while !rcc.cr().read().hsirdy() {}
    // 16 MHz x 12 / 4
    rcc.pll1cfgr().modify(|w| {
        w.set_pllsrc(Pllsrc::HSI);
        w.set_pllrge(Pllrge::FREQ_8TO16MHZ);
        w.set_pllm(Pllm::DIV1);
        w.set_pllren(true);
    });
    rcc.pll1divr().modify(|w| {
        w.set_plln(Plln::from_bits(12 - 1));
        w.set_pllr(Plldiv::from_bits(4 - 1));
    });
    rcc.cr().modify(|w| w.set_pllon(0, true));
    while !rcc.cr().read().pllrdy(0) {}
    rcc.cfgr1().modify(|w| w.set_sw(Sw::PLL1_R));
    while rcc.cfgr1().read().sws() != Sw::PLL1_R {}
}

/// Back to the reset clock, which is what the firmware expects.
fn clocks_off() {
    use pac::rcc::vals::Sw;
    let rcc = pac::RCC;
    rcc.cfgr1().modify(|w| w.set_sw(Sw::MSIS));
    while rcc.cfgr1().read().sws() != Sw::MSIS {}
    rcc.cr().modify(|w| w.set_pllon(0, false));
    while rcc.cr().read().pllrdy(0) {}
}

/// Wait for a random time (up to about 0.2 ms), against timed glitches.
fn pause() {
    let n = rng::word().map_or(4096, |w| w % 8192);
    cortex_m::asm::delay(n + 16);
}

/// Red light on PA3, on when low.
fn blink(times: u32) -> ! {
    use pac::gpio::vals::{Moder, Ot};
    pac::RCC.ahb2enr1().modify(|w| w.set_gpioaen(true));
    let _ = pac::RCC.ahb2enr1().read();
    let port = pac::GPIOA;
    port.bsrr().write(|w| w.set_bs(3, true));
    port.otyper().modify(|w| w.set_ot(3, Ot::PUSH_PULL));
    port.moder().modify(|w| w.set_moder(3, Moder::OUTPUT));
    loop {
        for _ in 0..times {
            port.bsrr().write(|w| w.set_br(3, true));
            cortex_m::asm::delay(8_000_000);
            port.bsrr().write(|w| w.set_bs(3, true));
            cortex_m::asm::delay(8_000_000);
        }
        watchdog::feed();
        cortex_m::asm::delay(48_000_000);
    }
}

/// Hide the loader and start the image.  Runs from RAM, because the pages
/// it came from read as zero from its first line on.
///
/// # Safety
/// `vectors` must be the vector table of a checked image.
#[inline(never)]
#[link_section = ".data.ramfunc.leave"]
unsafe fn leave(vectors: u32, must_hide: bool) -> ! {
    // Only a reset clears this bit.
    pac::FLASH.sechdpcr().modify(|w| w.set_hdp1_accdis(true));
    cortex_m::asm::dsb();
    cortex_m::asm::isb();
    let first = flash::BASE as *const u32;
    let hidden = pac::FLASH.sechdpcr().read().hdp1_accdis()
        && unsafe { first.read_volatile() == 0 && first.add(1).read_volatile() == 0 };
    if must_hide && !hidden {
        // Never start an image that could read or change the loader.
        loop {
            unsafe { (*cortex_m::peripheral::SCB::PTR).aircr.write(0x05FA_0004) };
        }
    }
    unsafe {
        let v = vectors as *const u32;
        let (sp, pc) = (v.read_volatile(), v.add(1).read_volatile());
        (*cortex_m::peripheral::SCB::PTR).vtor.write(vectors);
        core::arch::asm!(
            "msr MSPLIM, {zero}",
            "msr MSP, {sp}",
            "dsb",
            "isb",
            "cpsie i",
            "bx {pc}",
            zero = in(reg) 0,
            sp = in(reg) sp,
            pc = in(reg) pc,
            options(noreturn)
        )
    }
}

#[entry]
fn main() -> ! {
    watchdog::start(WATCHDOG_MS);
    tamp::open();
    tamp::clear();
    clocks();
    cache::enable();
    let _ = rng::start();
    let options = locks::read();
    // A chip whose debug port is closed must have every other lock too: a
    // half-locked one would look safe and not be.
    if options.debug_closed && !(options.loader_fixed && options.loader_hides) {
        blink(4);
    }
    if !self_test() {
        blink(5);
    }
    watchdog::feed();
    let image = start(&flash::Internal, &KEYS, &mut pause, &mut watchdog::feed);
    pause();
    match image {
        Err(Refused::NoImage) => blink(1),
        Err(Refused::TooOld) => blink(2),
        Err(Refused::Flash) => blink(3),
        Ok(h) => {
            // Asked once more, from the flash itself.
            let mut magic = [0u8; 8];
            let there = flash::Internal.read(map::IMAGE * PAGE, &mut magic);
            if !there || magic[..] != h.raw[..8] {
                blink(1);
            }
        }
    }
    cortex_m::interrupt::disable();
    clocks_off();
    // Or the check in `leave` would read the loader from the cache.
    cache::disable();
    watchdog::feed();
    let vectors = flash::BASE + map::IMAGE * PAGE + VECTORS;
    // SAFETY: the image there has just been checked.
    unsafe { leave(vectors, options.loader_hides) }
}

#[exception]
unsafe fn NonMaskableInt() {
    if !flash::on_nmi() {
        reset();
    }
}

#[exception]
unsafe fn HardFault(_: &cortex_m_rt::ExceptionFrame) -> ! {
    reset()
}

fn reset() -> ! {
    cortex_m::peripheral::SCB::sys_reset()
}

#[panic_handler]
fn panic(_: &core::panic::PanicInfo<'_>) -> ! {
    reset()
}

/// So that the image tools can tell a loader with the test key.
#[used]
#[link_section = ".rodata.mark"]
static MARK: [u8; 16] = if TEST_KEY {
    *b"HSM-U5-TEST-KEY!"
} else {
    *b"HSM-U5-OWN-KEYS!"
};
