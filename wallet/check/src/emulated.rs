//! Whole boards in an emulator: the firmware image, both cores, USB, the
//! storage chips, the screen's pins and the two buttons.  See the README for
//! how to build `hsmsim`, and run with
//!
//!     HSMSIM=path/hsmsim FLASH=path/board.flash OUT=dir \\
//!         cargo test --release emulated -- --ignored --nocapture
//!
//! `OUT` gets a picture of every page that was on a screen.

use crate::device::{apdu, load, signatures, split, wallet_of, NOT_APPROVED, OK};
use crate::spend_is_valid;
use std::io::{BufRead, BufReader, Write};
use std::process::{Child, ChildStdin, ChildStdout, Command, Stdio};

struct Board {
    name: String,
    p: Child,
    to: ChildStdin,
    from: BufReader<ChildStdout>,
    pages: usize,
    dir: String,
    log: String,
}

impl Board {
    fn start(name: &str, seed: usize) -> Self {
        let env = |v| std::env::var(v).unwrap_or_else(|_| panic!("set {v}"));
        let dir = env("OUT");
        let f = format!("{dir}/{name}");
        std::fs::copy(env("FLASH"), format!("{f}.flash")).unwrap();
        for c in ["a", "b"] {
            std::fs::write(format!("{f}.{c}"), vec![0xFF; 1 << 20]).unwrap();
        }
        let mut p = Command::new(env("HSMSIM"))
            .args(["-flash", &format!("{f}.flash"), "-seed", &seed.to_string()])
            .args(["-chip-a", &format!("{f}.a"), "-chip-b", &format!("{f}.b")])
            .args(["-uart", &format!("{f}.uart")])
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        let mut b = Self {
            name: name.into(),
            to: p.stdin.take().unwrap(),
            from: BufReader::new(p.stdout.take().unwrap()),
            p,
            pages: 0,
            dir,
            log: String::new(),
        };
        b.read();
        // The page shown after power on.
        assert_eq!(b.say(&format!("user - {f}")), "ok 0");
        b.pages = 1;
        let aid = [0xE8, 0x2B, 6, 1, 4, 1, 0x81, 0xC3, 0x1F, 2, 1];
        assert_eq!(b.raw(&[&[0, 0xA4, 4, 0, 11][..], &aid].concat()).0, OK);
        let setup = [
            &[0x80, 2, 0, 1, 0x81, 6][..],
            b"648219",
            &[0x82, 8],
            &[0x35, 0x37, 0x62, 0x18, 0x83, 0x80, 0x11, 0x22],
        ];
        for (ins, p2, data) in [(0x50, 0, setup.concat()), (0x20, 0x81, b"648219".to_vec())] {
            let mut a = apdu(ins, 0, p2, &data);
            a[0] = if ins == 0x20 { 0 } else { 0x80 };
            assert_eq!(b.raw(&a).0, OK, "{name} {ins:02X}");
        }
        // From here on nobody presses because a light blinks.
        b.say("button off");
        b
    }
    fn read(&mut self) -> String {
        let mut l = String::new();
        self.from.read_line(&mut l).unwrap();
        assert!(
            !l.is_empty() && !l.starts_with("fail"),
            "{}: {l}",
            self.name
        );
        l.trim().into()
    }
    fn say(&mut self, l: &str) -> String {
        writeln!(self.to, "{l}").unwrap();
        self.read()
    }
    fn raw(&mut self, a: &[u8]) -> (u16, Vec<u8>) {
        let hex: String = a.iter().map(|b| format!("{b:02x}")).collect();
        let l = self.say(&format!("apdu {hex}"));
        let f: Vec<_> = l.split(' ').collect();
        let mut r: Vec<u8> = (0..f[2].len() / 2)
            .map(|i| u8::from_str_radix(&f[2][2 * i..2 * i + 2], 16).unwrap())
            .collect();
        let sw = r.split_off(r.len() - 2);
        let ms = f[1].parse::<u64>().unwrap() / 150;
        if ms > 200 {
            self.log += &format!(" {:02X}{:02X}{:02X}: {ms} ms;", a[1], a[2], a[3]);
        }
        (u16::from_be_bytes([sw[0], sw[1]]), r)
    }
    fn wallet(&mut self, p1: u8, p2: u8, data: &[u8]) -> (u16, Vec<u8>) {
        self.raw(&apdu(0x5A, p1, p2, data))
    }
    /// The same with somebody at the buttons: a letter for each page they
    /// see, `n` NEXT, `a` APPROVE, `b` APPROVE and then NEXT.  Every page must have been shown.
    fn asked(&mut self, keys: &str, p1: u8, p2: u8, data: &[u8]) -> (u16, Vec<u8>) {
        let shown = format!("user {keys} {}/{}", self.dir, self.name);
        self.say(&shown);
        let r = self.wallet(p1, p2, data);
        self.pages += keys.len();
        let l = self.say(&shown.replace(keys, "_"));
        assert_eq!(l, format!("ok {}", self.pages), "{}", self.name);
        r
    }
}

/// Every board at the same time: an emulated one is slow.
fn each<T: Send>(boards: &mut [Board], f: impl Fn(usize, &mut Board) -> T + Sync) -> Vec<T> {
    std::thread::scope(|s| {
        let f = &f;
        let all: Vec<_> = boards
            .iter_mut()
            .enumerate()
            .map(|(i, b)| s.spawn(move || f(i, b)))
            .collect();
        all.into_iter().map(|t| t.join().unwrap()).collect()
    })
}

fn boards(m: usize, n: usize, inputs: u32) {
    let mut all: Vec<_> = std::thread::scope(|s| {
        let all: Vec<_> = (0..n)
            .map(|i| s.spawn(move || Board::start(&format!("{m}of{n}-{i}"), 10 * n + i)))
            .collect();
        all.into_iter().map(|t| t.join().unwrap()).collect()
    });
    let publics = each(&mut all, |_, b| {
        let (sw, public) = b.asked("a", 0, 1, &[]);
        assert_eq!((sw, public.len()), (OK, 82));
        public
    });
    let (wal, description) = wallet_of(m, &publics);
    let codes = each(&mut all, |_, b| {
        let (sw, r) = b.asked("na", 2, 1, &description);
        assert_eq!((sw, r.len()), (OK, 48));
        r[..16].to_vec()
    });
    assert!(codes.windows(2).all(|c| c[0] == c[1]));

    let psbt = wal.spend(inputs);
    let (raw, earlier) = split(psbt.clone());
    let signed_by = each(&mut all[..m], |i, b| {
        let mut ready = || load(&raw, &earlier, |p1, p2, d| b.wallet(p1, p2, d));
        assert_eq!(ready(), OK);
        if i == 0 {
            // APPROVE too early does nothing, NEXT on the last page refuses.
            assert_eq!(b.asked("bbbn", 6, 0, &[]), (NOT_APPROVED, vec![]));
        }
        let (sw, r) = b.asked("nnna", 6, 0, &[]);
        assert_eq!(sw, OK);
        signatures(&r)
    });
    let signed = (0..inputs as usize)
        .map(|i| signed_by.iter().map(|s| s[i].clone()).collect())
        .collect();
    spend_is_valid(&psbt, signed);
    for b in &mut all {
        let stack = b.say("stack");
        b.log += &format!(" core 1 stack {} bytes", &stack[3..]);
        b.say("quit");
        b.p.wait().unwrap();
        println!("{}:{}", b.name, b.log);
    }
}

#[test]
#[ignore = "needs the emulator"]
fn emulated_two_of_three() {
    boards(2, 3, 2);
}

#[test]
#[ignore = "needs the emulator"]
fn emulated_three_of_five() {
    boards(3, 5, 32);
}
