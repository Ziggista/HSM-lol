//! Just enough letters for the screen check, 5 x 7, one byte a column with
//! the top dot in bit 0.  The zero has a slash, so it can't be an O.

pub fn glyph(c: u8) -> [u8; 5] {
    match c {
        b'0' => [0x3E, 0x51, 0x49, 0x45, 0x3E],
        b'1' => [0x00, 0x42, 0x7F, 0x40, 0x00],
        b'8' => [0x36, 0x49, 0x49, 0x49, 0x36],
        b'A' => [0x7E, 0x11, 0x11, 0x11, 0x7E],
        b'B' => [0x7F, 0x49, 0x49, 0x49, 0x36],
        b'F' => [0x7F, 0x09, 0x09, 0x09, 0x01],
        b'I' => [0x00, 0x41, 0x7F, 0x41, 0x00],
        b'L' => [0x7F, 0x40, 0x40, 0x40, 0x40],
        b'O' => [0x3E, 0x41, 0x41, 0x41, 0x3E],
        b'P' => [0x7F, 0x09, 0x09, 0x09, 0x06],
        b'S' => [0x46, 0x49, 0x49, 0x49, 0x31],
        _ => [0; 5],
    }
}

/// One line of double-size text as two rows of 128 columns.
pub fn line(text: &[u8]) -> [[u8; 128]; 2] {
    let mut out = [[0u8; 128]; 2];
    let mut x = 0;
    for &c in text {
        for col in glyph(c) {
            let mut wide = 0u16;
            for b in 0..7 {
                if col >> b & 1 == 1 {
                    wide |= 3 << (2 * b);
                }
            }
            for _ in 0..2 {
                if x < 128 {
                    out[0][x] = wide as u8;
                    out[1][x] = (wide >> 8) as u8;
                    x += 1;
                }
            }
        }
        x += 2;
    }
    out
}

#[test]
fn letters_that_look_alike_differ() {
    for (a, b) in [(b'0', b'O'), (b'1', b'I'), (b'8', b'B')] {
        assert_ne!(glyph(a), glyph(b));
    }
}
