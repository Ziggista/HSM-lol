//! Runs ML-DSA-65 on an emulated Cortex-M33 (the RP2350's core): a check
//! against the host's result, and the peak stack of each operation.
#![no_std]
#![no_main]
use cortex_m_rt::entry;
use cortex_m_semihosting::{debug, hprintln};
use panic_semihosting as _;
use pico2hsm_pqc::{mldsa::*, shamir::*};

const PAINT: u32 = 0xC1C1_C1C1;
const BYTES: usize = 90 * 1024;

/// Keeps `f`'s buffers out of `stack_of`'s own frame, where they would
/// not be counted.
#[inline(never)]
fn call(f: impl FnOnce()) {
    f()
}

/// Peak stack of `f` below this frame: paint, run, look.
#[inline(never)]
fn stack_of(f: impl FnOnce()) -> usize {
    let sp = cortex_m::register::msp::read() as usize;
    let top = sp - 256;
    let base = top - BYTES;
    for a in (base..top).step_by(4) {
        unsafe { (a as *mut u32).write_volatile(PAINT) }
    }
    call(f);
    let untouched = (base..top)
        .step_by(4)
        .take_while(|&a| unsafe { (a as *const u32).read_volatile() } == PAINT)
        .count()
        * 4;
    assert!(untouched > 0);
    BYTES - untouched + 256
}

static mut PK: [u8; PK_LEN] = [0; PK_LEN];
static mut SIG: [u8; SIG_LEN] = [0; SIG_LEN];

#[entry]
fn main() -> ! {
    let seed = [7u8; 32];
    let msg = b"pico2hsm";
    #[allow(static_mut_refs)]
    let (pk, sig) = unsafe { (&mut PK, &mut SIG) };
    let k = stack_of(|| public_key(&seed, pk).unwrap());
    let s = stack_of(|| sign(&seed, Message::Pure { msg, ctx: b"" }, &[0; 32], sig).unwrap());
    let v = stack_of(|| assert!(verify(pk, Message::Pure { msg, ctx: b"" }, sig)));
    let d = stack_of(|| {
        let mut n = 0u8;
        let mut d = Dealer::new(&seed, 2, 3, &mut |b| {
            b.fill_with(|| {
                n = n.wrapping_add(41);
                n
            })
        })
        .unwrap();
        let (a, b) = (d.issue(1).unwrap(), d.issue(3).unwrap());
        let mut c = Collector::new();
        assert!(c.add(&a[..]).is_ok());
        assert!(matches!(c.add(&b[..]), Ok(Progress::Done(x)) if *x == seed));
    });
    hprintln!(
        "stack bytes: public_key={} sign+verify={} verify={} split+restore={}",
        k,
        s,
        v,
        d
    );
    let sum = |b: &[u8]| {
        b.iter().fold(0xcbf2_9ce4_8422_2325u64, |h, x| {
            (h ^ *x as u64).wrapping_mul(0x100_0000_01b3)
        })
    };
    hprintln!("fnv pk={:016x} sig={:016x}", sum(pk), sum(sig));
    debug::exit(debug::EXIT_SUCCESS);
    loop {}
}
