//! A short remark behind a result.  Made by hand, as the standard formatting
//! code takes 3 KB of the 56 the program may have.

#[derive(Clone, Copy)]
pub struct Note {
    text: [u8; 72],
    len: usize,
}
impl Default for Note {
    fn default() -> Self {
        Note { text: [0; 72], len: 0 }
    }
}
impl Note {
    pub fn bytes(&self) -> &[u8] {
        &self.text[..self.len]
    }
    pub fn txt(&mut self, s: &str) -> &mut Self {
        for &c in s.as_bytes() {
            if let Some(x) = self.text.get_mut(self.len) {
                *x = c;
                self.len += 1;
            }
        }
        self
    }
    fn digits(&mut self, mut v: u32, base: u32, least: usize) -> &mut Self {
        let mut b = [b'0'; 10];
        let mut at = b.len();
        while v > 0 || b.len() - at < least {
            at -= 1;
            b[at] = b"0123456789ABCDEF"[(v % base) as usize];
            v /= base;
        }
        self.txt(core::str::from_utf8(&b[at..]).unwrap_or(""))
    }
    pub fn num(&mut self, v: i32) -> &mut Self {
        if v < 0 {
            self.txt("-");
        }
        self.digits(v.unsigned_abs(), 10, 1)
    }
    /// With leading zeros up to `digits`.
    pub fn hex(&mut self, v: u32, digits: usize) -> &mut Self {
        self.digits(v, 16, digits)
    }
}

#[test]
fn numbers() {
    let mut n = Note::default();
    n.num(0).txt(" ").num(-120).txt(" ").num(i32::MIN).txt(" ").hex(0xA0, 2).hex(5, 2).txt(" ").hex(u32::MAX, 8);
    assert_eq!(n.bytes(), b"0 -120 -2147483648 A005 FFFFFFFF");
    for _ in 0..9 {
        n.txt("0123456789");
    }
    assert_eq!(n.bytes().len(), 72);
}
