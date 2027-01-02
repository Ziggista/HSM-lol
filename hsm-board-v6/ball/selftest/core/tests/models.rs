//! Each check against a working model of its chip, then against the faults a
//! factory makes: a missing chip, an open or shorted wire, two swapped ones.
use selftest_core::{guide, hyper, keys, list::Test, memory, psram, quad, secure, w72, Delay, Fail, Outcome, Pass, Skip};
use std::{cell::RefCell, collections::HashMap, rc::Rc};

// ─── Backup chips ────────────────────────────────────────────────────────────

struct M95 {
    mem: Vec<u8>,
    wel: bool,
    busy: u32,
    status: u8,
    /// The chip's own W leg.
    w_low: bool,
}
#[derive(Clone, Copy, PartialEq)]
enum SpiFault {
    None,
    Missing,
    MisoLow,
    MosiLow,
    NoErase,
    BadByte,
}
struct Port {
    chip: Rc<RefCell<M95>>,
    fault: SpiFault,
}
fn m95() -> Rc<RefCell<M95>> {
    Rc::new(RefCell::new(M95 { mem: vec![0xFF; 4 << 20], wel: false, busy: 0, status: 0, w_low: false }))
}
impl Delay for Port {
    fn delay_us(&mut self, us: u32) {
        let mut c = self.chip.borrow_mut();
        c.busy = c.busy.saturating_sub(us);
    }
}
impl memory::Spi for Port {
    fn frame(&mut self, b: &mut [u8]) {
        match self.fault {
            SpiFault::Missing => return b.fill(0xFF),
            SpiFault::MosiLow => b.fill(0),
            _ => {}
        }
        let mut c = self.chip.borrow_mut();
        let a = |b: &[u8]| (b[1] as usize) << 16 | (b[2] as usize) << 8 | b[3] as usize;
        if c.busy > 0 && b[0] != 5 {
            return b.fill(0xFF);
        }
        match b[0] {
            0x9F => b[1..4].copy_from_slice(&[0x20, 0, 0x16]),
            0x05 => b[1] = (c.busy > 0) as u8 | (c.wel as u8) << 1 | c.status,
            0x01 if c.wel => {
                if c.status & 0x80 == 0 || !c.w_low {
                    c.status = b[1] & 0xFC;
                    c.busy = 2000;
                }
                c.wel = false;
            }
            // All three block bits set: the whole chip refuses.
            0x02 | 0xDB if c.status & 0x1C == 0x1C => c.wel = false,
            0x06 => c.wel = true,
            0x03 => {
                let at = a(b);
                let n = b.len() - 4;
                b[4..].copy_from_slice(&c.mem[at..at + n]);
                if self.fault == SpiFault::BadByte {
                    b[300] ^= 0x10;
                }
            }
            0x02 if c.wel => {
                let at = a(b);
                assert!(at >= memory::PAGE as usize, "touches only the last page");
                assert!(at % 512 + b.len() - 4 <= 512, "a write never crosses a page");
                c.mem[at..at + b.len() - 4].copy_from_slice(&b[4..]);
                (c.wel, c.busy) = (false, 3000);
            }
            0xDB if c.wel => {
                let at = a(b) & !511;
                assert_eq!(at, memory::PAGE as usize);
                if self.fault != SpiFault::NoErase {
                    c.mem[at..at + 512].fill(0xFF);
                }
                (c.wel, c.busy) = (false, 2000);
            }
            _ => {}
        }
        if self.fault == SpiFault::MisoLow {
            b.fill(0);
        }
    }
}

fn backups(a: SpiFault, b: SpiFault, same: bool) -> [Result<(), &'static str>; 2] {
    backups_wiping(a, b, same, false)
}
fn backups_wiping(a: SpiFault, b: SpiFault, same: bool, wipe: bool) -> [Result<(), &'static str>; 2] {
    let (x, y) = (m95(), m95());
    let mut p = [
        Port { chip: x.clone(), fault: a },
        Port { chip: if same { x } else { y }, fault: b },
    ];
    // The same order as in the firmware.
    let s = [memory::probe(&mut p[0], 1, wipe), memory::probe(&mut p[1], 2, wipe)];
    let s = [0, 1].map(|i| s[i].and_then(|()| memory::start(&mut p[i], i as u32 + 1)));
    [0, 1].map(|i| s[i].and_then(|()| memory::finish(&mut p[i], i as u32 + 1)))
}

#[test]
fn good_backup_chips() {
    assert_eq!(backups(SpiFault::None, SpiFault::None, false), [Ok(()), Ok(())]);
}
#[test]
fn faulty_backup_chips() {
    use SpiFault::*;
    for (f, why) in [
        (Missing, "no answer"),
        (MisoLow, "no answer"),
        (NoErase, "doesn't erase"),
        // A faulty read looks like data; the wipe tells them apart.
        (BadByte, memory::HOLDS_DATA),
    ] {
        let r = backups(f, None, false);
        assert_eq!(r, [Err(why), Ok(())]);
        assert_eq!(backups(None, f, false), [Ok(()), Err(why)]);
    }
    assert!(backups(MosiLow, None, false)[0].is_err());
    assert_eq!(backups_wiping(BadByte, None, false, true), [Err("read back wrong data"), Ok(())]);
}
#[test]
fn two_selects_on_one_chip() {
    let r = backups(SpiFault::None, SpiFault::None, true);
    assert_eq!(r[0], Err("shares its wires with the other chip"));
}

#[test]
fn a_page_in_use_is_left_alone() {
    let c = m95();
    c.borrow_mut().mem[memory::PAGE as usize + 9] = 1;
    let mut p = Port { chip: c.clone(), fault: SpiFault::None };
    assert_eq!(memory::probe(&mut p, 1, false), Err(memory::HOLDS_DATA));
    assert_eq!(c.borrow().mem[memory::PAGE as usize + 9], 1);
    // The operator asked for it.
    memory::probe(&mut p, 1, true).unwrap();
    memory::start(&mut p, 1).unwrap();
    memory::finish(&mut p, 1).unwrap();
}
#[test]
fn what_a_cut_short_test_leaves_is_no_ones_data() {
    let mut p = Port { chip: m95(), fault: SpiFault::None };
    memory::start(&mut p, 1).unwrap();
    assert_eq!(memory::probe(&mut p, 1, false), Ok(()));
}

/// `reaches`: the chip's W leg sees the wire; `w`: it is low to begin with.
fn lock(reaches: bool, w: bool, change: fn(&mut M95)) -> (Result<(), &'static str>, u8) {
    let c = m95();
    c.borrow_mut().w_low = w;
    let wire = c.clone();
    let mut p = Port { chip: c.clone(), fault: SpiFault::None };
    change(&mut c.borrow_mut());
    let r = memory::lock(&mut p, 1, |low| wire.borrow_mut().w_low = w || low && reaches);
    let s = c.borrow().status;
    (r, s)
}
#[test]
fn backup_lock() {
    assert_eq!(lock(true, false, |_| {}), (Ok(()), 0));
    assert_eq!(lock(false, false, |_| {}), (Err("the lock wire doesn't reach it"), 0));
    assert!(lock(true, true, |_| {}).0.is_err(), "W stuck low");
    // Power went away in the middle of it: the next start repairs that.
    let mut p = Port { chip: m95(), fault: SpiFault::None };
    p.chip.borrow_mut().status = 0x9C;
    assert_eq!(memory::probe(&mut p, 1, false), Ok(()));
    p.chip.borrow_mut().w_low = true;
    p.chip.borrow_mut().status = 0x9C;
    assert!(memory::probe(&mut p, 1, false).unwrap_err().contains("switch 8"));
}

// ─── 64 MB flash ─────────────────────────────────────────────────────────────

struct W25 {
    mem: HashMap<u32, [u8; 4096]>,
    id: [u8; 3],
    wel: bool,
    busy: u32,
    qe: bool,
    armed: bool,
    /// Data lines stuck low.
    stuck: u8,
    /// Address bits that never arrive (a too small or faulty chip).
    lost: u32,
    /// Lines 2 and 3 swapped on their way back only.
    swap23: bool,
    dead_bus: bool,
}
fn w25() -> W25 {
    W25 {
        mem: HashMap::new(),
        id: [0xEF, 0x40, 0x20],
        wel: false,
        busy: 0,
        qe: true,
        armed: false,
        stuck: 0,
        lost: 0,
        swap23: false,
        dead_bus: false,
    }
}
impl Delay for W25 {
    fn delay_us(&mut self, us: u32) {
        self.busy = self.busy.saturating_sub(us);
    }
}
impl W25 {
    fn lines(&self, x: u8, four: bool) -> u8 {
        if four {
            let mut y = 0;
            for sh in [4, 0] {
                let mut n = x >> sh & 15 & !self.stuck;
                if self.swap23 {
                    n = n & 3 | (n & 4) << 1 | (n & 8) >> 1;
                }
                y |= n << sh;
            }
            y
        } else if self.stuck & 2 != 0 {
            0
        } else {
            x
        }
    }
}
impl quad::Flash for W25 {
    const FOUR: bool = true;
    fn command(&mut self, op: u8, addr: Option<u32>, dummy: u8, four: bool, data: quad::Data) -> bool {
        use quad::Data::*;
        if self.dead_bus {
            return false;
        }
        if self.stuck & 1 != 0 {
            // Every opcode arrives as zero.
            if let Read(b) = data {
                b.fill(0xFF);
            }
            return true;
        }
        let a = addr.unwrap_or(0) & !self.lost;
        if self.busy > 0 && op != 5 {
            return true;
        }
        match (op, data) {
            (0x66, None) => self.armed = true,
            (0x99, None) => assert!(self.armed),
            (0x06, None) => self.wel = true,
            (0x05, Read(b)) => b[0] = self.lines((self.busy > 0) as u8, false),
            (0x35, Read(b)) => b[0] = self.lines((self.qe as u8) << 1, false),
            (0x9F, Read(b)) => {
                for (x, y) in b.iter_mut().zip(self.id) {
                    *x = self.lines(y, false);
                }
            }
            (0x21, None) if self.wel => {
                self.mem.insert(a & !4095, [0xFF; 4096]);
                (self.wel, self.busy) = (false, 45_000);
            }
            (0x34, Write(d)) if self.wel => {
                assert!(four && self.qe && a % 256 == 0 && d.len() == 256);
                let bytes: Vec<u8> = d.iter().map(|&x| if self.stuck > 1 { self.lines(x, true) } else { x }).collect();
                let s = self.mem.entry(a & !4095).or_insert([0xFF; 4096]);
                for (i, x) in bytes.iter().enumerate() {
                    s[(a & 4095) as usize + i] &= x;
                }
                (self.wel, self.busy) = (false, 700);
            }
            (0x13 | 0x6C, Read(b)) => {
                assert_eq!((op == 0x6C, if op == 0x6C { 8 } else { 0 }), (four, dummy));
                let s = self.mem.get(&(a & !4095)).copied().unwrap_or([0xFF; 4096]);
                for (i, x) in b.iter_mut().enumerate() {
                    *x = self.lines(s[(a & 4095) as usize + i], four);
                }
            }
            _ => panic!("unexpected command {op:02X}"),
        }
        true
    }
}

/// The same chip on the 100-leg board: one data line each way.
struct One(W25);
impl Delay for One {
    fn delay_us(&mut self, us: u32) {
        self.0.delay_us(us);
    }
}
impl quad::Flash for One {
    const FOUR: bool = false;
    fn command(&mut self, op: u8, addr: Option<u32>, dummy: u8, four: bool, data: quad::Data) -> bool {
        assert!(!four && dummy == 0);
        match (op, data) {
            (0x12, quad::Data::Write(d)) => {
                let (qe, stuck) = (self.0.qe, self.0.stuck);
                // The model writes whole bytes here, whatever the other lines do.
                (self.0.qe, self.0.stuck) = (true, stuck & 1);
                let ok = self.0.command(0x34, addr, 0, true, quad::Data::Write(d));
                (self.0.qe, self.0.stuck) = (qe, stuck);
                ok
            }
            (0x34 | 0x6C, _) => panic!("four lines aren't there"),
            (op, d) => self.0.command(op, addr, dummy, four, d),
        }
    }
}
#[test]
fn flash_on_one_line() {
    let go = |change: fn(&mut W25)| {
        let mut f = One(w25());
        change(&mut f.0);
        quad::test(&mut f, 7, false)
    };
    assert_eq!(go(|_| ()), Ok(()));
    // Lines 2 and 3 only have pull-ups there, and the IM version will do.
    assert_eq!(go(|f| (f.id[1], f.qe) = (0x70, false)), Ok(()));
    assert!(go(|f| f.stuck = 1).is_err() && go(|f| f.stuck = 2).is_err());
    for lost in [1 << 20, 1 << 24, 1 << 25] {
        let mut f = One(w25());
        f.0.lost = lost;
        assert_eq!(quad::test(&mut f, 7, false), Err("read back wrong data"));
    }
}

#[test]
fn good_flash() {
    let mut f = w25();
    assert_eq!(quad::test(&mut f, 7, false), Ok(()));
    assert!(f.mem.values().all(|s| s.iter().all(|&x| x == 0xFF)), "left empty");
    let mut im = w25();
    im.id[1] = 0x70;
    im.qe = false;
    assert!(quad::test(&mut im, 7, false).unwrap_err().starts_with("four-line mode is off"));
}
#[test]
fn faulty_flash() {
    for line in 0..4 {
        let mut f = w25();
        f.stuck = 1 << line;
        assert!(quad::test(&mut f, 7, false).is_err(), "IO{line} stuck");
    }
    for bit in [20, 24, 25] {
        let mut f = w25();
        f.lost = 1 << bit;
        assert!(quad::test(&mut f, 7, false).is_err(), "address bit {bit}");
    }
    let mut f = w25();
    f.swap23 = true;
    assert_eq!(quad::test(&mut f, 7, false), Err("reading on four lines fails"));
    let mut f = w25();
    f.id[2] = 0x19;
    assert_eq!(quad::test(&mut f, 7, false), Err("wrong size or version"));
    let mut f = w25();
    f.dead_bus = true;
    assert!(quad::test(&mut f, 7, false).is_err());
}

#[test]
fn a_flash_in_use_is_left_alone() {
    for a in quad::SECTORS {
        let mut f = w25();
        f.mem.insert(a, [0x33; 4096]);
        assert_eq!(quad::test(&mut f, 7, false), Err(memory::HOLDS_DATA));
        assert_eq!(f.mem[&a], [0x33; 4096]);
        assert_eq!(quad::test(&mut f, 7, true), Ok(()));
    }
}

// ─── SE052F ──────────────────────────────────────────────────────────────────

#[derive(Default)]
struct Se {
    missing: bool,
    low: bool,
    reset_open: bool,
    damaged: bool,
    silent: bool,
    in_reset: bool,
    asked: bool,
    waited: u32,
}
impl Delay for Se {
    fn delay_us(&mut self, us: u32) {
        self.waited += us;
    }
}
impl secure::Bus for Se {
    fn write(&mut self, a: u8, d: &[u8]) -> bool {
        let up = !self.missing && a == 0x48 && (self.reset_open || !self.in_reset);
        if up {
            // The restart request and nothing else, with a good checksum.
            assert_eq!(d[..3], [0x5A, 0xCF, 0]);
            assert_eq!(secure::crc(&d[..3]), d[3..]);
            (self.asked, self.waited) = (true, 0);
        }
        up
    }
    fn read(&mut self, _: u8, d: &mut [u8]) -> bool {
        if !self.asked || self.silent || self.waited < 9_000 {
            return false;
        }
        let mut f = vec![0xA5, 0xEF, 0x23];
        f.extend(0..0x23u8);
        f.extend(secure::crc(&f.clone()));
        if self.damaged {
            f[9] ^= 1;
        }
        d.fill(0xFF);
        d[..f.len()].copy_from_slice(&f);
        true
    }
    fn reset(&mut self, on: bool) {
        self.in_reset = on;
    }
    fn idle_high(&mut self) -> bool {
        !self.low
    }
}
#[test]
fn secure_chip() {
    assert_eq!(secure::test(&mut Se::default()), Ok(()));
    let bad = |f: fn(&mut Se)| {
        let mut s = Se::default();
        f(&mut s);
        let r = secure::test(&mut s);
        assert!(!s.in_reset, "never left in reset");
        r.unwrap_err()
    };
    assert_eq!(bad(|s| s.missing = true), "no answer");
    assert_eq!(bad(|s| s.damaged = true), "sends damaged data");
    assert_eq!(bad(|s| s.silent = true), "takes a command but sends nothing");
    assert!(bad(|s| s.reset_open = true).contains("reset leg"));
    assert!(bad(|s| s.low = true).contains("stuck low"));
}

// ─── W72 ─────────────────────────────────────────────────────────────────────

struct Nxp {
    power: bool,
    switch: bool,
    needs: u8,
    mode: u8,
    held: bool,
    since: u32,
    firmware: bool,
    open: bool,
    pullup: bool,
    out: Vec<u8>,
}
fn nxp(needs: u8) -> Nxp {
    Nxp { power: true, switch: true, needs, mode: 9, held: false, since: 0, firmware: false, open: false, pullup: true, out: vec![] }
}
impl Delay for Nxp {
    fn delay_us(&mut self, us: u32) {
        self.since += us;
    }
}
impl w72::Link for Nxp {
    fn switch_on(&mut self) -> bool {
        self.switch
    }
    fn powered(&mut self) -> bool {
        self.power
    }
    fn reset(&mut self, on: bool) {
        self.held = on;
        self.since = 0;
        self.out.clear();
    }
    fn mode(&mut self, m: u8) {
        self.mode = m;
    }
    fn frame(&mut self, b: &mut [u8]) {
        assert!(self.power, "never drives a chip that is off");
        if self.held || self.firmware || self.open || self.mode != self.needs || self.since < 100_000 {
            return b.fill(0xFF);
        }
        if b == [0x5A, 0xA6] {
            // From NXP's manual, after two bytes of "busy".
            self.out = vec![0, 0, 0x5A, 0xA7, 0, 2, 1, 0x50, 0, 0, 0xAA, 0xEA];
            return b.fill(0);
        }
        for x in b {
            *x = if self.out.is_empty() { 0 } else { self.out.remove(0) };
        }
    }
    fn ready_high(&mut self) -> bool {
        self.pullup
    }
}
#[test]
fn w72_loader() {
    assert_eq!(w72::crc(b"123456789"), 0x31C3);
    for m in [0, 3] {
        let mut l = nxp(m);
        assert_eq!(w72::test(&mut l), (Pass, Some([1, 2, 0])));
        assert!(!l.held);
    }
    let why = |f: fn(&mut Nxp)| {
        let mut l = nxp(3);
        f(&mut l);
        w72::test(&mut l).0
    };
    assert!(matches!(why(|l| (l.power, l.switch) = (false, false)), Skip(_)));
    assert!(matches!(why(|l| l.power = false), Fail(m) if m.contains("Q1")));
    assert!(matches!(why(|l| l.switch = false), Fail(m) if m.contains("Q1")));
    assert!(matches!(why(|l| l.open = true), Fail(_)));
    assert!(matches!(why(|l| l.firmware = true), Fail(_)));
    assert_eq!(why(|l| l.pullup = false), Fail("its ready line isn't pulled up"));
}

// ─── Key wires ───────────────────────────────────────────────────────────────

/// Nodes: 0 ground, 1..=5 the wires 1A 1B 2A 2B 3A, 6..=9 rows, 10 OK, 11..=13 columns,
/// 14 the wire 3B, which only reaches DIP switch 5.
struct Net {
    joins: Vec<(usize, usize)>,
    /// Open diode halves: (column, half).
    open: Vec<(usize, usize)>,
    driven: Option<usize>,
}
impl Net {
    fn low(&self, n: usize) -> bool {
        let mut s = vec![0];
        s.extend(self.driven);
        loop {
            let mut t = s.clone();
            for &(a, b) in &self.joins {
                if s.contains(&a) { t.push(b) }
                if s.contains(&b) { t.push(a) }
            }
            for c in 0..3 {
                // A wire is the anode of a diode to the column; the column
                // that of one to the B wire.  Low goes from cathode to anode.
                if s.contains(&(11 + c)) && !self.open.contains(&(c, 0)) { t.push(1 + 2 * c) }
                if s.contains(&[2, 4, 14][c]) && !self.open.contains(&(c, 1)) { t.push(11 + c) }
            }
            t.sort();
            t.dedup();
            if t.len() == s.len() {
                return s.contains(&n);
            }
            s = t;
        }
    }
}
impl keys::Lines for Net {
    fn col_low(&mut self, c: usize) { self.driven = Some(11 + c) }
    fn row_low(&mut self, r: usize) { self.driven = Some(6 + r) }
    fn release(&mut self) { self.driven = None }
    fn row(&mut self, r: usize) -> bool { !self.low(6 + r) }
    fn col(&mut self, c: usize) -> bool { !self.low(11 + c) }
    fn ok(&mut self) -> bool { !self.low(10) }
}
const PLUG: [(usize, usize); 6] = [(1, 6), (2, 7), (3, 8), (4, 9), (5, 6), (10, 0)];
fn wires(j: &[(usize, usize)]) -> Net {
    Net { joins: j.to_vec(), open: vec![], driven: None }
}

#[test]
fn every_key_has_its_place() {
    let mut seen = 0;
    for w in 1..=5 {
        for r in 6..=9 {
            let p = keys::scan(&mut wires(&[(w, r)]));
            assert_eq!(p.count_ones(), 1);
            assert_eq!(seen & p, 0);
            seen |= p;
        }
    }
    assert_eq!(seen, keys::ALL);
}
#[test]
fn zeroise_arm() {
    let arm = (14, 9);
    assert_eq!(keys::scan(&mut wires(&[arm])), keys::ARM);
    assert!(matches!(keys::test(&mut wires(&[arm])), Skip(_)));
    let mut plug = PLUG.to_vec();
    plug.push(arm);
    assert_eq!(keys::test(&mut wires(&plug)), Pass);
    // One key at a time still reads right while it is on, and no set of
    // three keys looks like it while it is off.
    let all: Vec<_> = (1..=5).flat_map(|w| (6..=9).map(move |r| (w, r))).collect();
    for (i, &a) in all.iter().enumerate() {
        let one = keys::scan(&mut wires(&[a]));
        assert_eq!(keys::scan(&mut wires(&[a, arm])), one | keys::ARM, "{a:?}");
        for (j, &b) in all[..i].iter().enumerate() {
            for &c in &all[..=j] {
                assert_eq!(keys::scan(&mut wires(&[a, b, c])) & keys::ARM, 0);
            }
        }
    }
}
#[test]
fn test_plug() {
    assert_eq!(keys::test(&mut wires(&PLUG)), Pass);
    assert!(matches!(keys::test(&mut wires(&[])), Skip(_)));
    // Any one of its wires open.
    for i in 0..PLUG.len() {
        let mut j = PLUG.to_vec();
        j.remove(i);
        assert!(matches!(keys::test(&mut wires(&j)), Fail(_)), "wire {i}");
    }
    // Any two of the twelve lines shorted, with the plug or without it.
    let lines: Vec<usize> = (0..=10).collect();
    for &a in &lines {
        for &b in &lines {
            if a >= b { continue }
            let mut j = PLUG.to_vec();
            j.push((a, b));
            let same = PLUG.contains(&(a, b)) || PLUG.contains(&(b, a)) || (a, b) == (1, 5);
            let r: Outcome = keys::test(&mut wires(&j));
            assert_eq!(r == Pass, same, "lines {a} and {b}: {r:?}");
        }
    }
    // A wire shorted to ground with no plug in.  On an A wire it only shows
    // once a key is pressed, which then never counts as that key.
    for a in 1..=10 {
        let r = keys::test(&mut wires(&[(a, 0)]));
        if [1, 3, 5].contains(&a) {
            assert!(matches!(r, Skip(_)));
            for row in 6..=9 {
                assert_ne!((keys::scan(&mut wires(&[(a, 0), (a, row)])) & keys::ALL).count_ones(), 1, "line {a}");
            }
        } else {
            assert!(matches!(r, Fail(_)), "line {a}");
        }
    }
    // Any diode half open.
    for d in [(0, 0), (0, 1), (1, 0), (1, 1), (2, 0)] {
        let mut n = wires(&PLUG);
        n.open.push(d);
        assert!(matches!(keys::test(&mut n), Fail(_)), "diode {d:?}");
    }
}

// ─── Debug lights ────────────────────────────────────────────────────────────

struct Tca {
    out: [u8; 2],
    dir: [u8; 2],
    /// Legs tied to ground.
    low: [u8; 2],
    /// Two light wires that touch.
    touch: Option<(u8, u8)>,
    missing: bool,
}
impl selftest_core::expander::Regs for Tca {
    fn read(&mut self, reg: u8) -> Option<[u8; 2]> {
        assert_eq!(reg, 0);
        let mut v = [0, 1].map(|p| (self.out[p] | self.dir[p]) & !self.low[p]);
        if let Some((a, b)) = self.touch {
            if v[0] & (1 << a) == 0 || v[0] & (1 << b) == 0 {
                v[0] &= !(1 << a | 1 << b);
            }
        }
        (!self.missing).then_some(v)
    }
    fn write(&mut self, reg: u8, v: [u8; 2]) -> bool {
        match reg {
            2 => self.out = v,
            6 => self.dir = v,
            _ => panic!(),
        }
        assert_eq!(self.dir[1], 0xFF, "never drives a grounded leg");
        !self.missing
    }
}
#[test]
fn debug_lights() {
    use selftest_core::expander::test;
    let good = || Tca { out: [0xFF; 2], dir: [0xFF; 2], low: [0, 0x80], touch: None, missing: false };
    assert_eq!(test(&mut good()), Ok(()));
    assert!(test(&mut Tca { low: [0, 0], ..good() }).is_err(), "leg 20 open");
    assert!(test(&mut Tca { low: [0, 0x88], ..good() }).is_err(), "spare leg low");
    assert!(test(&mut Tca { missing: true, ..good() }).is_err());
    for i in 0..8 {
        assert!(test(&mut Tca { low: [1 << i, 0x80], ..good() }).is_err());
        for j in 0..i {
            assert!(test(&mut Tca { touch: Some((j, i)), ..good() }).is_err());
        }
    }
}

// ─── 32 MB working memory ────────────────────────────────────────────────────

/// 1 MB is enough to try every fault; the real size is run once.
const SMALL: u32 = 1 << 20;
struct Aps {
    mem: Vec<u8>,
    id: [u8; 2],
    mode: u8,
    sixteen: bool,
    /// Wires of the 16 that are low, high, or joined to their neighbour above.
    low: u16,
    high: u16,
    join: u16,
    /// Address bits that never arrive.
    lost: u32,
    /// A cell that always reads 0 in one bit.
    dead: Option<usize>,
    /// Writing one cell also changes another one.
    couple: Option<(usize, usize)>,
    forgets: bool,
    /// Ignores the switch to 16 lines.
    stays8: bool,
    gone: bool,
    dead_bus: bool,
    /// The main chip restarted alone and left it in 16-line mode.
    was_reset: bool,
}
fn aps(size: u32) -> Aps {
    Aps {
        mem: vec![0x77; size as usize],
        id: [0x8D, 0xDF],
        mode: 0x40 | 1,
        sixteen: false,
        low: 0,
        high: 0,
        join: 0,
        lost: 0,
        dead: None,
        couple: None,
        forgets: false,
        stays8: false,
        gone: false,
        dead_bus: false,
        was_reset: false,
    }
}
impl Aps {
    fn wires(&self, w: u16) -> u16 {
        let mut w = w & !self.low | self.high;
        for i in 0..15 {
            if self.join >> i & 1 == 1 && w >> i & 3 != 3 {
                w &= !(3 << i);
            }
        }
        w
    }
    fn cross(&self, b: &mut psram::Block) {
        for c in b.chunks_exact_mut(2) {
            if self.sixteen {
                let w = self.wires(u16::from_le_bytes([c[0], c[1]]));
                c.copy_from_slice(&w.to_le_bytes());
            } else {
                c[0] = self.wires(c[0].into()) as u8;
                c[1] = self.wires(c[1].into()) as u8;
            }
        }
    }
}
impl Delay for Aps {
    fn delay_us(&mut self, us: u32) {
        if self.forgets && us >= 100_000 {
            self.mem[4096..4100].fill(0);
        }
    }
}
impl psram::Ram for Aps {
    fn reset(&mut self) -> bool {
        (self.mode, self.was_reset) = (1, true);
        !self.dead_bus
    }
    fn register(&mut self, r: u32) -> Option<u8> {
        assert!(self.was_reset, "reset comes first");
        let v = match r {
            _ if self.gone => 0,
            1 => self.id[0],
            2 => self.id[1],
            8 => self.mode,
            _ => panic!(),
        };
        (!self.dead_bus).then_some(self.wires(v.into()) as u8)
    }
    fn set_register(&mut self, r: u32, v: u8) -> bool {
        assert_eq!(r, 8);
        if !self.stays8 {
            self.mode = v;
        }
        true
    }
    fn lines(&mut self, sixteen: bool) -> bool {
        assert_eq!(sixteen, self.mode & 0x40 != 0, "chip and port agree");
        self.sixteen = sixteen;
        true
    }
}
impl psram::Mem for Aps {
    fn read(&mut self, at: u32, b: &mut psram::Block) -> bool {
        let a = (at & !self.lost) as usize;
        b.copy_from_slice(&self.mem[a..a + 64]);
        if let Some(d) = self.dead.filter(|d| (a..a + 64).contains(d)) {
            b[d - a] &= !4;
        }
        self.cross(b);
        true
    }
    fn write(&mut self, at: u32, b: &psram::Block) -> bool {
        let a = (at & !self.lost) as usize;
        let mut b = *b;
        self.cross(&mut b);
        self.mem[a..a + 64].copy_from_slice(&b);
        if let Some((from, to)) = self.couple {
            if (a..a + 64).contains(&from) {
                self.mem[to] ^= 1;
            }
        }
        true
    }
}
fn ram(change: impl FnOnce(&mut Aps)) -> (Result<(), &'static str>, psram::Found) {
    let mut m = aps(SMALL);
    change(&mut m);
    let mut f = psram::Found::default();
    let r = psram::test(&mut m, SMALL, &mut f);
    assert_eq!(m.mode & 0x40, if m.stays8 { m.mode & 0x40 } else { 0 }, "left as after power-on");
    (r, f)
}
/// The 100-leg board's memory: the same cells behind other commands.
struct Hyper {
    m: Aps,
    id: [[u8; 2]; 2],
    open: bool,
}
impl Delay for Hyper {
    fn delay_us(&mut self, us: u32) {
        self.m.delay_us(us);
    }
}
impl psram::Mem for Hyper {
    fn read(&mut self, at: u32, b: &mut psram::Block) -> bool {
        assert!(self.open);
        self.m.read(at, b)
    }
    fn write(&mut self, at: u32, b: &psram::Block) -> bool {
        assert!(self.open);
        self.m.write(at, b)
    }
}
impl hyper::Ram for Hyper {
    fn register(&mut self, at: u32) -> Option<[u8; 2]> {
        assert!(!self.open && at % 2 == 0);
        let v = self.id[at as usize / 2].map(|x| self.m.wires(x.into()) as u8);
        (!self.m.gone).then_some(v)
    }
    fn open(&mut self) -> bool {
        self.open = true;
        !self.m.dead_bus
    }
    fn close(&mut self) {
        self.open = false;
    }
}
fn hyper(size: u32, change: impl FnOnce(&mut Hyper)) -> (Result<(), &'static str>, psram::Found) {
    let mut h = Hyper { m: aps(size), id: [[0x0C, 0x81], [0, 1]], open: false };
    change(&mut h);
    let mut f = psram::Found::default();
    let r = hyper::test(&mut h, size, &mut f);
    assert!(!h.open || h.m.dead_bus, "left closed");
    (r, f)
}
#[test]
fn hyper_ram() {
    assert_eq!(hyper(hyper::SIZE, |_| ()), (Ok(()), psram::Found::default()));
    assert_eq!(hyper(SMALL, |h| h.m.gone = true).0, Err("no answer"));
    assert!(hyper(SMALL, |h| h.m.dead_bus = true).0.is_err());
    // The 16 MB one, and an older 8 MB one.
    assert!(hyper(SMALL, |h| h.id[0] = [0x0D, 0x81]).0.is_err());
    assert!(hyper(SMALL, |h| h.id[1] = [0, 0]).0.is_err());
    for i in 0..8 {
        assert!(hyper(SMALL, |h| h.m.low = 1 << i).0.is_err(), "D{i} low");
        assert!(hyper(SMALL, |h| h.m.high = 1 << i).0.is_err(), "D{i} high");
    }
    // One the ID happens not to show is named.
    assert_eq!(hyper(SMALL, |h| h.m.low = 1 << 5), (Err("bad data wires"), psram::Found { wires: 1 << 5, at: None }));
    assert!(hyper(SMALL, |h| h.m.lost = 1 << 12).0.is_err());
    assert!(hyper(SMALL, |h| h.m.dead = Some(700_001)).0.is_err());
    assert!(hyper(SMALL, |h| h.m.forgets = true).0.is_err());
}

#[test]
fn good_ram_full_size() {
    let mut f = psram::Found::default();
    assert_eq!(psram::test(&mut aps(psram::SIZE), psram::SIZE, &mut f), Ok(()));
    assert_eq!(f, psram::Found::default());
}
#[test]
fn faulty_ram() {
    assert!(ram(|m| m.gone = true).0.unwrap_err().starts_with("no answer"));
    assert!(ram(|m| m.dead_bus = true).0.is_err());
    assert_eq!(ram(|m| m.id[1] = 0xDD).0, Err("wrong size"));
    assert_eq!(ram(|m| m.id[0] = 0x81).0, Err("wrong ID"));
    assert_eq!(ram(|m| m.stays8 = true).0, Err("doesn't go to 16 lines"));
    for i in 0..16 {
        for high in [false, true] {
            let (r, f) = ram(|m| if high { m.high = 1 << i } else { m.low = 1 << i });
            assert!(r.is_err());
            // The registers may already be unreadable over wires 0 to 7.
            if r == Err("bad data wires") {
                assert_eq!(f.wires, 1 << i, "wire {i}");
            } else {
                assert!(i < 8, "wire {i}: {r:?}");
            }
        }
        if i < 15 {
            let (r, f) = ram(|m| m.join = 1 << i);
            assert!(r.is_err(), "wires {i} and {}", i + 1);
            if r == Err("bad data wires") && i != 7 {
                assert_eq!(f.wires, 3 << i);
            }
        }
    }
    for bit in 6..20 {
        assert!(ram(|m| m.lost = 1 << bit).0.is_err(), "address bit {bit}");
    }
    let (r, f) = ram(|m| m.dead = Some(700_001));
    assert_eq!((r, f.at), (Err("read back wrong data"), Some(700_001 & !63)));
    for c in [(100, 900_000), (900_000, 100)] {
        assert!(ram(|m| m.couple = Some(c)).0.is_err(), "{c:?}");
    }
    assert!(ram(|m| m.forgets = true).0.is_err());
}

// ─── The operator ────────────────────────────────────────────────────────────

struct Hands {
    g: guide::Guide,
    n: guide::Now,
}
impl Hands {
    fn new() -> Self {
        Hands { g: Default::default(), n: Default::default() }
    }
    fn wait(&mut self, ms: u32) {
        for _ in 0..ms / 15 {
            self.n.ms += 15;
            self.n.looking = self.g.ask() == guide::Ask::Look;
            self.g.tick(self.n);
        }
    }
    fn press(&mut self, ms: u32) {
        self.n.approve = true;
        self.wait(ms);
        self.n.approve = false;
        self.wait(60);
    }
    fn is(&self, t: Test) -> bool {
        self.g.done & t.bit() != 0
    }
}
#[test]
fn the_operator_goes_through_it_all() {
    use guide::Ask;
    let mut h = Hands::new();
    h.wait(100);
    assert_eq!(h.g.ask(), Ask::Look);
    h.press(200);
    assert!(h.is(Test::LightsSeen));
    assert_eq!(h.g.ask(), Ask::Keys(20));
    for k in 0..20 {
        h.n.places = 1 << k;
        h.wait(45);
        h.n.places = 0;
        h.wait(45);
        assert_eq!(h.g.ask(), Ask::Keys(19 - k));
    }
    assert!(!h.is(Test::Keys), "the yes to the lights isn't the APPROVE test");
    h.press(100);
    assert!(h.is(Test::Keys));
    // All off so far.
    assert_eq!(h.g.ask(), Ask::Flip(0b1111));
    h.n.places = keys::ARM;
    h.wait(45);
    assert_eq!(h.g.ask(), Ask::Flip(0b1110));
    h.n.switch = [true; 3];
    h.wait(45);
    assert_eq!(h.g.ask(), Ask::SetSwitches);
    assert!(!h.is(Test::Switches));
    h.n.places = 0;
    h.n.switch = [true, true, false];
    h.wait(45);
    assert!(h.is(Test::Switches));
    assert_eq!(h.g.ask(), Ask::Case);
    h.n.case = true;
    h.wait(45);
    assert!(h.is(Test::CaseSwitch));
    assert_eq!(h.g.ask(), Ask::Pc);
    h.n.serial = true;
    h.wait(15);
    assert_eq!(h.g.ask(), Ask::Pc);
    h.n.pc = true;
    h.wait(15);
    assert_eq!(h.g.ask(), Ask::Reset);
    // A restart keeps what was done.
    let mut g = guide::Guide::new(h.g.done | Test::ResetButton.bit(), 0);
    g.tick(h.n);
    assert_eq!(g.ask(), Ask::Cell);
    g.done |= Test::CoinCell.bit();
    assert_eq!(g.ask(), Ask::Nothing);
    // Somebody leaves the W72 off.
    h.n.switch[0] = false;
    g.tick(h.n);
    assert_eq!(g.ask(), Ask::SetSwitches);
}
#[test]
fn no_is_no() {
    let mut h = Hands::new();
    h.press(2500);
    assert_eq!(h.g.bad, Test::LightsSeen.bit());
    assert!(!h.is(Test::LightsSeen));
    h.press(100);
    assert!(!h.is(Test::LightsSeen), "a later press doesn't make it good");
}
#[test]
fn a_bouncing_contact_counts_as_nothing() {
    let mut h = Hands::new();
    for i in 0..200 {
        h.n.approve = i % 2 == 0;
        h.n.places = if i % 2 == 0 { 1 << (i / 2 % 20) } else { 0 };
        h.n.case = i % 2 == 0;
        h.wait(15);
    }
    assert_eq!((h.g.done, h.g.bad), (0, 0));
}
#[test]
fn two_keys_at_once_count_as_none() {
    let mut h = Hands::new();
    h.press(100);
    h.n.places = 3;
    h.wait(100);
    assert_eq!(h.g.ask(), guide::Ask::Keys(20));
}
#[test]
fn the_plug_passes_the_keys_and_has_to_come_out() {
    let mut h = Hands::new();
    (h.n.places, h.n.approve) = (keys::PLUG, true);
    h.wait(5000);
    assert!(h.is(Test::Keys));
    assert_eq!(h.g.bad, 0, "its OK wire isn't a held button");
    assert_eq!(h.g.ask(), guide::Ask::PullPlug);
    (h.n.places, h.n.approve) = (0, false);
    h.wait(60);
    assert_eq!(h.g.ask(), guide::Ask::Look);
    assert!(!h.is(Test::LightsSeen));
}
