//! The CRC-32 of zip and Ethernet, as `crc32fast` computes it.
//!
//! The family 6 ball board can't use that crate: its table is 16 KB, and the
//! board reads constants from 8 checked pages of 1 KB.  The pages kept
//! replacing each other, for every 16 bytes.  So it has a table of 1 KB, which
//! stays inside with its code (`stm32h7/inside.py`).

#[cfg(not(feature = "stm32h7s3"))]
pub use crc32fast::{hash, Hasher};
#[cfg(feature = "stm32h7s3")]
pub use small::{hash, Hasher};

#[cfg(any(feature = "stm32h7s3", test))]
mod small {
    static TABLE: [u32; 256] = {
        let mut t = [0u32; 256];
        let mut i = 0;
        while i < 256 {
            let (mut c, mut bit) = (i as u32, 0);
            while bit < 8 {
                c = if c & 1 == 1 {
                    c >> 1 ^ 0xEDB8_8320
                } else {
                    c >> 1
                };
                bit += 1;
            }
            t[i] = c;
            i += 1;
        }
        t
    };

    pub struct Hasher(u32);

    impl Hasher {
        #[allow(clippy::new_without_default)]
        pub fn new() -> Self {
            Self(!0)
        }

        #[inline(never)]
        pub fn update(&mut self, data: &[u8]) {
            self.0 = data
                .iter()
                .fold(self.0, |c, &b| TABLE[(c as u8 ^ b) as usize] ^ c >> 8);
        }

        pub fn finalize(self) -> u32 {
            !self.0
        }
    }

    pub fn hash(data: &[u8]) -> u32 {
        let mut h = Hasher::new();
        h.update(data);
        h.finalize()
    }
}

#[cfg(test)]
mod tests {
    use super::small;

    #[test]
    fn the_small_table_gives_the_same_sums() {
        assert_eq!(small::hash(b"123456789"), 0xCBF4_3926);
        let data: [u8; 1000] = core::array::from_fn(|i| (i * i >> 3) as u8);
        for n in [0, 1, 15, 16, 17, 63, 64, 65, 255, 1000] {
            assert_eq!(
                small::hash(&data[..n]),
                crc32fast::hash(&data[..n]),
                "{n} bytes"
            );
            let mut h = small::Hasher::new();
            h.update(&data[..n / 3]);
            h.update(&data[n / 3..n]);
            assert_eq!(
                h.finalize(),
                crc32fast::hash(&data[..n]),
                "{n} bytes in two parts"
            );
        }
    }
}
