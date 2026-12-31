//! embassy-time on the processor's own timer, one tick a millisecond.
use core::cell::RefCell;
use core::sync::atomic::{AtomicU32, Ordering::SeqCst};
use core::task::Waker;
use cortex_m_rt::exception;
use critical_section::Mutex;
use embassy_time_driver::{Driver, TICK_HZ};
use embassy_time_queue_utils::Queue;

struct Time;
static MS: AtomicU32 = AtomicU32::new(0);
static QUEUE: Mutex<RefCell<Queue>> = Mutex::new(RefCell::new(Queue::new()));

impl Driver for Time {
    fn now(&self) -> u64 {
        u64::from(MS.load(SeqCst)) * TICK_HZ / 1000
    }
    fn schedule_wake(&self, at: u64, waker: &Waker) {
        critical_section::with(|cs| {
            QUEUE.borrow_ref_mut(cs).schedule_wake(at, waker);
        });
    }
}
embassy_time_driver::time_driver_impl!(static DRIVER: Time = Time);

pub fn init() {
    // SAFETY: start-up, once.
    let mut p = unsafe { cortex_m::Peripherals::steal() };
    p.SYST
        .set_clock_source(cortex_m::peripheral::syst::SystClkSource::Core);
    p.SYST.set_reload(20_000 - 1); // the machine runs at 20 MHz
    p.SYST.clear_current();
    p.SYST.enable_counter();
    p.SYST.enable_interrupt();
}

#[exception]
fn SysTick() {
    MS.fetch_add(1, SeqCst);
    crate::dog_tick();
    let now = DRIVER.now();
    critical_section::with(|cs| {
        QUEUE.borrow_ref_mut(cs).next_expiration(now);
    });
}
