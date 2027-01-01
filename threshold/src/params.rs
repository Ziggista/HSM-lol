//! The constants of ML-DSA-87 and the rows of Rime's masked form on it, in bound sessions.
use crate::sets::{has, size, Parties, Party};

pub const Q: i32 = 8_380_417;
pub const K: usize = 8;
pub const L: usize = 7;
pub const TAU: usize = 60;
/// Three constants of the key check and the filter on challenges.
pub const SPREAD: i128 = 208_860;
pub const CAP: i64 = 5;
pub const FILTER: i64 = 3042;
/// The byte that names the suite (masked, ML-DSA-87, bound sessions) in a group description.
pub const SUITE: u8 = 3 + 128;

/// Bytes of an identity key, of a signature under it, of an encapsulation key and its ciphertext.
pub const IDENTITY: usize = 2592;
pub const SIGNATURE: usize = 4627;
pub const KEM: usize = 1568;
/// Bytes of one attempt's part of a commitment or a sum, of an image, and of a masked response.
pub const PART: usize = 320 * K;
pub const IMAGE: usize = 736 * K;
pub const RESPONSE: usize = 736 * L;
/// The most attempts of a row, the most parties, and the most pieces that one party holds.
pub const MOST_ATTEMPTS: usize = 86;
pub const MOST_PARTIES: usize = 5;
pub const MOST_HELD: usize = 6;
pub const MOST_PIECES: usize = 10;

/// What a threshold and a number of parties fix.
pub struct Row {
    pub t: u16,
    pub n: u16,
    /// The attempts of a session.
    pub attempts: usize,
    /// The variance of a nonce's second part. The first has 32 times as much.
    pub v: u32,
    pub hidden: u32,
    /// Z ln M.
    pub ln_mz: u64,
    pub nom: u64,
    pub tilt: i64,
    pub off: i64,
    pub nb: u32,
    pub tables: &'static [u8; TABLES],
}

/// The bytes of a row's tables: 64 thresholds of the rejection test, then the patterns of the two nonce widths.
pub const TABLES: usize = 512 + 2 * PATTERN;
pub const PATTERN: usize = 104 * 32;

macro_rules! row {
    ($t:literal, $n:literal, $k:literal, $v:literal, $hid:literal, $ln:literal, $nom:literal, $tilt:literal, $off:literal, $nb:literal) => {
        Row {
            t: $t,
            n: $n,
            attempts: $k,
            v: $v,
            hidden: $hid,
            ln_mz: $ln,
            nom: $nom,
            tilt: $tilt,
            off: $off,
            nb: $nb,
            tables: include_bytes!(concat!("../tables/", $t, "of", $n, ".bin")),
        }
    };
}
/// The rows of Rime's table STOCK_87 up to five parties.
#[rustfmt::skip]
pub static ROWS: [Row; 10] = [
    row!(2, 2, 9, 194400000, 19999, 4255000000, 8484000, 32, -35083440358, 4),
    row!(2, 3, 10, 199400000, 20248, 19470000000, 42420000, 32, -35750234031, 5),
    row!(3, 3, 18, 139600000, 20870, 3651000000, 8484000, 32, -35197256991, 4),
    row!(2, 4, 11, 201900000, 20371, 21630000000, 50900000, 32, -36238786560, 6),
    row!(3, 4, 25, 144900000, 21247, 18540000000, 50900000, 32, -36213016757, 6),
    row!(4, 4, 38, 111300000, 21623, 3301000000, 8484000, 32, -35304631174, 4),
    row!(2, 5, 12, 204500000, 20498, 23620000000, 59390000, 32, -36509369500, 6),
    row!(3, 5, 35, 146700000, 21374, 201900000000, 644800000, 32, -36939939972, 8),
    row!(4, 5, 76, 116700000, 22117, 18350000000, 59390000, 32, -36626407359, 6),
    row!(5, 5, 86, 93400000, 22247, 3061000000, 8484000, 32, -35337917170, 4),
];

impl Row {
    pub fn find(t: u16, n: u16) -> Option<&'static Self> {
        ROWS.iter().find(|r| r.t == t && r.n == n)
    }
    /// The common denominator of the shares: the least common multiple of 1 to min(t, n - t + 1).
    pub fn d(&self) -> u32 {
        [1, 1, 2, 6][usize::from(self.t.min(self.n - self.t + 1))]
    }
    /// The inverse of d mod q.
    pub fn inverse(&self) -> i32 {
        [0, 1, 4_190_209, 0, 0, 0, 6_983_681][self.d() as usize]
    }
    /// The weight of the piece of c in the share of i, for a signer set that holds i: the signers that hold a piece
    /// split it evenly.
    pub fn weight(&self, i: Party, s: Parties, c: Parties) -> i32 {
        let holders = s & !c;
        if has(holders, i) {
            self.d() as i32 / i32::from(size(holders))
        } else {
            0
        }
    }
    /// The pieces of the key.
    pub fn pieces(&self) -> usize {
        crate::sets::pieces(self.t, self.n).count()
    }
}
