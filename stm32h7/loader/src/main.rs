//! First-stage loader of the family 6 ball board: the only code that a
//! closed chip starts, in sectors that can't be written and are hidden once
//! it is done.
//!
//! The firmware is on three memories outside the chip, and none of them is
//! trusted.  The loader takes the first good copy (64 MB flash, backup A,
//! backup B), puts it into the working memory, and its core into the code
//! memory inside the chip, checks it *there* and starts the core
//! (`pico2hsm_u5boot::outside`).  It writes to none of the three.
//!
//! If nothing may start, it blinks the status light: once = no good image,
//! twice = too old, three times = the chip's own flash failed, four times =
//! the chip isn't set up as it should be, five times = the signature check
//! itself doesn't work, six times = the working memory doesn't answer, seven
//! times = the loader itself is damaged, or was written without its checksum
//! (`image.py loader`), eight times = the chip hasn't been given 192 KB of
//! code memory.
#![no_std]
#![no_main]

use cortex_m_rt::{entry, exception};
use hw_h7::mpu::{window, Window, WINDOW};
use hw_h7::{flash, hide, locks, rng, spi, start as chip, tamp, watchdog, xspi};
use pico2hsm_u5boot::image::{loader_intact, self_test, HEADER, VECTORS};
use pico2hsm_u5boot::install::Refused;
use pico2hsm_u5boot::outside::{start, Slot, CORE_MAX, IMAGE_MAX, SECTOR};

include!(concat!(env!("OUT_DIR"), "/keys.rs"));

/// Six of the chip's eight sectors (build.rs).
const LOADER: u32 = 48 << 10;

/// Long enough for the slowest step between two feeds: a check of a full
/// image from the working memory.
const WATCHDOG_MS: u32 = 16_000;

/// Wait for a random time (up to about 0.1 ms), against timed glitches.
fn pause() {
    let n = rng::word().map_or(4096, |w| w % 32_768);
    cortex_m::asm::delay(n + 16);
}

fn blink(times: u32) -> ! {
    const MS: u32 = 400_000 / 2; // `delay` counts two clocks at a time here
    loop {
        for _ in 0..times {
            chip::red(true);
            cortex_m::asm::delay(200 * MS);
            chip::red(false);
            cortex_m::asm::delay(200 * MS);
        }
        watchdog::feed();
        cortex_m::asm::delay(1200 * MS);
    }
}

/// Reads through memory inside the chip, so that the working memory only
/// ever sees whole, aligned writes of 8 bytes.
struct Through<'a, S>(S, &'a mut [u8; 4096]);

impl<S: Slot> Slot for Through<'_, S> {
    fn read(&mut self, at: u32, buf: &mut [u8]) -> bool {
        let mut from = at;
        buf.chunks_mut(4096).all(|piece| {
            let inside = &mut self.1[..piece.len()];
            let ok = self.0.read(from, inside);
            from += piece.len() as u32;
            // SAFETY: any eight bytes are a number, and the other way round.
            let (head, whole, tail) = unsafe { piece.align_to_mut::<u64>() };
            let (a, rest) = inside.split_at(head.len());
            let (b, c) = rest.split_at(8 * whole.len());
            head.copy_from_slice(a);
            for (to, x) in whole.iter_mut().zip(b.chunks_exact(8)) {
                let x = u64::from_le_bytes([x[0], x[1], x[2], x[3], x[4], x[5], x[6], x[7]]);
                // SAFETY: a valid, aligned place; volatile keeps it whole.
                unsafe { core::ptr::write_volatile(to, x) };
            }
            tail.copy_from_slice(c);
            ok
        })
    }
    fn replace(&mut self, _: u32, _: &[u8; SECTOR]) -> bool {
        false
    }
}

#[entry]
fn main() -> ! {
    window(Window::Shut);
    watchdog::start(WATCHDOG_MS);
    tamp::open();
    tamp::clear();
    chip::ports();
    chip::clocks();
    // Not the data cache: what is checked must come from the working memory.
    // SAFETY: nothing else runs.
    unsafe { cortex_m::Peripherals::steal() }
        .SCB
        .enable_icache();
    let _ = rng::start();
    let options = locks::read();
    // A closed chip must have every other lock too: a half-locked one would
    // look safe and not be.
    if options.closed && !(options.loader_fixed && options.loader_hides) {
        blink(4);
    }
    if !options.memory {
        blink(8);
    }
    if !self_test() {
        blink(5);
    }
    if !loader_intact(&flash::Internal, LOADER) {
        blink(7);
    }
    watchdog::feed();
    if !xspi::working_memory() {
        blink(6);
    }
    window(Window::Fill);
    // SAFETY: the window is open, and nothing else uses it.
    let ram = unsafe { core::slice::from_raw_parts_mut(WINDOW as *mut u8, IMAGE_MAX as usize) };
    // What comes after the header goes here, as far from address zero as it
    // is from the image's start.
    // SAFETY: code memory, which nothing uses yet.
    let core = unsafe { core::slice::from_raw_parts_mut(HEADER as *mut u8, CORE_MAX) };

    let mut inside = [[0u8; 4096]; 3];
    let [x, y, z] = &mut inside;
    let mut flash = Through(xspi::Flash::open(), x);
    let mut a = Through(spi::Backup::a(), y);
    let mut b = Through(spi::Backup::b(), z);
    let image = start(
        &mut [&mut flash, &mut a, &mut b],
        ram,
        core,
        &flash::Internal,
        &KEYS,
        &mut pause,
        &mut watchdog::feed,
    );
    a.0.close();
    b.0.close();
    pause();
    let header = match image {
        Err(Refused::NoImage) => blink(1),
        Err(Refused::TooOld) => blink(2),
        Err(Refused::Flash) => blink(3),
        Ok((h, _)) => h,
    };
    window(Window::Run);
    if ram[..8] != header.raw[..8] {
        blink(1);
    }
    cortex_m::interrupt::disable();
    // SAFETY: as above.
    unsafe { cortex_m::Peripherals::steal() }
        .SCB
        .invalidate_icache();
    watchdog::feed();
    // SAFETY: the core there has just been checked.
    unsafe { hide::leave(VECTORS, options.loader_hides) }
}

#[exception]
unsafe fn NonMaskableInt() {
    reset()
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
    *b"HSM-H7-TEST-KEY!"
} else {
    *b"HSM-H7-OWN-KEYS!"
};
