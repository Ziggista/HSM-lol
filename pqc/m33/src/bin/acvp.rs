//! Runs every NIST ACVP vector for ML-DSA-65 that applies (see
//! ../tests/vectors/trim.py) on an emulated Cortex-M33 and prints one line
//! each: the evidence that the device build, not just the host's, is right.
#![no_std]
#![no_main]
use cortex_m_rt::entry;
use cortex_m_semihosting::{debug, hprintln};
use panic_semihosting as _;
use pico2hsm_pqc::mldsa::*;

static VECTORS: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/vectors.bin"));

struct Reader(&'static [u8]);
impl Reader {
    fn take(&mut self, n: usize) -> &'static [u8] {
        let (a, b) = self.0.split_at(n);
        self.0 = b;
        a
    }
    fn u32(&mut self) -> u32 {
        u32::from_le_bytes(self.take(4).try_into().unwrap())
    }
    fn field(&mut self) -> &'static [u8] {
        let n = self.u32() as usize;
        self.take(n)
    }
    fn message(&mut self) -> Message<'static> {
        let (msg, ctx, mu) = (self.field(), self.field(), self.field());
        match mu.try_into() {
            Ok(mu) => Message::ExternalMu(mu),
            Err(_) => Message::Pure { msg, ctx },
        }
    }
}

static mut BUFFER: [u8; SIG_LEN] = [0; SIG_LEN];

#[entry]
fn main() -> ! {
    #[allow(static_mut_refs)]
    let buf = unsafe { &mut BUFFER };
    let mut r = Reader(VECTORS);
    let (mut count, mut failed) = ([0u32; 3], 0);
    while !r.0.is_empty() {
        let kind = r.take(1)[0] as usize;
        let id = r.u32();
        let expected = r.take(1)[0] == 1;
        let ok = match kind {
            0 => {
                let pk: &mut [u8; PK_LEN] = (&mut buf[..PK_LEN]).try_into().unwrap();
                public_key(r.field().try_into().unwrap(), pk).unwrap();
                pk[..] == *r.field()
            }
            1 => {
                let seed = r.field().try_into().unwrap();
                let message = r.message();
                let rnd = r.field().try_into().unwrap_or(&[0; 32]);
                sign(seed, message, rnd, buf).unwrap();
                buf[..] == *r.field()
            }
            _ => {
                let pk = r.field().try_into().unwrap();
                let message = r.message();
                verify(pk, message, r.field().try_into().unwrap()) == expected
            }
        };
        count[kind] += 1;
        failed += u32::from(!ok);
        let name = ["keyGen", "sigGen", "sigVer"][kind];
        hprintln!("{} tcId {}: {}", name, id, if ok { "pass" } else { "FAIL" });
    }
    hprintln!(
        "ML-DSA-65 on Cortex-M33: keyGen {}, sigGen {}, sigVer {}, failed {}",
        count[0],
        count[1],
        count[2],
        failed
    );
    debug::exit(if failed == 0 {
        debug::EXIT_SUCCESS
    } else {
        debug::EXIT_FAILURE
    });
    loop {}
}
