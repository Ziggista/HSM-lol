//! Runs every NIST ACVP vector for ML-DSA and ML-KEM that applies (see
//! ../tests/vectors/trim.py) on an emulated Cortex-M33 and prints one line
//! each: the evidence that the device build, not just the host's, is right.
#![no_std]
#![no_main]
use cortex_m_rt::entry;
use cortex_m_semihosting::{debug, hprintln};
use panic_semihosting as _;
use pico2hsm_pqc::{mldsa, mlkem};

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
    fn message(&mut self) -> mldsa::Message<'static> {
        let (msg, ctx, mu) = (self.field(), self.field(), self.field());
        match mu.try_into() {
            Ok(mu) => mldsa::Message::ExternalMu(mu),
            Err(_) => mldsa::Message::Pure { msg, ctx },
        }
    }
}

static mut BUFFER: [u8; mldsa::MAX_SIG_LEN] = [0; mldsa::MAX_SIG_LEN];

fn sign_or_verify(
    set: mldsa::Set,
    kind: usize,
    expected: bool,
    r: &mut Reader,
    buf: &mut [u8],
) -> bool {
    match kind {
        0 => {
            let pk = &mut buf[..set.pk_len()];
            mldsa::public_key(set, r.field().try_into().unwrap(), pk).unwrap();
            pk[..] == *r.field()
        }
        1 => {
            let sig = &mut buf[..set.sig_len()];
            let seed = r.field().try_into().unwrap();
            let message = r.message();
            let rnd = r.field().try_into().unwrap_or(&[0; 32]);
            mldsa::sign(set, seed, message, rnd, sig).unwrap();
            sig[..] == *r.field()
        }
        _ => {
            let pk = r.field();
            let message = r.message();
            mldsa::verify(set, pk, message, r.field()) == expected
        }
    }
}

fn kem(set: mlkem::Set, kind: usize, expected: bool, r: &mut Reader, buf: &mut [u8]) -> bool {
    let seed = |r: &mut Reader| {
        let mut s = [0u8; 64];
        s[..32].copy_from_slice(r.field());
        s[32..].copy_from_slice(r.field());
        s
    };
    match kind {
        0 => {
            let ek = &mut buf[..set.ek_len()];
            mlkem::public_key(set, &seed(r), ek).unwrap();
            ek[..] == *r.field()
        }
        1 => {
            let ct = &mut buf[..set.ct_len()];
            let ek = r.field();
            let k = mlkem::encapsulate(set, ek, r.field().try_into().unwrap(), ct).unwrap();
            // Both fields have to be read, whatever the first gives.
            let same = ct[..] == *r.field();
            k[..] == *r.field() && same
        }
        2 => {
            let k = mlkem::decapsulate(set, &seed(r), r.field()).unwrap();
            k[..] == *r.field()
        }
        _ => mlkem::check_public_key(set, r.field()).is_ok() == expected,
    }
}

#[entry]
fn main() -> ! {
    #[allow(static_mut_refs)]
    let buf = unsafe { &mut BUFFER };
    let mut r = Reader(VECTORS);
    let (mut count, mut failed) = ([[0u32; 4]; 4], 0);
    while !r.0.is_empty() {
        let set = r.take(1)[0] as usize;
        let kind = r.take(1)[0] as usize;
        let id = r.u32();
        let expected = r.take(1)[0] == 1;
        let (set_name, ok) = if set < 2 {
            let s = mldsa::Set::ALL[set];
            (s.name(), sign_or_verify(s, kind, expected, &mut r, buf))
        } else {
            let s = mlkem::Set::ALL[set - 2];
            (s.name(), kem(s, kind, expected, &mut r, buf))
        };
        count[set][kind] += 1;
        failed += u32::from(!ok);
        let name = if set < 2 {
            ["keyGen", "sigGen", "sigVer", ""][kind]
        } else {
            ["keyGen", "encap", "decap", "ekCheck"][kind]
        };
        hprintln!(
            "{} {} tcId {}: {}",
            set_name,
            name,
            id,
            if ok { "pass" } else { "FAIL" }
        );
    }
    for (i, s) in mldsa::Set::ALL.iter().enumerate() {
        let c = count[i];
        hprintln!(
            "{} on Cortex-M33: keyGen {}, sigGen {}, sigVer {}",
            s.name(),
            c[0],
            c[1],
            c[2]
        );
    }
    for (i, s) in mlkem::Set::ALL.iter().enumerate() {
        let c = count[2 + i];
        hprintln!(
            "{} on Cortex-M33: keyGen {}, encap {}, decap {}, ekCheck {}",
            s.name(),
            c[0],
            c[1],
            c[2],
            c[3]
        );
    }
    hprintln!("failed {}", failed);
    debug::exit(if failed == 0 {
        debug::EXIT_SUCCESS
    } else {
        debug::EXIT_FAILURE
    });
    loop {}
}
