//! Runs one box's part of a signing session, or of the making of a key, on an emulated Cortex-M7, compares each answer with the PC's, and prints the
//! memory and the instructions that each step takes. The emulator counts instructions, not time.
#![no_std]
#![no_main]
use core::cell::Cell;
use cortex_m_semihosting::{debug, hprintln};
use pico2hsm_threshold::{Share, Slot, Status, CHUNK, SHARE};

static TAPE: &[u8] = include_bytes!("../run.dat");

/// A timer of the board, which counts down, and the instructions that the emulator runs for each of its ticks.
const TIMER: *mut u32 = 0x4000_0000 as *mut u32;
const PER_TICK: u64 = 40;
fn ticks() -> u32 {
    // SAFETY: the timer's value register.
    u32::MAX - unsafe { TIMER.add(1).read_volatile() }
}

const PAINT: u32 = 0xa5c3_5a3c;
const DEPTH: usize = 1 << 20;
/// Fills the free stack with a pattern.
fn paint() {
    let sp = cortex_m::register::msp::read() as usize & !3;
    for at in (sp - DEPTH..sp - 256).step_by(4) {
        // SAFETY: free stack below this frame; the linker leaves more than 3 MB there.
        unsafe { (at as *mut u32).write_volatile(PAINT) };
    }
}
/// The bytes of stack that were written since.
fn depth() -> usize {
    let sp = cortex_m::register::msp::read() as usize & !3;
    let mut at = sp - DEPTH;
    // SAFETY: as above.
    while at < sp && unsafe { (at as *const u32).read_volatile() } == PAINT {
        at += 4;
    }
    sp - at
}

fn part<'a>(tape: &'a [u8], at: &mut usize) -> &'a [u8] {
    let len = u32::from_le_bytes(tape[*at..*at + 4].try_into().unwrap()) as usize;
    *at += 4 + len;
    &tape[*at - len..*at]
}

/// Plays the PC's side of a session, and prints what each step takes.
fn play(
    tape: &[u8],
    steps: &[&str],
) {
    let kib = |x: usize| x.div_ceil(1024);
    hprintln!(
        "slot {} KiB, stored share {} bytes",
        kib(size_of::<Slot>()),
        SHARE
    );
    let (mut at, mut ended) = (0, false);
    let mut out = [0; CHUNK];
    for name in steps {
        let (mut request, mut reply) = (part(tape, &mut at), part(tape, &mut at));
        paint();
        let start = ticks();
        let mut longest = 0;
        loop {
            let n = request.len().min(CHUNK);
            let before = Cell::new(ticks());
            let lap = || {
                longest = longest.max(ticks() - before.get());
                before.set(ticks());
            };
            // Output comes first: the box takes no new piece before it has given all.
            let (status, got) = SLOT
                .0
                .exchange(&request[..n], &mut out, {
                    let mut lap = lap;
                    move |_| {
                        lap();
                        true
                    }
                })
                .expect("no failure");
            request = &request[n..];
            assert!(out[..got] == reply[..got], "another answer than the PC's");
            reply = &reply[got..];
            ended = status == Status::Done;
            if request.is_empty() && reply.is_empty() {
                break;
            }
        }
        let m = |x: u32| u64::from(x) * PER_TICK / 1_000_000;
        hprintln!(
            "{:<8} stack {:>3} KiB | {:>5} M instructions, at most {:>4} M at a time",
            name,
            kib(depth()),
            m(ticks() - start),
            m(longest)
        );
    }
    assert!(ended && at == tape.len());
}

#[cortex_m_rt::entry]
fn main() -> ! {
    // SAFETY: the timer registers of the board.
    unsafe {
        TIMER.add(2).write_volatile(u32::MAX);
        TIMER.add(1).write_volatile(u32::MAX);
        TIMER.write_volatile(1);
    }
    let (share, rest) = TAPE.split_at(SHARE);
    let (mut draws, rest) = rest.split_at(192);
    let random = move |out: &mut [u8]| {
        out.copy_from_slice(&draws[..out.len()]);
        draws = &draws[64..];
    };
    // A tape without a share is of the making of a key.
    match Share::decode(share) {
        Ok(share) => {
            hprintln!("signing, {} of {}", share.t, share.n);
            SLOT.0.sign(share, random);
            play(rest, &["handle", "commit", "reveal", "sign"]);
        }
        Err(_) => {
            hprintln!("making a key");
            SLOT.0.keygen(random);
            play(rest, &["identity", "describe", "round 1", "round 2", "round 3", "round 4", "confirm"]);
        }
    }
    debug::exit(debug::EXIT_SUCCESS);
    loop {}
}

struct Shared(Slot);
// SAFETY: one thread and no interrupt uses it.
unsafe impl Sync for Shared {}
static SLOT: Shared = Shared(Slot::new());

#[panic_handler]
fn panic(info: &core::panic::PanicInfo<'_>) -> ! {
    hprintln!("{}", info);
    debug::exit(debug::EXIT_FAILURE);
    loop {}
}
