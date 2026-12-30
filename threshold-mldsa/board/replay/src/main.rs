//! Replays the signer in place 1 on a Cortex-M33 and tests each answer against the PC's. It counts the heap in use,
//! the stack that each step touches, and instructions (QEMU runs one for each nanosecond of its own time).
#![no_std]
#![no_main]
extern crate alloc;

use alloc::boxed::Box;
use alloc::vec::Vec;
use core::alloc::{GlobalAlloc, Layout};
use core::sync::atomic::{AtomicUsize, Ordering::Relaxed};
use cortex_m_semihosting::{debug, hprintln};
use embedded_alloc::LlffHeap;
use rime::{Form, KeyGen, Next, Signer};

static RECORD: &[u8] = include_bytes!("../run/record.dat");
static SEED: &[u8; 32] = include_bytes!("../run/seed.dat");
static TITLE: &str = include_str!("../run/title.txt");

const HEAP: usize = 4 << 20;
#[unsafe(link_section = ".uninit")]
static mut ROOM: core::mem::MaybeUninit<[u8; HEAP]> = core::mem::MaybeUninit::uninit();

struct Counting(LlffHeap);
static NOW: AtomicUsize = AtomicUsize::new(0);
static PEAK: AtomicUsize = AtomicUsize::new(0);
// SAFETY: each call goes to the inner heap unchanged.
unsafe impl GlobalAlloc for Counting {
    unsafe fn alloc(&self, l: Layout) -> *mut u8 {
        let now = NOW.fetch_add(l.size(), Relaxed) + l.size();
        PEAK.fetch_max(now, Relaxed);
        unsafe { self.0.alloc(l) }
    }
    unsafe fn dealloc(&self, p: *mut u8, l: Layout) {
        NOW.fetch_sub(l.size(), Relaxed);
        unsafe { self.0.dealloc(p, l) }
    }
}
#[global_allocator]
static ALLOCATOR: Counting = Counting(LlffHeap::empty());

/// The first of the board's two CMSDK timers, which counts down at 20 MHz: one tick for 50 instructions.
const TIMER: *mut u32 = 0x5000_0000 as *mut u32;
fn ticks() -> u32 {
    // SAFETY: the timer's value register.
    u32::MAX - unsafe { TIMER.add(1).read_volatile() }
}

const PAINT: u32 = 0xa5c3_5a3c;
const DEPTH: usize = 2 << 20;

/// Runs a step, and prints its heap (held before, at the peak, held after), stack and instructions.
#[inline(never)]
fn step<T>(name: &str, f: impl FnOnce() -> T) -> T {
    let sp = cortex_m::register::msp::read() as usize & !3;
    let low = sp - DEPTH;
    for at in (low..sp - 512).step_by(4) {
        // SAFETY: free stack below this frame; the linker leaves nearly 4 MB there.
        unsafe { (at as *mut u32).write_volatile(PAINT) };
    }
    let before = NOW.load(Relaxed);
    PEAK.store(before, Relaxed);
    let start = ticks();
    let value = f();
    let spent = ticks() - start;
    let mut at = low;
    // SAFETY: as above.
    while at < sp && unsafe { (at as *const u32).read_volatile() } == PAINT {
        at += 4;
    }
    let kib = |x: usize| x.div_ceil(1024);
    hprintln!(
        "{:<20} heap {:>4} before {:>4} peak {:>4} after | stack {:>4} | together {:>4} KiB | {:>5} M instr",
        name,
        kib(before),
        kib(PEAK.load(Relaxed)),
        kib(NOW.load(Relaxed)),
        kib(sp - at),
        kib(PEAK.load(Relaxed) + sp - at),
        u64::from(spent) * 50 / 1_000_000
    );
    value
}

struct Tape(usize);
impl Tape {
    fn next(&mut self) -> &'static [u8] {
        let len = u32::from_le_bytes(RECORD[self.0..self.0 + 4].try_into().unwrap()) as usize;
        self.0 += 4 + len;
        &RECORD[self.0 - len..self.0]
    }
    fn fresh<const N: usize>(&mut self) -> [u8; N] {
        self.next().try_into().unwrap()
    }
}

fn keygen(tape: &mut Tape, d: &[u8]) {
    let fresh = tape.fresh();
    let (run, message) = step("keygen start", || {
        let (run, m) = KeyGen::start(SEED, d, &fresh).unwrap_or_else(|_| panic!("refused"));
        (Box::new(run), m)
    });
    assert!(message == tape.next());
    drop(message);
    let mut run = Some(run);
    for name in ["keygen 2", "keygen 3", "keygen 4", "keygen last"] {
        let reply = tape.next();
        let now = run.take().unwrap();
        match step(name, || now.reply(reply).unwrap_or_else(|_| panic!("refused"))) {
            Next::Round(r, m) => {
                assert!(m == tape.next());
                run = Some(r);
            }
            Next::Certified(m) => assert!(m == tape.next()),
        }
    }
}

fn sign(tape: &mut Tape, d: &[u8]) {
    let data = tape.next();
    let s = step("load the share", || Box::new(Signer::recover(SEED, d, data).unwrap_or_else(|_| panic!("refused"))));
    let (offer, commit): ([u8; 48], [u8; 48]) = (tape.fresh(), tape.fresh());
    let (o, _) = s.offer(&offer);
    let request = tape.next();
    let (c, value) = step("commit", || {
        let (c, _, v) = s.commit(o, request, &commit).unwrap_or_else(|_| panic!("refused"));
        (c, v)
    });
    assert!(value == tape.next());
    drop(value);
    let request = tape.next();
    let (gid, set) = (*s.group().gid(), (1u16 << s.group().row().threshold()) - 1);
    let (r, value) = step("reveal", || {
        let q = s.read_reveal(c, request).unwrap_or_else(|_| panic!("refused"));
        s.reveal(q, &gid, set, b"", b"a message for the board").unwrap_or_else(|_| panic!("refused"))
    });
    assert!(value == tape.next());
    drop(value);
    let request = tape.next();
    if s.group().row().form() == Form::Masked {
        let value: Vec<u8> = step("sign", || s.sign(r, request).unwrap_or_else(|_| panic!("refused")));
        assert!(value == tape.next());
    } else {
        let (f, bits) = step("accept bits", || s.flag(r, request).unwrap_or_else(|_| panic!("refused")));
        assert!(bits == tape.next());
        let request = tape.next();
        let value = step("sign", || s.respond_to(f, request).unwrap_or_else(|_| panic!("refused")));
        assert!(value == tape.next());
    }
}

#[cortex_m_rt::entry]
fn main() -> ! {
    // SAFETY: the heap's room is used here alone, and the timer registers are the board's.
    unsafe {
        ALLOCATOR.0.init((&raw mut ROOM) as usize, HEAP);
        TIMER.add(2).write_volatile(u32::MAX);
        TIMER.add(1).write_volatile(u32::MAX);
        TIMER.write_volatile(1);
    }
    hprintln!("\n{}", TITLE);
    let mut tape = Tape(0);
    let d = tape.next();
    keygen(&mut tape, d);
    sign(&mut tape, d);
    assert!(tape.0 == RECORD.len());
    hprintln!("every answer is the PC's");
    debug::exit(debug::EXIT_SUCCESS);
    loop {}
}

#[panic_handler]
fn panic(info: &core::panic::PanicInfo) -> ! {
    hprintln!("{}", info);
    debug::exit(debug::EXIT_FAILURE);
    loop {}
}
