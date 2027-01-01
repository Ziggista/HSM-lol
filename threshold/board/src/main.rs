//! Runs one box's part of a signing session, or of the making of a key, on an emulated Cortex-M7, compares each answer with the PC's, and prints the
//! memory and the instructions that each step takes. The emulator counts instructions, not time.
#![no_std]
#![no_main]
use core::future::Future;
use core::pin::{pin, Pin};
use core::task::{Context, Poll, Waker};
use cortex_m_semihosting::{debug, hprintln};
use pico2hsm_threshold::{keygen, sign, Abort, Bench, Device, Link, Share, Show, Want, CHUNK, SHARE, SPACE};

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

struct Board {
    draws: &'static [u8],
}
impl Device for Board {
    fn random(&mut self, out: &mut [u8]) {
        out.copy_from_slice(&self.draws[..out.len()]);
        self.draws = &self.draws[64..];
    }
    fn message(&mut self, _: &[u8]) {}
    fn show(&mut self, _: &Show<'_>) {}
    fn bench(&mut self, f: &mut dyn FnMut(&mut Bench)) {
        const EMPTY: Bench = Bench::new();
        f(&mut { EMPTY });
    }
}

fn part<'a>(tape: &'a [u8], at: &mut usize) -> &'a [u8] {
    let len = u32::from_le_bytes(tape[*at..*at + 4].try_into().unwrap()) as usize;
    *at += 4 + len;
    &tape[*at - len..*at]
}

/// Plays the PC's side of a session, and prints what each step takes.
fn play(
    link: &Link,
    mut session: Pin<&mut impl Future<Output = Result<(), Abort>>>,
    tape: &[u8],
    steps: &[&str],
) {
    let kib = |x: usize| x.div_ceil(1024);
    hprintln!(
        "work {} KiB, link {} KiB, session {} bytes, stored share {} bytes",
        kib(SPACE * 8),
        kib(size_of::<Link>()),
        size_of_val(&*session),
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
            if link.push(&request[..n]) {
                request = &request[n..];
            }
            while !ended {
                let before = ticks();
                let end = session.as_mut().poll(&mut Context::from_waker(Waker::noop()));
                longest = longest.max(ticks() - before);
                match (end, link.want()) {
                    (Poll::Ready(end), _) => {
                        assert!(end.is_ok(), "{end:?}");
                        ended = true;
                    }
                    (_, Want::Time) => (),
                    (_, Want::Approval | Want::Record) => link.answer(true),
                    _ => break,
                }
            }
            let n = link.pull(&mut out);
            assert!(out[..n] == reply[..n], "another answer than the PC's");
            reply = &reply[n..];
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
    static mut WORK: [u64; SPACE] = [0; SPACE];
    // SAFETY: the timer registers of the board.
    unsafe {
        TIMER.add(2).write_volatile(u32::MAX);
        TIMER.add(1).write_volatile(u32::MAX);
        TIMER.write_volatile(1);
    }
    static LINK: Shared = Shared(Link::new());
    let (share, rest) = TAPE.split_at(SHARE);
    let (draws, rest) = rest.split_at(192);
    let mut board = Board { draws };
    // A tape without a share is of the making of a key.
    match Share::decode(share) {
        Ok(share) => {
            hprintln!("signing, {} of {}", share.t, share.n);
            let steps = ["handle", "commit", "reveal", "sign"];
            play(&LINK.0, pin!(sign(&LINK.0, &mut board, &share, WORK)), rest, &steps);
        }
        Err(_) => {
            hprintln!("making a key");
            let steps = ["identity", "describe", "round 1", "round 2", "round 3", "round 4", "confirm"];
            play(&LINK.0, pin!(keygen(&LINK.0, &mut board, WORK)), rest, &steps);
        }
    }
    debug::exit(debug::EXIT_SUCCESS);
    loop {}
}

struct Shared(Link);
// SAFETY: one thread and no interrupt uses it.
unsafe impl Sync for Shared {}

#[panic_handler]
fn panic(info: &core::panic::PanicInfo<'_>) -> ! {
    hprintln!("{}", info);
    debug::exit(debug::EXIT_FAILURE);
    loop {}
}
