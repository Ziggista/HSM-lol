//! Self-test of the family 6 boards: the ball board HSM6B (STM32H7S3L8H6H) and,
//! with the feature `legs`, the 100-leg board HSM6 (STM32H7S3V8T6).
//!
//! It runs by itself at every start, shows each group of tests on one of the
//! eight debug lights and the verdict on the main one, asks the operator on
//! the screen for what needs hands, and writes a report to the SERIAL USB
//! port (115200 baud).  It holds no secret, sets no permanent lock and never
//! touches the SE052F's keys.  It does overwrite test blocks in the main
//! chip, both backup chips and the 64 MB flash, so never load it on a box
//! that holds keys.
//!
//! **It has never run on a real board.**
#![no_std]
#![no_main]

#[cfg_attr(feature = "legs", path = "legs.rs")]
#[cfg_attr(not(feature = "legs"), path = "ball.rs")]
mod board;
mod own;
mod pins;
mod rig;
mod start;
mod usb;
mod window;

use cortex_m_rt::{entry, exception};
use rig::Rig;

#[entry]
fn main() -> ! {
    let start = start::up();
    let mut r = Rig::new(start);
    r.run();
    let mut line = [0u8; 8];
    let mut n = 0;
    loop {
        r.idle();
        while let Some(c) = r.key() {
            match c {
                b'\r' | b'\n' => {
                    // Two letters, any case.
                    let word = line.map(|b| b.to_ascii_uppercase());
                    let known = match &word[..n] {
                        b"RS" => {
                            r.report();
                            true
                        }
                        b"RT" => {
                            start::forget_hangs();
                            r.run();
                            true
                        }
                        b"NW" => {
                            r.start_over();
                            r.run();
                            true
                        }
                        b"WD" => {
                            r.allow_wipe();
                            r.run();
                            true
                        }
                        b"" => false,
                        _ => {
                            r.uart.put(&[b"RS report, RT run the tests again, NW forget the operator's steps, WD wipe data in the test blocks\r\n"]);
                            false
                        }
                    };
                    if known {
                        r.heard();
                    }
                    n = 0;
                }
                _ if n < line.len() => {
                    line[n] = c;
                    n += 1;
                }
                _ => {}
            }
        }
    }
}

/// The watchdog restarts the chip within 10 s, and the test that was running
/// is then reported as a failure.
#[panic_handler]
fn panic(_: &core::panic::PanicInfo<'_>) -> ! {
    cortex_m::interrupt::disable();
    loop {
        cortex_m::asm::nop()
    }
}

#[exception]
unsafe fn HardFault(_: &cortex_m_rt::ExceptionFrame) -> ! {
    cortex_m::interrupt::disable();
    loop {
        cortex_m::asm::nop()
    }
}
