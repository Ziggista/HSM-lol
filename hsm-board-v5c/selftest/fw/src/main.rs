//! Self-test of the "Large" rev C main board (STM32U5A5RJT6Q).
//!
//! It runs by itself at every start, shows the verdict on the green and red
//! lights, and writes a report to the SERIAL USB port (115200 baud).  It
//! holds no secret, sets no permanent lock and never touches the SE052F's
//! keys.  It does overwrite test blocks in the main chip, both backup chips
//! and the 64 MB flash, so never load it on a box that holds keys.
//!
//! **It has never run on a real board.**
#![no_std]
#![no_main]

mod rig;
mod start;
mod usb;

use core::fmt::Write;
use cortex_m_rt::{entry, exception};
use rig::Rig;
use selftest_core::Verdict;

#[entry]
fn main() -> ! {
    let start = start::up();
    let mut r = Rig::new(start);
    r.run();
    let mut line = [0u8; 8];
    let mut n = 0;
    loop {
        r.idle();
        let Some(c) = r.key() else { continue };
        match c {
            b'\r' | b'\n' => {
                // Two letters, any case.
                let word = line.map(|b| b.to_ascii_uppercase());
                match &word[..n] {
                    b"" => {}
                    b"RT" => {
                        start::forget_hangs();
                        r.run()
                    }
                    b"KT" => r.keys(),
                    b"LT" => r.lights(),
                    _ => {
                        let _ = writeln!(r.uart, "RT run all tests, KT press every key, LT lights and screen\r");
                    }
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

impl Rig {
    /// Green steady: all tested and passed.  Green blinking: something wasn't
    /// tested.  Red: a failure.
    pub fn show(&mut self, v: Verdict, on: bool) {
        match v {
            Verdict::Pass => self.light(Some(true)),
            Verdict::Partial => self.light(on.then_some(true)),
            Verdict::Fail => self.light(Some(false)),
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
