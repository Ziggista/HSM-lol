//! DER, as much as certificates need: a reader that takes nothing but the
//! one right encoding, and a writer that closes each value after its
//! contents.

use super::time::{Date, LIMIT};
use heapless::Vec;

pub const INTEGER: u8 = 0x02;
pub const BITS: u8 = 0x03;
pub const OCTETS: u8 = 0x04;
pub const OID: u8 = 0x06;
pub const ENUMERATED: u8 = 0x0A;
pub const UTF8: u8 = 0x0C;
pub const PRINTABLE: u8 = 0x13;
pub const IA5: u8 = 0x16;
pub const UTC_TIME: u8 = 0x17;
pub const TIME: u8 = 0x18;
pub const SEQUENCE: u8 = 0x30;
pub const SET: u8 = 0x31;

// ─── Reading ─────────────────────────────────────────────────────────────────

/// Values one after the other.
#[derive(Clone, Copy, Debug)]
pub struct Reader<'a>(pub &'a [u8]);

/// One value: its tag, its contents, and all of it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Value<'a> {
    pub tag: u8,
    pub body: &'a [u8],
    pub whole: &'a [u8],
}

impl<'a> Reader<'a> {
    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    pub fn any(&mut self) -> Option<Value<'a>> {
        let (&tag, &first) = (self.0.first()?, self.0.get(1)?);
        if tag & 0x1F == 0x1F {
            return None; // tags of more than a byte: nothing here has them
        }
        let (head, len) = match first {
            0..=0x7F => (2, usize::from(first)),
            0x81 => (3, usize::from(*self.0.get(2)?)),
            0x82 => (
                4,
                usize::from(u16::from_be_bytes([*self.0.get(2)?, *self.0.get(3)?])),
            ),
            _ => return None,
        };
        let shortest = match head {
            2 => true,
            3 => len > 0x7F,
            _ => len > 0xFF,
        };
        let whole = self.0.get(..head + len).filter(|_| shortest)?;
        self.0 = &self.0[head + len..];
        Some(Value {
            tag,
            body: &whole[head..],
            whole,
        })
    }

    pub fn tagged(&mut self, tag: u8) -> Option<Value<'a>> {
        self.any().filter(|v| v.tag == tag)
    }

    /// The next value if it has this tag.
    pub fn maybe(&mut self, tag: u8) -> Option<Option<Value<'a>>> {
        if self.0.first() == Some(&tag) {
            self.any().map(Some)
        } else {
            Some(None)
        }
    }

    /// The contents of the next value, which has this tag.
    pub fn inside(&mut self, tag: u8) -> Option<Reader<'a>> {
        Some(Reader(self.tagged(tag)?.body))
    }

    /// The bytes of a bit string with no odd bits.
    pub fn bits(&mut self) -> Option<&'a [u8]> {
        match self.tagged(BITS)?.body {
            [0, rest @ ..] => Some(rest),
            _ => None,
        }
    }

    /// A positive number, without the zero in front that DER may need.
    pub fn unsigned(&mut self) -> Option<&'a [u8]> {
        match self.tagged(INTEGER)?.body {
            [] => None,
            [0] => Some(&[0]),
            [0, rest @ ..] => (rest[0] >= 0x80).then_some(rest),
            [b, ..] if *b >= 0x80 => None,
            n => Some(n),
        }
    }

    pub fn small(&mut self) -> Option<u8> {
        match self.unsigned()? {
            [n] => Some(*n),
            _ => None,
        }
    }

    pub fn boolean(&mut self) -> Option<bool> {
        match self.tagged(1)?.body {
            [0] => Some(false),
            [0xFF] => Some(true),
            _ => None,
        }
    }

    pub fn time(&mut self) -> Option<u64> {
        let v = self.any()?;
        let (year, rest) = match (v.tag, v.body.len()) {
            (UTC_TIME, 13) => {
                let y = digits(&v.body[..2])?;
                (if y < 50 { 2000 + y } else { 1900 + y }, &v.body[2..])
            }
            (TIME, 15) => (digits(&v.body[..4])?, &v.body[4..]),
            _ => return None,
        };
        if rest[10] != b'Z' {
            return None;
        }
        let two = |i: usize| digits(&rest[2 * i..2 * i + 2]);
        Date {
            year,
            month: two(0)?,
            day: two(1)?,
            hour: two(2)?,
            minute: two(3)?,
            second: two(4)?,
        }
        .seconds()
    }

    /// `None` unless everything has been read.
    pub fn end(&self) -> Option<()> {
        self.is_empty().then_some(())
    }
}

fn digits(b: &[u8]) -> Option<u32> {
    b.iter().try_fold(0, |n, c| {
        c.is_ascii_digit().then(|| n * 10 + u32::from(c - b'0'))
    })
}

// ─── Writing ─────────────────────────────────────────────────────────────────

/// What didn't fit.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Full;

pub type Put = Result<(), Full>;

/// Appends values to `0`.
pub struct Writer<'a, const N: usize>(pub &'a mut Vec<u8, N>);

impl<const N: usize> Writer<'_, N> {
    pub fn raw(&mut self, b: &[u8]) -> Put {
        self.0.extend_from_slice(b).map_err(|_| Full)
    }

    /// A value with `tag` around what `inside` writes.
    pub fn value(&mut self, tag: u8, inside: impl FnOnce(&mut Self) -> Put) -> Put {
        let at = self.0.len();
        inside(self)?;
        self.wrap(at, tag)
    }

    /// Make everything from `at` on the contents of a value.
    pub fn wrap(&mut self, at: usize, tag: u8) -> Put {
        let len = self.0.len() - at;
        let [hi, lo] = u16::try_from(len).map_err(|_| Full)?.to_be_bytes();
        let head: &[u8] = match len {
            0..=0x7F => &[tag, lo],
            0x80..=0xFF => &[tag, 0x81, lo],
            _ => &[tag, 0x82, hi, lo],
        };
        self.0.resize(at + len + head.len(), 0).map_err(|_| Full)?;
        self.0.copy_within(at..at + len, at + head.len());
        self.0[at..at + head.len()].copy_from_slice(head);
        Ok(())
    }

    pub fn bytes(&mut self, tag: u8, b: &[u8]) -> Put {
        self.value(tag, |w| w.raw(b))
    }

    pub fn bits(&mut self, b: &[u8]) -> Put {
        self.value(BITS, |w| {
            w.raw(&[0])?;
            w.raw(b)
        })
    }

    pub fn unsigned(&mut self, n: &[u8]) -> Put {
        let start = n.iter().position(|&b| b != 0).unwrap_or(n.len());
        self.value(INTEGER, |w| {
            match n.get(start) {
                None => w.raw(&[0])?,
                Some(0x80..) => w.raw(&[0])?,
                _ => {}
            }
            w.raw(&n[start..])
        })
    }

    pub fn time(&mut self, t: u64) -> Put {
        let d = Date::of(t.min(LIMIT));
        let mut text = [0u8; 15];
        let mut two = |i: usize, n: u32| {
            text[i] = b'0' + (n / 10 % 10) as u8;
            text[i + 1] = b'0' + (n % 10) as u8;
        };
        two(0, d.year / 100);
        two(2, d.year);
        two(4, d.month);
        two(6, d.day);
        two(8, d.hour);
        two(10, d.minute);
        two(12, d.second);
        text[14] = b'Z';
        // RFC 5280 4.1.2.5.
        if d.year < 2050 {
            self.bytes(UTC_TIME, &text[2..])
        } else {
            self.bytes(TIME, &text)
        }
    }
}

#[cfg(test)]
mod tests {
    extern crate std;
    use super::*;

    #[test]
    fn lengths_times_and_numbers() {
        for len in [0usize, 1, 127, 128, 255, 256, 5000] {
            let mut v: Vec<u8, 6000> = Vec::new();
            let body = std::vec![0xA5u8; len];
            Writer(&mut v).bytes(OCTETS, &body).unwrap();
            let mut r = Reader(&v);
            assert_eq!(r.tagged(OCTETS).unwrap().body, &body[..]);
            assert!(r.is_empty());
        }
        for t in [0, 1_798_771_517, 2_524_607_999, 2_524_608_000, LIMIT - 1] {
            let mut v: Vec<u8, 20> = Vec::new();
            Writer(&mut v).time(t).unwrap();
            assert_eq!(v[0], if t < 2_524_608_000 { UTC_TIME } else { TIME });
            assert_eq!(Reader(&v).time(), Some(t));
        }
        for (n, der) in [
            (&[][..], &[2, 1, 0][..]),
            (&[0, 0], &[2, 1, 0]),
            (&[0x7F], &[2, 1, 0x7F]),
            (&[0x80], &[2, 2, 0, 0x80]),
            (&[0, 1, 0], &[2, 2, 1, 0]),
        ] {
            let mut v: Vec<u8, 8> = Vec::new();
            Writer(&mut v).unsigned(n).unwrap();
            assert_eq!(&v[..], der);
        }
        let mut small: Vec<u8, 4> = Vec::new();
        assert_eq!(Writer(&mut small).bytes(OCTETS, &[0; 3]), Err(Full));
    }

    #[test]
    fn only_the_one_right_encoding() {
        for bad in [
            &[][..],
            &[0x30],
            &[0x30, 1],
            &[0x30, 0x80, 0, 0],
            &[0x30, 0x81, 0x01, 0],
            &[0x30, 0x82, 0, 0x80],
            &[0x30, 0x83, 0, 0, 1, 0],
            &[0x1F, 0x81, 1, 0],
        ] {
            assert_eq!(Reader(bad).any(), None, "{bad:x?}");
        }
        assert_eq!(Reader(&[2, 2, 0, 1]).unsigned(), None);
        assert_eq!(Reader(&[2, 1, 0x80]).unsigned(), None);
        assert_eq!(Reader(&[1, 1, 1]).boolean(), None);
        assert_eq!(Reader(&[3, 2, 1, 0]).bits(), None);
        assert_eq!(Reader(b"\x17\x0D270230000000Z").time(), None);
        assert_eq!(Reader(b"\x17\x11270130000000+0100").time(), None);
    }
}
