//! The HSM firmware on board family 6, ball version (STM32H7S3L8H6H).
//!
//! This binary holds the pins, the clocks and the glue; everything else is
//! `pico2hsm-firmware` behind its `port` interfaces.  The loader puts it into
//! the working memory; it runs inside the chip, where its core brings in and
//! checks the other pieces (`inside_h7`).  It has **not
//! yet run on a real chip** (docs/STM32H7.md says what was run where).
#![no_std]
#![no_main]

mod board;
mod panel;
#[cfg(feature = "serial-cli")]
mod serial;
#[cfg(feature = "w72")]
mod w72;

use cortex_m_rt::{entry, exception};
use defmt_rtt as _;
use embassy_executor::{InterruptExecutor, SendSpawner};
use embassy_stm32::interrupt;
use embassy_stm32::interrupt::{InterruptExt, Priority};
use embassy_stm32::{bind_interrupts, peripherals, usb};
use pico2hsm_firmware::port::run;
use pico2hsm_firmware::watchdog::crumb;
use static_cell::StaticCell;

bind_interrupts!(struct Irqs {
    OTG_HS => usb::InterruptHandler<peripherals::USB_OTG_HS>;
});

/// Runs the watchdog feeder and USB, above the commands in thread mode.
/// It borrows the interrupt of a peripheral the board doesn't use.
static ABOVE: InterruptExecutor = InterruptExecutor::new();

#[interrupt]
unsafe fn LPUART1() {
    // SAFETY: this is the executor's own interrupt.
    unsafe { ABOVE.on_interrupt() }
}

type UsbDriver = usb::Driver<'static, peripherals::USB_OTG_HS>;

#[embassy_executor::task]
async fn feeder() {
    run::feeder().await
}

#[embassy_executor::task]
async fn usb_side(driver: UsbDriver) {
    run::usb(driver).await
}

#[entry]
fn main() -> ! {
    let (parts, usb_pins) = board::init();
    let device = run::boot(parts);

    interrupt::LPUART1.set_priority(Priority::P6);
    let above: SendSpawner = ABOVE.start(interrupt::LPUART1);
    above.spawn(feeder().expect("task"));
    #[cfg(feature = "serial-cli")]
    above.spawn(serial::sender().expect("task"));

    // Without the crystal there is no USB; the screen says so.
    let Some(usb_pins) = usb_pins else {
        run::NO_USB.store(true, core::sync::atomic::Ordering::SeqCst);
        device.serve()
    };
    static OUT: StaticCell<[u8; 1536]> = StaticCell::new();
    let mut config = usb::Config::default();
    // The board is powered from USB alone, so VBUS isn't wired up.
    config.vbus_detection = false;
    let driver = usb::Driver::new_hs(
        usb_pins.usb,
        Irqs,
        usb_pins.dp,
        usb_pins.dm,
        OUT.init([0; 1536]),
        config,
    );
    above.spawn(usb_side(driver).expect("task"));
    device.serve()
}

defmt::timestamp!("{=u64:us}", embassy_time::Instant::now().as_micros());

#[defmt::panic_handler]
fn defmt_panic() -> ! {
    crumb(0xFA1D_0000);
    cortex_m::asm::udf()
}

/// Leaves where it happened for the next start, never the message: it can
/// hold secrets, and the log port shows it to anyone.
#[panic_handler]
fn panic(info: &core::panic::PanicInfo<'_>) -> ! {
    use core::sync::atomic::{AtomicBool, Ordering};
    static PANICKING: AtomicBool = AtomicBool::new(false);
    cortex_m::interrupt::disable();
    if PANICKING.swap(true, Ordering::Relaxed) {
        cortex_m::asm::udf()
    }
    let (line, file) = info
        .location()
        .map_or((0, 0), |l| (l.line(), l.file().as_ptr() as u32));
    crumb(0xFA19_0000 | (line & 0xFFFF));
    crumb(file);
    defmt::error!("stopped at line {=u32}", line);
    cortex_m::asm::udf()
}

#[exception]
unsafe fn HardFault(_: &cortex_m_rt::ExceptionFrame) -> ! {
    // The watchdog may be the only thing left alive: don't wait for it.
    cortex_m::peripheral::SCB::sys_reset()
}

/// The same crumb as `watchdog::crumb`, for where no piece of the program and
/// no constant can be brought in any more.
fn last_crumb(code: u32) {
    hw_h7::tamp::set_word(2, code);
}

#[exception]
unsafe fn NonMaskableInt() {
    last_crumb(0xFA10_0000);
    cortex_m::peripheral::SCB::sys_reset()
}

/// For `inside_h7`: the two small memories behind the slower bus hold
/// variables too.
#[no_mangle]
fn inside_memory_on() {
    let rcc = embassy_stm32::pac::RCC;
    rcc.ahb2enr().modify(|w| {
        w.set_sram1en(true);
        w.set_sram2en(true);
    });
    let _ = rcc.ahb2enr().read();
}

/// For `inside_h7`: a piece of the program isn't what was signed (0), a
/// constant isn't (1), or calls are nested too deeply (2).
#[no_mangle]
fn inside_refused(why: u32) -> ! {
    last_crumb(0xFA12_0000 | why);
    cortex_m::peripheral::SCB::sys_reset()
}

#[exception]
unsafe fn DefaultHandler(irq: i16) {
    crumb(0xFA11_0000 | (irq as u32 & 0xFFFF));
    cortex_m::peripheral::SCB::sys_reset()
}
