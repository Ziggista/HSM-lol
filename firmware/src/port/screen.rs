//! Four lines of text on a 1.3 or 0.96 inch, 128 x 64 screen with an SH1106
//! or SSD1306 (both take these commands).

use embedded_graphics::{
    mono_font::{iso_8859_1::FONT_8X13_BOLD, MonoTextStyle},
    pixelcolor::BinaryColor,
    prelude::*,
    text::{Baseline, Text},
};

pub const COLUMNS: usize = 16;
pub const ROWS: usize = 4;
pub type Line = heapless::String<COLUMNS>;
pub type Lines = [Line; ROWS];

/// Text that fits is the caller's business: a longer line stays empty.
pub fn lines(text: [&str; ROWS]) -> Lines {
    text.map(|t| {
        debug_assert!(t.len() <= COLUMNS, "{t}");
        Line::try_from(t).unwrap_or_default()
    })
}

const W: usize = 128;
const PAGES: usize = 8;

/// One byte is eight dots of a column, the top one in bit 0.
struct Frame([[u8; W]; PAGES]);

impl OriginDimensions for Frame {
    fn size(&self) -> Size {
        Size::new(W as u32, (PAGES * 8) as u32)
    }
}

impl DrawTarget for Frame {
    type Color = BinaryColor;
    type Error = core::convert::Infallible;
    fn draw_iter<I: IntoIterator<Item = Pixel<BinaryColor>>>(
        &mut self,
        pixels: I,
    ) -> Result<(), Self::Error> {
        for Pixel(p, c) in pixels {
            if let (Ok(x), Ok(y)) = (usize::try_from(p.x), usize::try_from(p.y)) {
                if x < W && y < PAGES * 8 && c.is_on() {
                    self.0[y / 8][x] |= 1 << (y % 8);
                }
            }
        }
        Ok(())
    }
}

fn frame(lines: &Lines) -> Frame {
    let mut f = Frame([[0; W]; PAGES]);
    let style = MonoTextStyle::new(&FONT_8X13_BOLD, BinaryColor::On);
    for (i, l) in lines.iter().enumerate() {
        let (mut x, y) = (0, 16 * i as i32 + 1);
        for c in l.chars() {
            let mut one = [0u8; 4];
            let _ = Text::with_baseline(
                c.encode_utf8(&mut one),
                Point::new(x, y),
                style,
                Baseline::Top,
            )
            .draw(&mut f);
            if c == '0' {
                // This font's zero looks like an O: put a dot in it.
                for (dx, dy) in [(3, 5), (3, 6), (4, 5), (4, 6)] {
                    let _ = Pixel(Point::new(x + dx, y + dy), BinaryColor::On).draw(&mut f);
                }
            }
            x += 8;
        }
    }
    f
}

/// On, both kinds' charge pumps, the picture the right way up.
const SETUP: [u8; 24] = [
    0x00, 0xAE, 0xD5, 0x80, 0xA8, 0x3F, 0xD3, 0x00, 0x40, 0x8D, 0x14, 0xAD, 0x8B, 0xA1, 0xC8, 0xDA,
    0x12, 0x81, 0x80, 0xD9, 0x22, 0xDB, 0x35, 0xA4,
];

/// Draw through `write`, one I2C write to the screen at a time (`false`: no
/// answer).  Every time from the set-up on, since the screen can be plugged
/// in at any moment.  With no text at all the screen is switched off.
pub fn draw(lines: &Lines, mut write: impl FnMut(&[u8]) -> bool) -> bool {
    if !write(&SETUP) {
        return false;
    }
    if lines.iter().all(|l| l.is_empty()) {
        return true; // SETUP begins with "off"
    }
    pages(&frame(lines), |_| true, &mut write) && write(&[0x00, 0xA6, 0xAF])
}

fn pages(f: &Frame, which: impl Fn(usize) -> bool, write: &mut impl FnMut(&[u8]) -> bool) -> bool {
    f.0.iter().enumerate().all(|(page, row)| {
        // The SH1106 has 132 columns and shows 2 to 129.
        let mut b = [0u8; 1 + 132];
        b[0] = 0x40;
        b[3..3 + W].copy_from_slice(row);
        !which(page) || (write(&[0x00, 0xB0 | page as u8, 0x00, 0x10]) && write(&b))
    })
}

/// Draw only the lines that differ from `old`, on a screen that shows those:
/// about 25 ms for each at 100 kHz, in place of 100 ms.
pub fn redraw(old: &Lines, new: &Lines, mut write: impl FnMut(&[u8]) -> bool) -> bool {
    pages(
        &frame(new),
        |page| old[page / 2] != new[page / 2],
        &mut write,
    )
}

#[cfg(test)]
mod tests {
    extern crate std;
    use super::*;
    use std::{println, string::String, vec::Vec};

    /// What an SH1106 would show.
    #[derive(Default)]
    struct Glass {
        on: bool,
        page: usize,
        col: usize,
        ram: Vec<[u8; 132]>,
    }
    impl Glass {
        fn take(&mut self, b: &[u8]) -> bool {
            self.ram.resize(8, [0xAA; 132]);
            match b[0] {
                0x00 => {
                    for &c in &b[1..] {
                        match c {
                            0xAE => self.on = false,
                            0xAF => self.on = true,
                            0xB0..=0xB7 => self.page = (c & 7).into(),
                            0x00 => self.col = 0,
                            _ => {}
                        }
                    }
                }
                0x40 => {
                    for &d in &b[1..] {
                        self.ram[self.page][self.col] = d;
                        self.col += 1;
                    }
                }
                _ => panic!(),
            }
            true
        }
        fn dot(&self, x: usize, y: usize) -> bool {
            self.ram[y / 8][x + 2] >> (y % 8) & 1 == 1
        }
        fn cell(&self, col: usize, row: usize) -> Vec<bool> {
            (0..16 * 8)
                .map(|i| self.dot(col * 8 + i % 8, row * 16 + i / 8))
                .collect()
        }
    }

    #[test]
    fn letters_that_look_alike_differ_clearly() {
        let mut g = Glass::default();
        assert!(draw(
            &lines(["0O 1I 8B 5S 2Z", "", "", "PRESS APPROVE TO"]),
            |b| g.take(b)
        ));
        assert!(g.on);
        for y in 0..64 {
            println!(
                "{}",
                (0..128)
                    .map(|x| if g.dot(x, y) { '#' } else { '.' })
                    .collect::<String>()
            );
        }
        for (a, b) in [(0, 1), (3, 4), (6, 7), (9, 10), (12, 13)] {
            let differ = g
                .cell(a, 0)
                .iter()
                .zip(g.cell(b, 0))
                .filter(|(x, y)| **x != *y)
                .count();
            assert!(differ >= 4, "{a} {b}: {differ}");
        }
        // Nothing beside the picture, and the last letter is still on it.
        assert!(g.ram.iter().all(|p| p[0] == 0 && p[1] == 0 && p[130] == 0));
        assert!(g.cell(15, 3).contains(&true));
    }

    #[test]
    fn a_redraw_gives_the_same_picture_with_less() {
        let old = lines(["ENTER USER PIN", "**", "3 tries left", "ENT=ok BACK=del"]);
        let mut new = old.clone();
        new[1].push('*').unwrap();
        let (mut a, mut b) = (Glass::default(), Glass::default());
        assert!(draw(&old, |x| a.take(x)) && draw(&new, |x| b.take(x)));
        let mut writes = 0;
        assert!(redraw(&old, &new, |x| {
            writes += 1;
            a.take(x)
        }));
        assert_eq!((writes, a.on), (4, true));
        assert!(a.ram == b.ram);
    }

    #[test]
    fn no_text_switches_it_off_and_no_screen_is_noticed() {
        let mut g = Glass {
            on: true,
            ..Default::default()
        };
        assert!(draw(&Lines::default(), |b| g.take(b)));
        assert!(!g.on);
        assert!(!draw(&Lines::default(), |_| false));
    }
}
