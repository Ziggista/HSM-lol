//! The version 5 firmware on an emulated Cortex-M33 (QEMU, mps2-an505).
//!
//! The same library, start-up, command loop and watchdog task as on the
//! board (`port::run`), in a processor of the same kind with as much RAM.
//! Made up here, from the data sheets: the internal flash (written once per
//! erase, 16 bytes at a time, unreadable after a cut), the two memory chips,
//! the noise source, the hidden key, the button.  **Not here at all**: USB,
//! the STM32U5's own registers, its option bytes, and the secure chip, which
//! doesn't answer.
//!
//! The host talks to it over the first serial port; tests/ has the other side.
//! The second one is the board's own, with the two-letter commands.
#![no_std]
#![no_main]

mod memory;
mod time;
mod wiring;

use core::sync::atomic::{AtomicBool, AtomicU32, AtomicU8, Ordering::SeqCst};
use cortex_m_rt::{entry, exception};
use defmt_rtt as _;
use embassy_executor::InterruptExecutor;
use embassy_time::{Instant, Timer};
use memory::{hold, switch, Big, Eeprom, RamFlash};
use pico2hsm_firmware::port::flash::PageFlash;
use pico2hsm_firmware::port::keypad::{self, Matrix};
use pico2hsm_firmware::port::panel::{self, Panel, Switches};
use pico2hsm_firmware::port::run::{self, ChipWires, Parts, Wires};
use pico2hsm_firmware::port::screen::{Line, Lines};
use pico2hsm_firmware::port::{marker, pin_pad, Chip, Light, Locks};
use pico2hsm_firmware::secure_chip::se05x::{Bus, NoAnswer};
use pico2hsm_u5boot::{image, install};
use static_cell::StaticCell;
use zeroize::Zeroizing;

include!(concat!(env!("OUT_DIR"), "/keys.rs"));

// ─── The made-up chip ────────────────────────────────────────────────────────

struct Emulated;
static BUTTON: AtomicU8 = AtomicU8::new(0);
static LIGHTS: AtomicU8 = AtomicU8::new(0);
/// Milliseconds until the watchdog bites; 0: off.
static DOG: AtomicU32 = AtomicU32::new(0);
static DOG_LEFT: AtomicU32 = AtomicU32::new(0);

/// Called every millisecond.
pub fn dog_tick() {
    if DOG.load(SeqCst) != 0 {
        let left = DOG_LEFT.load(SeqCst);
        if left == 0 {
            hold().by_watchdog = 1;
            cortex_m::peripheral::SCB::sys_reset();
        }
        DOG_LEFT.store(left - 1, SeqCst);
    }
}

impl Chip for Emulated {
    fn id(&self) -> u64 {
        0x5505_0000_0000_0000 | u64::from(hold().device)
    }
    fn noise(&self, out: &mut [u8]) -> bool {
        critical_section::with(|_| {
            for c in out.chunks_mut(8) {
                // SplitMix64 from the host's seed: only for tests.
                let s = &mut hold().noise;
                *s = s.wrapping_add(0x9E37_79B9_7F4A_7C15);
                let mut z = *s ^ hold().seed;
                z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
                z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
                c.copy_from_slice(&(z ^ (z >> 31)).to_le_bytes()[..c.len()]);
            }
        });
        true
    }
    fn locks(&self) -> Locks {
        Locks {
            debug_closed: true,
            loader_fixed: true,
            key_secret: true,
            tamper_on: false,
        }
    }
    fn watchdog_start(&self, timeout_ms: u32) {
        DOG_LEFT.store(timeout_ms, SeqCst);
        DOG.store(timeout_ms, SeqCst);
    }
    fn watchdog_feed(&self) {
        DOG_LEFT.store(DOG.load(SeqCst), SeqCst);
    }
    fn last_reset(&self) -> (bool, bool) {
        let dog = hold().by_watchdog != 0;
        (dog, !dog && hold().boots > 1)
    }
    fn scratch(&self, word: usize) -> u32 {
        hold().scratch[word]
    }
    fn set_scratch(&self, word: usize, value: u32) {
        hold().scratch[word] = value;
    }
    fn reset(&self) -> ! {
        cortex_m::peripheral::SCB::sys_reset()
    }
    fn button_down(&self) -> bool {
        match BUTTON.load(SeqCst) {
            // Someone who presses it again and again.
            1 => Instant::now().as_millis() % 120 < 60,
            // Held down.
            2 => true,
            _ => false,
        }
    }
    fn light(&self, light: Light, on: bool) {
        let bit = 1 << light as u8;
        if on {
            LIGHTS.fetch_or(bit, SeqCst);
        } else {
            LIGHTS.fetch_and(!bit, SeqCst);
        }
    }
    fn light_is_on(&self, light: Light) -> bool {
        LIGHTS.load(SeqCst) & (1 << light as u8) != 0
    }
    fn image(&self) -> &'static [u8] {
        // SAFETY: the emulator's code memory.
        unsafe { core::slice::from_raw_parts(0x1000_0000 as *const u8, 4 << 20) }
    }
    fn update_mode(&self) -> ! {
        self.reset()
    }
    fn staging(&self) -> Option<&'static dyn PageFlash> {
        Some(&RamFlash)
    }
}

/// The front panel of "Large" rev C, as far as the firmware sees it.
struct Front(wiring::Wiring);
/// Keys held down, one bit each as in `keypad::scan`.
static KEYS_DOWN: AtomicU32 = AtomicU32::new(0);
static SCREEN: critical_section::Mutex<core::cell::RefCell<Lines>> =
    critical_section::Mutex::new(core::cell::RefCell::new([const { Line::new() }; 4]));
/// The APPROVE lights are bit 2 of the lights the host sees; bit 3 stays on
/// once they have been.
const APPROVE: u8 = 4;
const APPROVE_SEEN: u8 = 8;
/// The debug lights as they leave the chip.
static DEBUG: AtomicU8 = AtomicU8::new(0);

impl Panel for Front {
    fn armed(&mut self) -> bool {
        hold().switches & switch::ARM != 0
    }
    fn switches(&mut self) -> Option<Switches> {
        let s = hold().switches;
        (s & switch::NO_EXPANDER == 0).then_some(Switches {
            backup_lock: s & switch::LOCK != 0,
            w72_on: s & switch::W72 != 0,
            pin_to_w72: false,
        })
    }
    fn approve_light(&mut self, on: bool) -> bool {
        if on {
            LIGHTS.fetch_or(APPROVE | APPROVE_SEEN, SeqCst);
        } else {
            LIGHTS.fetch_and(!APPROVE, SeqCst);
        }
        true
    }
    fn errors(&mut self, errors: u8) {
        // SAFETY: the emulated flash, always there.
        DEBUG.store(
            unsafe { marker::stamp(errors, memory::installed_image()) },
            SeqCst,
        );
    }
    fn show(&mut self, lines: &Lines) {
        critical_section::with(|cs| *SCREEN.borrow(cs).borrow_mut() = lines.clone());
        serve_during_wipe();
    }
    fn keys(&mut self) -> Option<u32> {
        // The other tests have the board without keys.
        if hold().switches & switch::KEYS == 0 {
            return None;
        }
        self.0.closed = KEYS_DOWN.load(SeqCst);
        if self.armed() {
            self.0.closed |= wiring::Wiring::ARM;
        }
        Some(keypad::scan(&mut self.0))
    }
}

struct NoSecureChip;
impl Bus for NoSecureChip {
    fn write(&mut self, _: &[u8]) -> Result<(), NoAnswer> {
        Err(NoAnswer)
    }
    fn read(&mut self, _: &mut [u8]) -> Result<(), NoAnswer> {
        Err(NoAnswer)
    }
    fn sleep_ms(&mut self, _: u32) {}
    fn reset(&mut self) {}
}

// ─── Serial port ─────────────────────────────────────────────────────────────

mod uart {
    const HOST: usize = 0x5020_0000;
    #[cfg(feature = "serial-cli")]
    pub const TERMINAL: usize = 0x5020_1000;
    fn reg(port: usize, at: usize) -> *mut u32 {
        (port + at) as *mut u32
    }
    // SAFETY (all): the CMSDK UARTs' registers.
    pub fn init() {
        for port in [
            HOST,
            #[cfg(feature = "serial-cli")]
            TERMINAL,
        ] {
            unsafe {
                reg(port, 0x10).write_volatile(16);
                reg(port, 0x08).write_volatile(0b11);
            }
        }
    }
    pub fn get_from(port: usize) -> Option<u8> {
        unsafe {
            (reg(port, 4).read_volatile() & 2 != 0).then(|| reg(port, 0).read_volatile() as u8)
        }
    }
    pub fn has_room(port: usize) -> bool {
        unsafe { reg(port, 4).read_volatile() & 1 == 0 }
    }
    pub fn put_to(port: usize, b: u8) {
        while !has_room(port) {}
        unsafe { reg(port, 0).write_volatile(b.into()) };
    }
    pub fn try_get() -> Option<u8> {
        get_from(HOST)
    }
    pub fn put(b: u8) {
        put_to(HOST, b);
    }
    /// kind, length (2 bytes, little-endian), data
    pub fn frame(kind: u8, data: &[u8]) {
        put(kind);
        for b in (data.len() as u16).to_le_bytes() {
            put(b);
        }
        for &b in data {
            put(b);
        }
    }
}

async fn get() -> u8 {
    let mut idle = 0u32;
    loop {
        if let Some(b) = uart::try_get() {
            return b;
        }
        idle += 1;
        // Within a frame the next byte is close: look again at once.
        if idle > 200 {
            Timer::after_millis(1).await;
        }
    }
}

/// What needs no running device.
fn simple(kind: u8, data: &[u8]) {
    match kind {
        b'B' => {
            BUTTON.store(data[0], SeqCst);
            uart::frame(b'B', &[]);
        }
        // Cut the power in the middle of the n-th write from now.
        // The fifth byte: count only the PIN counter's writes.
        b'C' => {
            hold().fuel = u32::from_le_bytes([data[0], data[1], data[2], data[3]]);
            hold().only_tries = data[4].into();
            uart::frame(b'C', &[]);
        }
        // Lose copy 0 or 1 (a memory chip) or 2 (internal flash).
        b'D' => {
            memory::damage(data[0]);
            uart::frame(b'D', &[]);
        }
        // DIP switches.
        b'P' => {
            hold().switches = data[0].into();
            uart::frame(b'P', &[]);
        }
        // Keys held down.
        b'K' => {
            KEYS_DOWN.store(
                u32::from_le_bytes([data[0], data[1], data[2], data[3]]),
                SeqCst,
            );
            uart::frame(b'K', &[]);
        }
        // The screen, 16 letters a line; also forgets that the APPROVE
        // lights were on.
        b'T' => {
            let mut out = [b' '; 64];
            critical_section::with(|cs| {
                for (o, l) in out.chunks_mut(16).zip(SCREEN.borrow(cs).borrow().iter()) {
                    o[..l.len()].copy_from_slice(l.as_bytes());
                }
            });
            LIGHTS.fetch_and(!APPROVE_SEEN, SeqCst);
            uart::frame(b'T', &out);
        }
        // What the memories still hold.
        b'L' => {
            let mut out = [0u8; 16];
            for (o, w) in out.chunks_mut(4).zip(memory::left()) {
                o.copy_from_slice(&w.to_le_bytes());
            }
            uart::frame(b'L', &out);
        }
        // Something in the big flash.
        b'G' => {
            memory::soil_big();
            uart::frame(b'G', &[]);
        }
        b'R' => cortex_m::peripheral::SCB::sys_reset(),
        // Broken flash rules, writes, deepest stack, lights.
        b'I' => {
            let mut out = [0u8; 16];
            for (o, w) in out.chunks_mut(4).zip([
                hold().refused,
                hold().writes,
                stack_used(),
                u32::from(LIGHTS.load(SeqCst)) | u32::from(DEBUG.load(SeqCst)) << 8,
            ]) {
                o.copy_from_slice(&w.to_le_bytes());
            }
            uart::frame(b'I', &out);
        }
        _ => {}
    }
}

/// `host` isn't running yet: a wipe is going on, before the start is over.
static HOST_RUNS: AtomicBool = AtomicBool::new(false);
static WIPE_TOLD: AtomicBool = AtomicBool::new(false);

/// Then the host gets a `W`, and its simple requests are answered from here.
fn serve_during_wipe() {
    if HOST_RUNS.load(SeqCst) {
        return;
    }
    if !WIPE_TOLD.swap(true, SeqCst) {
        drain();
        uart::frame(b'W', &[]);
    }
    simple_frame();
}

/// A restart in the middle of a command loses the rest of it, as on USB.
fn drain() {
    let mut quiet = Instant::now();
    while quiet.elapsed().as_millis() < 20 {
        if uart::try_get().is_some() {
            quiet = Instant::now();
        }
    }
}

/// Take one simple request, if one has begun to come in.  `true`: it was
/// the plug being pulled, for the caller to do.
fn simple_frame() -> bool {
    let get = || loop {
        if let Some(b) = uart::try_get() {
            return b;
        }
    };
    if let Some(kind) = uart::try_get() {
        let n = usize::from(u16::from_le_bytes([get(), get()]));
        let mut data = [0; 8];
        for b in &mut data[..n] {
            *b = get();
        }
        if kind == b'S' {
            return true;
        }
        simple(kind, &data[..n]);
    }
    false
}

/// The session is over: the applets start over.
async fn replug() {
    use pico2hsm_firmware::{APDU_EPOCH, SESSION_EPOCH};
    APDU_EPOCH.store(SESSION_EPOCH.load(SeqCst), SeqCst);
    run::post_apdu(&[]).await;
    drop(run::response().await);
    uart::frame(b'S', &[]);
}

/// The host's side of USB: one command, one answer.
#[embassy_executor::task]
async fn host() {
    use pico2hsm_firmware::{bump_session_epoch, APDU_EPOCH, SESSION_EPOCH};
    static BUF: StaticCell<[u8; 4200]> = StaticCell::new();
    let buf = BUF.init([0; 4200]);
    loop {
        let kind = get().await;
        let n = usize::from(u16::from_le_bytes([get().await, get().await]));
        for b in &mut buf[..n] {
            *b = get().await;
        }
        let data = &buf[..n];
        match kind {
            // `V`: what a USB reader gets as PC_to_RDR_Secure.  The answer is
            // bError, then what a response would hold.
            b'A' | b'V' => {
                let asked = if kind == b'V' {
                    pin_pad::from_secure(data)
                } else {
                    None
                };
                if kind == b'V' && asked.is_none() {
                    uart::frame(b'V', &[10]);
                    continue;
                }
                APDU_EPOCH.store(SESSION_EPOCH.load(SeqCst), SeqCst);
                run::post_apdu(asked.as_ref().map_or(data, |a| &a[..])).await;
                // A person may do something while the command waits.
                let mut unplugged = false;
                let r = loop {
                    let wait = embassy_time::Duration::from_millis(1);
                    if let Ok(r) = embassy_time::with_timeout(wait, run::response()).await {
                        break r;
                    }
                    if simple_frame() {
                        // Unplugged while it waits: the command has to end.
                        unplugged = true;
                        bump_session_epoch();
                    }
                };
                if unplugged {
                    drop(r);
                    replug().await;
                    continue;
                }
                if kind == b'A' {
                    uart::frame(b'A', &r);
                    continue;
                }
                let sw = r.last_chunk().map_or(0x6F00, |b| u16::from_be_bytes(*b));
                match pin_pad::to_secure(sw) {
                    Ok(sw) => uart::frame(b'V', &[0, (sw >> 8) as u8, sw as u8]),
                    Err(error) => uart::frame(b'V', &[error]),
                }
            }
            // Unplugged and plugged in again, power staying on.
            b'S' => {
                bump_session_epoch();
                replug().await;
            }
            _ => simple(kind, data),
        }
    }
}

/// The board's serial port, looked at instead of waited for.  Bytes come in
/// no faster than at 115200 baud, as on the board, which has no way to ask
/// the other side to wait.
#[cfg(feature = "serial-cli")]
#[embassy_executor::task]
async fn terminal() {
    use pico2hsm_firmware::port::serial;
    const PER_MS: u32 = 12;
    loop {
        for _ in 0..PER_MS {
            // The next byte is often close.
            let Some(b) = (0..100).find_map(|_| uart::get_from(uart::TERMINAL)) else {
                break;
            };
            serial::received(b);
        }
        while uart::has_room(uart::TERMINAL) {
            let Some(b) = serial::next_to_send() else {
                break;
            };
            uart::put_to(uart::TERMINAL, b);
        }
        Timer::after_millis(1).await;
    }
}

#[embassy_executor::task]
async fn feeder() {
    run::feeder().await
}

// ─── Start ───────────────────────────────────────────────────────────────────

static ABOVE: InterruptExecutor = InterruptExecutor::new();
/// An interrupt of the board that nothing uses.
const ABOVE_IRQ: Irq = Irq(60);

#[derive(Clone, Copy)]
struct Irq(u16);
// SAFETY: a valid number on this machine.
unsafe impl cortex_m::interrupt::InterruptNumber for Irq {
    fn number(self) -> u16 {
        self.0
    }
}

extern "C" {
    static _stack_end: u8;
    static _stack_start: u8;
}
const PAINT: u32 = 0xC1C1_C1C1;

#[inline(never)]
fn paint_stack() {
    let here = cortex_m::register::msp::read() - 256;
    let mut at = core::ptr::addr_of!(_stack_end) as u32;
    while at < here {
        // SAFETY: free stack below this function's frame.
        unsafe { (at as *mut u32).write_volatile(PAINT) };
        at += 4;
    }
}

fn stack_used() -> u32 {
    let end = core::ptr::addr_of!(_stack_start) as u32;
    let mut at = core::ptr::addr_of!(_stack_end) as u32;
    // SAFETY: the stack's own memory.
    while at < end && unsafe { (at as *const u32).read_volatile() } == PAINT {
        at += 4;
    }
    end - at
}

#[entry]
fn main() -> ! {
    paint_stack();
    uart::init();
    hold().boots += 1;
    time::init();
    // What the loader does before the firmware starts.
    assert!(image::self_test());
    let loaded = install::start(&RamFlash, &KEYS, &mut || {}, &mut || {});
    let version = loaded.map_or(0, |h| h.security_version());

    pico2hsm_firmware::port::install(&Emulated);
    static F: StaticCell<Front> = StaticCell::new();
    static G: StaticCell<Big> = StaticCell::new();
    panel::install(F.init(Front(Default::default())));
    static A: StaticCell<Eeprom> = StaticCell::new();
    static B: StaticCell<Eeprom> = StaticCell::new();
    static S: StaticCell<NoSecureChip> = StaticCell::new();
    let mut key = Zeroizing::new([0x5A; 32]);
    key[..4].copy_from_slice(&hold().device.to_le_bytes());
    let device = run::boot(Parts {
        flash: &RamFlash,
        chip_a: Wires(A.init(Eeprom::new(0))),
        chip_b: Wires(B.init(Eeprom::new(1))),
        secure_chip: ChipWires(S.init(NoSecureChip)),
        bulk: Some(G.init(Big(0))),
        hardware_key: Some(key),
    });
    hold().by_watchdog = 0;
    drain();
    HOST_RUNS.store(true, SeqCst);
    uart::frame(b'U', &version.to_le_bytes());
    let above = ABOVE.start(ABOVE_IRQ);
    above.spawn(feeder().expect("task"));
    above.spawn(host().expect("task"));
    #[cfg(feature = "serial-cli")]
    above.spawn(terminal().expect("task"));
    device.serve()
}

#[exception]
unsafe fn DefaultHandler(irq: i16) {
    if irq == ABOVE_IRQ.0 as i16 {
        // SAFETY: this is the executor's own interrupt.
        unsafe { ABOVE.on_interrupt() }
    } else {
        dead("interrupt");
    }
}

#[exception]
unsafe fn HardFault(f: &cortex_m_rt::ExceptionFrame) -> ! {
    use core::fmt::Write;
    let mut s = Text;
    let _ = write!(s, "hard fault at {:08x}", f.pc());
    dead("")
}

struct Text;
impl core::fmt::Write for Text {
    fn write_str(&mut self, s: &str) -> core::fmt::Result {
        uart::frame(b'!', s.as_bytes());
        Ok(())
    }
}

fn dead(why: &str) -> ! {
    uart::frame(b'!', why.as_bytes());
    uart::frame(b'X', &[]);
    loop {
        cortex_m::interrupt::disable();
        cortex_m::asm::wfi();
    }
}

#[panic_handler]
fn panic(info: &core::panic::PanicInfo<'_>) -> ! {
    use core::fmt::Write;
    let _ = write!(Text, "{info}");
    dead("")
}

defmt::timestamp!("{=u64:us}", embassy_time::Instant::now().as_micros());

#[defmt::panic_handler]
fn defmt_panic() -> ! {
    dead("defmt panic")
}
