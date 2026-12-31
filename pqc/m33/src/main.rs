//! Runs ML-DSA and ML-KEM on an emulated Cortex-M33 (the RP2350's core): a check
//! against the host's result, and the peak stack of each operation.
#![no_std]
#![no_main]
use cortex_m_rt::entry;
use cortex_m_semihosting::{debug, hprintln};
use panic_semihosting as _;
use pico2hsm_pqc::{mldsa, mlkem, shamir::*};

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

static mut A: [u8; mldsa::MAX_PK_LEN] = [0; mldsa::MAX_PK_LEN];
static mut B: [u8; mldsa::MAX_SIG_LEN] = [0; mldsa::MAX_SIG_LEN];

fn sum(b: &[u8]) -> u64 {
    b.iter().fold(0xcbf2_9ce4_8422_2325u64, |h, x| {
        (h ^ *x as u64).wrapping_mul(0x100_0000_01b3)
    })
}

#[entry]
fn main() -> ! {
    let seed = [7u8; 32];
    let message = mldsa::Message::Pure {
        msg: b"pico2hsm",
        ctx: b"",
    };
    #[allow(static_mut_refs)]
    let (a, b) = unsafe { (&mut A, &mut B) };
    for set in mldsa::Set::ALL {
        let (pk, sig) = (&mut a[..set.pk_len()], &mut b[..set.sig_len()]);
        let k = stack_of(|| mldsa::public_key(set, &seed, pk).unwrap());
        let s = stack_of(|| mldsa::sign(set, &seed, message, &[0; 32], sig).unwrap());
        let v = stack_of(|| assert!(mldsa::verify(set, pk, message, sig)));
        hprintln!(
            "{} stack bytes: public_key={} sign+verify={} verify={}",
            set.name(),
            k,
            s,
            v
        );
        hprintln!(
            "{}: fnv pk={:016x} sig={:016x}",
            set.name(),
            sum(pk),
            sum(sig)
        );
    }
    for set in mlkem::Set::ALL {
        let (ek, ct) = (&mut a[..set.ek_len()], &mut b[..set.ct_len()]);
        let mut secret = [0u8; 32];
        let k = stack_of(|| mlkem::public_key(set, &[7; 64], ek).unwrap());
        let e = stack_of(|| secret = *mlkem::encapsulate(set, ek, &[9; 32], ct).unwrap());
        let d = stack_of(|| assert!(*mlkem::decapsulate(set, &[7; 64], ct).unwrap() == secret));
        hprintln!(
            "{} stack bytes: public_key={} encapsulate={} decapsulate={}",
            set.name(),
            k,
            e,
            d
        );
        hprintln!(
            "{}: fnv ek={:016x} ct={:016x} k={:016x}",
            set.name(),
            sum(ek),
            sum(ct),
            sum(&secret)
        );
    }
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
    hprintln!("split+restore stack bytes: {}", d);
    debug::exit(debug::EXIT_SUCCESS);
    loop {}
}
