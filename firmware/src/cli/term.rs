//! Lines, questions and pasted blocks on the terminal.

use super::{Buf, Env, No, Port, Yes};
use crate::port::screen;
use core::fmt;
use heapless::String;

pub const LINE: usize = 200;
pub type Line = String<LINE>;

/// A question waits this long for a key on the terminal.
const PATIENCE_MS: u64 = 120_000;
const WIDTH: usize = 64;

/// Text to the terminal; a new line is CR LF.
pub struct Out<'a>(pub &'a mut dyn Port);

impl fmt::Write for Out<'_> {
    fn write_str(&mut self, s: &str) -> fmt::Result {
        for b in s.bytes() {
            if b == b'\n' {
                self.0.put(b'\r');
            }
            self.0.put(b);
        }
        Ok(())
    }
}

macro_rules! say {
    ($env:expr, $($text:tt)*) => {{
        use core::fmt::Write as _;
        let _ = writeln!($crate::cli::term::Out(&mut *$env.port), $($text)*);
    }};
}
pub(super) use say;

/// Bytes as hex digits, in groups of `1`.
pub struct Hex<'a>(pub &'a [u8], pub usize);

impl fmt::Display for Hex<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        for (i, b) in self.0.iter().enumerate() {
            if i > 0 && self.1 > 0 && i % self.1 == 0 {
                f.write_str(" ")?;
            }
            write!(f, "{b:02X}")?;
        }
        Ok(())
    }
}

/// One key.  `true`: the line is complete.
pub fn edit<const N: usize>(
    env: &mut Env<'_>,
    line: &mut String<N>,
    b: u8,
    cr: &mut bool,
    echo: bool,
) -> bool {
    let after_cr = core::mem::replace(cr, b == b'\r');
    let mut put = |t: &[u8]| {
        if echo {
            t.iter().for_each(|&b| env.port.put(b));
        }
    };
    match b {
        b'\n' if after_cr => false,
        b'\r' | b'\n' => {
            put(b"\r\n");
            true
        }
        8 | 0x7F => {
            if line.pop().is_some() {
                put(b"\x08 \x08");
            }
            false
        }
        b' '..=b'~' => {
            match line.push(b.into()) {
                Ok(()) => put(&[b]),
                Err(_) => put(b"\x07"),
            }
            false
        }
        // Arrows and the like start with ESC: what follows is typed as text
        // and can be seen and deleted.
        _ => false,
    }
}

/// The command being typed, then the one that runs, and the person at the
/// terminal who answers its questions.
pub(super) struct Input {
    pub line: Line,
    /// Where the next argument starts.
    pub args: usize,
    /// The last byte was a CR, so an LF right after it is the same end.
    pub cr: bool,
    pub last_key: u64,
}

impl Input {
    pub const fn new() -> Self {
        Input {
            line: Line::new(),
            args: 0,
            cr: false,
            last_key: 0,
        }
    }

    /// The next word of the command, or what is in quotes.
    pub fn argument(&mut self) -> Option<Line> {
        let rest = self.line.get(self.args..)?;
        let word = rest.trim_start();
        let skipped = rest.len() - word.len();
        let (text, used) = match word.strip_prefix('"') {
            Some(quoted) => match quoted.find('"') {
                Some(n) => (&quoted[..n], n + 2),
                None => (quoted, word.len()),
            },
            None => {
                let n = word.find(' ').unwrap_or(word.len());
                (&word[..n], n)
            }
        };
        if used == 0 {
            return None;
        }
        self.args += skipped + used;
        Line::try_from(text).ok()
    }

    /// The rest of the command.
    pub fn rest(&mut self) -> Line {
        let rest = self.line.get(self.args..).unwrap_or("").trim();
        let rest = Line::try_from(rest).unwrap_or_default();
        self.args = self.line.len();
        rest
    }

    /// The next argument, or else the answer to a question; nothing typed
    /// means `usual`.
    pub fn ask(&mut self, env: &mut Env<'_>, question: &str, usual: Option<&str>) -> Yes<Line> {
        use core::fmt::Write;
        if let Some(a) = self.argument() {
            return Ok(a);
        }
        loop {
            let _ = match usual {
                Some(u) => write!(Out(env.port), "{question} [{u}]: "),
                None => write!(Out(env.port), "{question}: "),
            };
            let mut line = Line::new();
            self.read_line(env, &mut line, true)?;
            let text = line.trim();
            if !text.is_empty() {
                return Line::try_from(text).map_err(|_| No::Full);
            }
            if let Some(u) = usual {
                return Line::try_from(u).map_err(|_| No::Full);
            }
        }
    }

    /// One of some words, or the start of one.
    pub fn choose<T: Copy>(
        &mut self,
        env: &mut Env<'_>,
        question: &str,
        usual: Option<&str>,
        words: &[(&str, T)],
    ) -> Yes<T> {
        let a = self.ask(env, question, usual)?;
        let fits = |w: &str| {
            w.get(..a.len())
                .is_some_and(|start| start.eq_ignore_ascii_case(&a))
        };
        let exact = words.iter().find(|w| w.0.eq_ignore_ascii_case(&a));
        let mut some = words.iter().filter(|w| fits(w.0));
        match (exact, some.next(), some.next()) {
            (Some(w), ..) | (None, Some(w), None) => Ok(w.1),
            _ => Err(No::Say("that is none of the choices")),
        }
    }

    pub fn number(
        &mut self,
        env: &mut Env<'_>,
        question: &str,
        usual: Option<u32>,
        range: core::ops::RangeInclusive<u32>,
    ) -> Yes<u32> {
        use core::fmt::Write;
        let mut text: String<12> = String::new();
        if let Some(u) = usual {
            let _ = write!(text, "{u}");
        }
        let a = self.ask(env, question, usual.map(|_| text.as_str()))?;
        match a.parse() {
            Ok(n) if range.contains(&n) => Ok(n),
            _ => {
                say!(env, "It has to be {} to {}.", range.start(), range.end());
                Err(No::Say("that number doesn't fit"))
            }
        }
    }

    /// The next argument, or else `usual` without a question.
    pub fn number_or(
        &mut self,
        env: &mut Env<'_>,
        usual: u32,
        range: core::ops::RangeInclusive<u32>,
    ) -> Yes<u32> {
        if self.line.get(self.args..).unwrap_or("").trim().is_empty() {
            return Ok(usual);
        }
        self.number(env, "", None, range)
    }

    /// Have a word typed before something that can't be undone.
    pub fn confirm(&mut self, env: &mut Env<'_>, word: &'static str) -> Yes {
        use core::fmt::Write;
        let mut q: String<40> = String::new();
        let _ = write!(q, "Type {word} to go on");
        if self.ask(env, &q, Some("no"))?.as_str() == word {
            Ok(())
        } else {
            Err(No::Cancelled)
        }
    }

    fn byte(&mut self, env: &mut Env<'_>, end: u64) -> Yes<u8> {
        loop {
            if env.port.cancelled() {
                return Err(No::Cancelled);
            }
            if let Some(b) = env.port.take() {
                return Ok(b);
            }
            env.desk.pause()?;
            if env.desk.now_ms() > end {
                return Err(No::TimedOut);
            }
        }
    }

    fn read_line<const N: usize>(
        &mut self,
        env: &mut Env<'_>,
        line: &mut String<N>,
        echo: bool,
    ) -> Yes {
        line.clear();
        loop {
            let end = env.desk.now_ms() + PATIENCE_MS;
            let b = match self.byte(env, end) {
                Ok(b) => b,
                Err(no) => {
                    say!(env, "");
                    return Err(no);
                }
            };
            self.last_key = env.desk.now_ms();
            let mut cr = self.cr;
            let done = edit(env, line, b, &mut cr, echo);
            self.cr = cr;
            if done {
                return Ok(());
            }
        }
    }

    /// Read a pasted PEM block into `to`.  Which of `labels` it was.
    pub fn paste(
        &mut self,
        env: &mut Env<'_>,
        what: &str,
        labels: &[&str],
        to: &mut Buf,
    ) -> Yes<usize> {
        say!(env, "Paste {what} now. Ctrl-C stops.");
        to.clear();
        // Something may have been lost before, but that is over.
        env.port.lost();
        let mut line: String<{ 4 * WIDTH }> = String::new();
        let mut label = None;
        loop {
            self.read_line(env, &mut line, false)?;
            if let Some(l) = line.trim().strip_prefix("-----BEGIN ") {
                let l = l.strip_suffix("-----").unwrap_or("");
                label = labels.iter().position(|x| *x == l);
                break;
            }
        }
        // To the end even when it is wrong, or the rest would be taken for
        // commands.
        let (mut bits, mut n, mut ended, mut good) = (0u32, 0, false, true);
        loop {
            self.read_line(env, &mut line, false)?;
            if line.starts_with("-----END ") {
                break;
            }
            good &= line.len() < line.capacity();
            for b in line.bytes().filter(|b| *b != b' ') {
                let v = match b {
                    b'A'..=b'Z' => b - b'A',
                    b'a'..=b'z' => b - b'a' + 26,
                    b'0'..=b'9' => b - b'0' + 52,
                    b'+' => 62,
                    b'/' => 63,
                    b'=' if n % 4 >= 2 => {
                        ended = true;
                        n += 1;
                        continue;
                    }
                    _ => {
                        good = false;
                        continue;
                    }
                };
                good &= !ended;
                bits = bits << 6 | u32::from(v);
                n += 1;
                if n % 4 != 1 {
                    let drop = 6 - 2 * ((n - 1) % 4);
                    good &= to.push((bits >> drop) as u8).is_ok();
                }
            }
        }
        if env.port.lost() {
            return Err(No::Say("characters were lost on the way: paste it again"));
        }
        let label = label.ok_or(No::Say("that is another kind of block"))?;
        if !good || n % 4 != 0 || to.is_empty() {
            return Err(No::Say("that block is damaged, or too long for this box"));
        }
        Ok(label)
    }
}

/// Send a PEM block.
pub fn send(env: &mut Env<'_>, label: &str, data: &[u8]) {
    const DIGITS: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    say!(env, "-----BEGIN {label}-----");
    for row in data.chunks(WIDTH / 4 * 3) {
        for three in row.chunks(3) {
            let at = |i: usize| u32::from(three.get(i).copied().unwrap_or(0));
            let n = at(0) << 16 | at(1) << 8 | at(2);
            for i in 0..4 {
                env.port.put(if i <= three.len() {
                    DIGITS[(n >> (18 - 6 * i) & 63) as usize]
                } else {
                    b'='
                });
            }
        }
        say!(env, "");
    }
    say!(env, "-----END {label}-----");
}

/// Wait for APPROVE with a question on the screen.
pub fn approve(env: &mut Env<'_>, text: &screen::Lines) -> Yes {
    say!(env, "Look at the box, and press APPROVE if it is right.");
    env.desk.approve(text).map_err(|sw| {
        if env.port.cancelled() {
            No::Cancelled
        } else {
            No::Sw(sw)
        }
    })
}
