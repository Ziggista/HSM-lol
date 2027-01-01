//! The bytes of the serial command line (`crate::cli`), between its port
//! and thread mode.
//!
//! The board's receive interrupt hands each byte to [`received`]; its sender
//! takes bytes from [`next_to_send`] and, when there are none, waits in
//! [`to_send`].  115200 baud, 8 data bits, no parity, one stop bit, no
//! handshake lines.

use core::cell::RefCell;
use core::sync::atomic::{AtomicBool, Ordering::SeqCst};
use critical_section::Mutex;
use heapless::Deque;

/// What a command can take in while it writes to memory: a third of a
/// second at 115200 baud.
const RX: usize = 4096;
const TX: usize = 1024;

static IN: Mutex<RefCell<Deque<u8, RX>>> = Mutex::new(RefCell::new(Deque::new()));
static OUT: Mutex<RefCell<Deque<u8, TX>>> = Mutex::new(RefCell::new(Deque::new()));
/// Ctrl-C has come since the last [`forgive`].
static CANCELLED: AtomicBool = AtomicBool::new(false);
/// A byte didn't fit, or came damaged.
static LOST: AtomicBool = AtomicBool::new(false);
/// A command from this port is running.
static RUNNING: AtomicBool = AtomicBool::new(false);

const CTRL_C: u8 = 3;

/// A byte has come.
pub fn received(byte: u8) {
    if byte == CTRL_C {
        CANCELLED.store(true, SeqCst);
        critical_section::with(|cs| IN.borrow(cs).borrow_mut().clear());
    } else if critical_section::with(|cs| IN.borrow(cs).borrow_mut().push_back(byte).is_err()) {
        LOST.store(true, SeqCst);
    }
    #[cfg(port)]
    cortex_m::asm::sev();
}

/// The port lost a byte, or got one with a framing error.
pub fn damaged() {
    LOST.store(true, SeqCst);
}

/// The next byte to send.
pub fn next_to_send() -> Option<u8> {
    critical_section::with(|cs| OUT.borrow(cs).borrow_mut().pop_front())
}

#[cfg(port)]
static QUEUED: embassy_sync::signal::Signal<
    embassy_sync::blocking_mutex::raw::CriticalSectionRawMutex,
    (),
> = embassy_sync::signal::Signal::new();

/// Until there is something to send.
#[cfg(port)]
pub async fn to_send() {
    while critical_section::with(|cs| OUT.borrow(cs).borrow().is_empty()) {
        QUEUED.wait().await;
    }
}

pub(crate) fn take() -> Option<u8> {
    critical_section::with(|cs| IN.borrow(cs).borrow_mut().pop_front())
}

/// Queue a byte.  `false`: no room yet.
pub(crate) fn send(byte: u8) -> bool {
    let done = critical_section::with(|cs| OUT.borrow(cs).borrow_mut().push_back(byte).is_ok());
    #[cfg(port)]
    QUEUED.signal(());
    done
}

pub(crate) fn cancelled() -> bool {
    CANCELLED.load(SeqCst)
}

/// Forget an earlier Ctrl-C.
pub(crate) fn forgive() {
    CANCELLED.store(false, SeqCst);
}

/// Whether bytes went missing since the last call.
pub(crate) fn lost() -> bool {
    LOST.swap(false, SeqCst)
}

pub(crate) fn running() -> bool {
    RUNNING.load(SeqCst)
}

#[cfg(port)]
pub(crate) fn run(on: bool) {
    RUNNING.store(on, SeqCst);
}
