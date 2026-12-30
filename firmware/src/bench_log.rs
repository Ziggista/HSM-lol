//! Bench builds of the RP2354A board: the boot, as plain text on GPIO 0
//! (UART0 TX, 115200 8N1), for a board that does not get as far as USB.
//! It says what happened and never prints a key, PIN or random value.

use core::fmt::Write as _;
use embassy_rp::uart::{Blocking, Config, UartTx};

struct Port(UartTx<'static, Blocking>);

impl core::fmt::Write for Port {
    fn write_str(&mut self, s: &str) -> core::fmt::Result {
        self.0
            .blocking_write(s.as_bytes())
            .map_err(|_| core::fmt::Error)
    }
}

/// Write one line and wait until it is out.
pub fn line(text: core::fmt::Arguments<'_>) {
    // SAFETY: nothing else in this build uses UART0 or GPIO 0, and the lines
    // come one at a time: core0 until it starts core1, then core1.
    let (uart, pin) = unsafe {
        (
            embassy_rp::peripherals::UART0::steal(),
            embassy_rp::peripherals::PIN_0::steal(),
        )
    };
    let mut port = Port(UartTx::new_blocking(uart, pin, Config::default()));
    let _ = write!(port, "{text}\r\n");
    let _ = port.0.blocking_flush();
}

/// The outcome of a group of self-tests.
pub fn self_tests(names: &str, ok: bool) {
    let test = crate::crypto::selftest::status()[2];
    if ok {
        line(format_args!("self-tests {names}: passed"));
    } else {
        line(format_args!(
            "self-tests {names}: FAILED, test {test} (selftest::Test)"
        ));
    }
}
