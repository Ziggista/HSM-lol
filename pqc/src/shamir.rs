//! T-of-N split of a 32-byte secret (the DKEK): Shamir's scheme over
//! GF(2^8), the AES field, with constant-time arithmetic.
//!
//! A share on the wire ([`SHARE_LEN`] = 56 bytes):
//!
//! ```text
//! "P2KS" | version 1 | set id (4) | T | N | x | y (32) | KCV (8) | check (4)
//! ```
//!
//! KCV is SHA-256(DKEK)[0..8], which every key backup already shows in
//! clear; it proves the shares were put together correctly.  `check` is
//! SHA-256 of the rest, cut to 4 bytes, and only catches typing errors.
//!
//! A share is secret and is not encrypted: T of them give the DKEK.

use sha2::{Digest, Sha256};
use subtle::ConstantTimeEq;
use zeroize::{Zeroize, Zeroizing};

pub const SECRET_LEN: usize = 32;
pub const SHARE_LEN: usize = 56;
pub const KCV_LEN: usize = 8;
pub const MIN_THRESHOLD: u8 = 2;
pub const MAX_SHARES: u8 = 8;

const MAGIC: [u8; 4] = *b"P2KS";
const VERSION: u8 = 1;
const MAX_T: usize = MAX_SHARES as usize;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Error {
    /// T or N out of range (2 <= T <= N <= 8).
    BadParameters,
    /// Not a share, or damaged.
    BadShare,
    /// The share is from another split.
    WrongSet,
    /// This share was already given.
    Duplicate,
    /// This share was already issued.
    AlreadyIssued,
    /// The shares don't give the secret they name.
    WrongSecret,
}

/// GF(2^8) product modulo x^8+x^4+x^3+x+1, without secret-dependent
/// branches or table lookups.
fn mul(mut a: u8, mut b: u8) -> u8 {
    let mut p = 0u8;
    for _ in 0..8 {
        p ^= a & (b & 1).wrapping_neg();
        let carry = (a >> 7).wrapping_neg();
        a = (a << 1) ^ (0x1B & carry);
        b >>= 1;
    }
    p
}

/// a^254 = a^-1 (0 for 0).
fn inv(a: u8) -> u8 {
    let mut r = 1u8;
    let mut sq = a;
    for _ in 0..7 {
        sq = mul(sq, sq);
        r = mul(r, sq);
    }
    r
}

pub fn kcv(secret: &[u8; SECRET_LEN]) -> [u8; KCV_LEN] {
    let mut out = [0u8; KCV_LEN];
    out.copy_from_slice(&Sha256::digest(secret)[..KCV_LEN]);
    out
}

fn check(share: &[u8]) -> [u8; 4] {
    let mut out = [0u8; 4];
    out.copy_from_slice(&Sha256::digest(&share[..SHARE_LEN - 4])[..4]);
    out
}

/// A split in progress.  Holds the polynomial until every share has been
/// issued, each at most once; wiped on drop.
pub struct Dealer {
    threshold: u8,
    shares: u8,
    set: [u8; 4],
    kcv: [u8; KCV_LEN],
    /// coefficients[0] is the secret.
    coefficients: Zeroizing<[[u8; SECRET_LEN]; MAX_T]>,
    issued: u8,
}

impl Dealer {
    /// Split `secret`.  `random` must fill its buffer from a CSPRNG.
    pub fn new(
        secret: &[u8; SECRET_LEN],
        threshold: u8,
        shares: u8,
        random: &mut dyn FnMut(&mut [u8]),
    ) -> Result<Self, Error> {
        if !(MIN_THRESHOLD..=MAX_SHARES).contains(&threshold)
            || !(threshold..=MAX_SHARES).contains(&shares)
        {
            return Err(Error::BadParameters);
        }
        let mut coefficients = Zeroizing::new([[0u8; SECRET_LEN]; MAX_T]);
        coefficients[0] = *secret;
        for c in &mut coefficients[1..threshold as usize] {
            random(c);
        }
        let mut set = [0u8; 4];
        random(&mut set);
        Ok(Dealer {
            threshold,
            shares,
            set,
            kcv: kcv(secret),
            coefficients,
            issued: 0,
        })
    }

    /// Share number `x` (1..=N), once.
    pub fn issue(&mut self, x: u8) -> Result<Zeroizing<[u8; SHARE_LEN]>, Error> {
        if x == 0 || x > self.shares {
            return Err(Error::BadParameters);
        }
        let bit = 1u8 << (x - 1);
        if self.issued & bit != 0 {
            return Err(Error::AlreadyIssued);
        }
        self.issued |= bit;
        let mut s = Zeroizing::new([0u8; SHARE_LEN]);
        s[..4].copy_from_slice(&MAGIC);
        s[4] = VERSION;
        s[5..9].copy_from_slice(&self.set);
        s[9] = self.threshold;
        s[10] = self.shares;
        s[11] = x;
        for i in 0..SECRET_LEN {
            // Horner, highest coefficient first.
            let y = self.coefficients[..self.threshold as usize]
                .iter()
                .rev()
                .fold(0u8, |acc, c| mul(acc, x) ^ c[i]);
            s[12 + i] = y;
        }
        s[44..52].copy_from_slice(&self.kcv);
        let c = check(&s[..]);
        s[52..].copy_from_slice(&c);
        Ok(s)
    }

    /// Whether every share has been issued.
    pub fn finished(&self) -> bool {
        self.issued.count_ones() == u32::from(self.shares)
    }
}

/// What [`Collector::add`] did.
pub enum Progress {
    /// Still to come: this many shares.
    Missing(u8),
    /// The secret, checked against its KCV.
    Done(Zeroizing<[u8; SECRET_LEN]>),
}

/// Collects T shares of one split; wiped on drop.
#[derive(Default)]
pub struct Collector {
    /// `set | T | N | KCV` of the first share.
    head: Option<([u8; 6], [u8; KCV_LEN])>,
    x: [u8; MAX_T],
    y: Zeroizing<[[u8; SECRET_LEN]; MAX_T]>,
    count: usize,
}

impl Collector {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn count(&self) -> u8 {
        self.count as u8
    }

    /// Forget everything.
    pub fn reset(&mut self) {
        self.head = None;
        self.x = [0; MAX_T];
        self.y.zeroize();
        self.count = 0;
    }

    /// Add a share.  A refused share changes nothing, except that shares
    /// that give a wrong secret are all dropped.
    pub fn add(&mut self, share: &[u8]) -> Result<Progress, Error> {
        if share.len() != SHARE_LEN
            || share[..4] != MAGIC
            || share[4] != VERSION
            || !bool::from(check(share).ct_eq(&share[52..]))
        {
            return Err(Error::BadShare);
        }
        let (t, n, x) = (share[9], share[10], share[11]);
        if !(MIN_THRESHOLD..=MAX_SHARES).contains(&t)
            || !(t..=MAX_SHARES).contains(&n)
            || x == 0
            || x > n
        {
            return Err(Error::BadShare);
        }
        let mut head = ([0u8; 6], [0u8; KCV_LEN]);
        head.0.copy_from_slice(&share[5..11]);
        head.1.copy_from_slice(&share[44..52]);
        match self.head {
            Some(h) if h != head => return Err(Error::WrongSet),
            _ => self.head = Some(head),
        }
        if self.x[..self.count].contains(&x) {
            return Err(Error::Duplicate);
        }
        self.x[self.count] = x;
        self.y[self.count].copy_from_slice(&share[12..44]);
        self.count += 1;
        if self.count < t as usize {
            return Ok(Progress::Missing(t - self.count as u8));
        }
        let secret = self.interpolate();
        let good = bool::from(kcv(&secret).ct_eq(&head.1));
        self.reset();
        if good {
            Ok(Progress::Done(secret))
        } else {
            Err(Error::WrongSecret)
        }
    }

    /// The polynomial's value at 0 (Lagrange).  The x are public.
    fn interpolate(&self) -> Zeroizing<[u8; SECRET_LEN]> {
        let xs = &self.x[..self.count];
        let mut out = Zeroizing::new([0u8; SECRET_LEN]);
        for (i, &xi) in xs.iter().enumerate() {
            let mut l = 1u8;
            for (j, &xj) in xs.iter().enumerate() {
                if i != j {
                    l = mul(l, mul(xj, inv(xj ^ xi)));
                }
            }
            for (o, y) in out.iter_mut().zip(&self.y[i]) {
                *o ^= mul(*y, l);
            }
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rng() -> impl FnMut(&mut [u8]) {
        let mut ctr = 0u64;
        move |b: &mut [u8]| {
            for c in b.chunks_mut(32) {
                ctr += 1;
                c.copy_from_slice(&Sha256::digest(ctr.to_be_bytes())[..c.len()]);
            }
        }
    }

    #[test]
    fn field() {
        assert_eq!(mul(0x57, 0x83), 0xC1); // FIPS 197 section 4.2
        for a in 1..=255u8 {
            assert_eq!(mul(a, inv(a)), 1);
        }
    }

    fn collect(shares: &[&[u8]]) -> Result<Progress, Error> {
        let mut c = Collector::new();
        let mut last = Err(Error::BadShare);
        for s in shares {
            last = Ok(c.add(s)?);
        }
        last
    }

    #[test]
    fn every_quorum_restores_and_fewer_do_not() {
        let secret = [0x5Au8; 32];
        for t in 2..=5u8 {
            for n in t..=6u8 {
                let mut d = Dealer::new(&secret, t, n, &mut rng()).unwrap();
                let s: Vec<_> = (1..=n).map(|x| d.issue(x).unwrap()).collect();
                assert!(d.finished());
                for mask in 1u32..1 << n {
                    let pick: Vec<&[u8]> = (0..n as usize)
                        .filter(|i| mask >> i & 1 == 1)
                        .map(|i| &s[i][..])
                        .collect();
                    match pick.len().cmp(&(t as usize)) {
                        core::cmp::Ordering::Less => match collect(&pick).unwrap() {
                            Progress::Missing(m) => assert_eq!(m as usize, t as usize - pick.len()),
                            Progress::Done(_) => panic!("too few shares were enough"),
                        },
                        core::cmp::Ordering::Equal => match collect(&pick).unwrap() {
                            Progress::Done(x) => assert_eq!(*x, secret),
                            Progress::Missing(_) => panic!("quorum not enough"),
                        },
                        core::cmp::Ordering::Greater => {}
                    }
                }
            }
        }
    }

    #[test]
    fn refusals() {
        let mut r = rng();
        for (t, n) in [(0, 3), (1, 3), (4, 3), (2, 9)] {
            assert!(matches!(
                Dealer::new(&[1; 32], t, n, &mut r),
                Err(Error::BadParameters)
            ));
        }
        let mut a = Dealer::new(&[1; 32], 2, 3, &mut r).unwrap();
        let mut b = Dealer::new(&[1; 32], 2, 3, &mut r).unwrap();
        let a1 = a.issue(1).unwrap();
        assert_eq!(a.issue(1).unwrap_err(), Error::AlreadyIssued);
        assert_eq!(a.issue(4).unwrap_err(), Error::BadParameters);
        let b2 = b.issue(2).unwrap();

        let mut c = Collector::new();
        assert!(c.add(&a1[..]).is_ok());
        assert!(matches!(c.add(&a1[..]), Err(Error::Duplicate)));
        assert!(matches!(c.add(&b2[..]), Err(Error::WrongSet)));
        let mut damaged = *a.issue(2).unwrap();
        damaged[20] ^= 1;
        assert!(matches!(c.add(&damaged), Err(Error::BadShare)));
        // A forged share with a correct checksum still can't pass the KCV.
        let fixed = check(&damaged);
        damaged[52..].copy_from_slice(&fixed);
        assert!(matches!(c.add(&damaged), Err(Error::WrongSecret)));
        assert_eq!(c.count(), 0);
    }

    #[test]
    fn one_share_is_independent_of_the_secret() {
        // With the same randomness, secrets s and s' give shares that
        // differ by s ^ s': one share alone fits every secret equally.
        let mut a = Dealer::new(&[0; 32], 2, 3, &mut rng()).unwrap();
        let mut b = Dealer::new(&[0xFF; 32], 2, 3, &mut rng()).unwrap();
        let (x, y) = (a.issue(1).unwrap(), b.issue(1).unwrap());
        assert!((12..44).all(|i| x[i] ^ y[i] == 0xFF));
    }
}
