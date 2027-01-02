//! The PC port: a serial port at high speed that sends back what it gets.

use core::sync::atomic::{AtomicBool, AtomicU32, Ordering::Relaxed};
use embassy_executor::InterruptExecutor;
use embassy_stm32::interrupt::{self, InterruptExt, Priority};
use embassy_stm32::{bind_interrupts, pac, peripherals, usb, Peri};
use embassy_usb::class::cdc_acm::{CdcAcmClass, State};
use static_cell::StaticCell;

bind_interrupts!(struct Irqs {
    OTG_HS => usb::InterruptHandler<peripherals::USB_OTG_HS>;
});

type Driver = usb::Driver<'static, peripherals::USB_OTG_HS>;

static ECHOED: AtomicU32 = AtomicU32::new(0);
static CONFIGURED: AtomicBool = AtomicBool::new(false);
static ABOVE: InterruptExecutor = InterruptExecutor::new();

#[embassy_stm32::interrupt]
unsafe fn LPUART1() {
    // SAFETY: the board doesn't use this port; the interrupt is the executor's.
    unsafe { ABOVE.on_interrupt() }
}

/// Bytes sent back so far, whether a computer has set the port up, and
/// whether the link runs at high speed.
pub fn seen() -> (u32, bool, bool) {
    let set_up = CONFIGURED.load(Relaxed);
    // The port's registers stop the chip while its clock is off.
    let fast = set_up && pac::USB_OTG_HS.dsts().read().enumspd() == pac::otg::vals::Dspd::HIGH_SPEED;
    (ECHOED.load(Relaxed), set_up, fast)
}

struct Watch;
impl embassy_usb::Handler for Watch {
    fn configured(&mut self, yes: bool) {
        CONFIGURED.store(yes, Relaxed);
    }
}

pub fn start(
    u: Peri<'static, peripherals::USB_OTG_HS>,
    dp: Peri<'static, peripherals::PM6>,
    dm: Peri<'static, peripherals::PM5>,
    serial: &'static str,
) {
    static OUT: StaticCell<[u8; 2048]> = StaticCell::new();
    let mut c = usb::Config::default();
    c.vbus_detection = false;
    let d = usb::Driver::new_hs(u, Irqs, dp, dm, OUT.init([0; 2048]), c);
    interrupt::LPUART1.set_priority(Priority::P6);
    if let Ok(t) = run(d, serial) {
        ABOVE.start(interrupt::LPUART1).spawn(t);
    }
}

#[embassy_executor::task]
async fn run(d: Driver, serial: &'static str) {
    static B: StaticCell<([u8; 256], [u8; 64], [u8; 64], State<'static>)> = StaticCell::new();
    let (config, bos, control, state) = B.init(([0; 256], [0; 64], [0; 64], State::new()));
    // pid.codes' number for private tests.
    let mut c = embassy_usb::Config::new(0x1209, 0x0001);
    c.manufacturer = Some("DIY HSM");
    c.product = Some(if selftest_core::LEGS { "HSM6 self-test" } else { "HSM6B self-test" });
    c.serial_number = Some(serial);
    c.max_power = 200;
    let mut b = embassy_usb::Builder::new(d, c, config, bos, &mut [], control);
    static WATCH: StaticCell<Watch> = StaticCell::new();
    b.handler(WATCH.init(Watch));
    let mut port = CdcAcmClass::new(&mut b, state, 512);
    let mut dev = b.build();
    let echo = async {
        let mut buf = [0u8; 512];
        loop {
            port.wait_connection().await;
            while let Ok(n) = port.read_packet(&mut buf).await {
                if port.write_packet(&buf[..n]).await.is_err() {
                    break;
                }
                // A full packet alone would leave the PC waiting for more.
                if n == buf.len() && port.write_packet(&[]).await.is_err() {
                    break;
                }
                ECHOED.fetch_add(n as u32, Relaxed);
            }
        }
    };
    embassy_futures::join::join(dev.run(), echo).await;
}
