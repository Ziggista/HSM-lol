//! The loader of family 6 on the emulated board: the same steps and the
//! same code (`pico2hsm_u5boot::outside`) as `loader/`, other wires.
#![no_std]
#![no_main]

use cortex_m_rt::{entry, exception};
use emu_hw_h7::{bytes, hold, Inside, ReadOnly, CODE, HOST, RUN};
use pico2hsm_u5boot::image::{self_test, HEADER, VECTORS};
use pico2hsm_u5boot::install::Refused;
use pico2hsm_u5boot::outside::{start, CORE_MAX, IMAGE_MAX};

include!(concat!(env!("OUT_DIR"), "/keys.rs"));

fn stop(why: &str) -> ! {
    HOST.frame(b'!', why.as_bytes());
    HOST.frame(b'X', &[]);
    loop {
        // The host may still change things and restart the board.
        if HOST.get() == b'R' {
            cortex_m::peripheral::SCB::sys_reset();
        }
    }
}

#[entry]
fn main() -> ! {
    HOST.init();
    hold().boots += 1;
    if !self_test() {
        stop("the signature check doesn't work");
    }
    let ram = bytes(RUN, IMAGE_MAX as usize);
    let core = bytes(CODE + HEADER, CORE_MAX);
    let (f, a, b) = (&mut ReadOnly(0), &mut ReadOnly(1), &mut ReadOnly(2));
    match start(
        &mut [f, a, b],
        ram,
        core,
        &Inside,
        &KEYS,
        &mut || {},
        &mut || {},
    ) {
        Ok((_, from)) => hold().from = from as u32,
        Err(Refused::TooOld) => stop("too old"),
        Err(Refused::Flash) => stop("flash failed"),
        Err(Refused::NoImage) => stop("no image"),
    }
    let vectors = (CODE as u32 + VECTORS) as *const u32;
    // SAFETY: the vector table of the image that has just been checked.
    unsafe {
        (*cortex_m::peripheral::SCB::PTR).vtor.write(vectors as u32);
        cortex_m::asm::bootload(vectors)
    }
}

#[exception]
unsafe fn HardFault(_: &cortex_m_rt::ExceptionFrame) -> ! {
    stop("hard fault in the loader")
}

#[panic_handler]
fn panic(_: &core::panic::PanicInfo<'_>) -> ! {
    stop("panic in the loader")
}
