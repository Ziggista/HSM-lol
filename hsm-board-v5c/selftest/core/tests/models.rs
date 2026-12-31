//! Each check against a working model of its chip, then against the faults a
//! factory makes: a missing chip, an open or shorted wire, two swapped ones.
use selftest_core::{keys, memory, quad, secure, w72, Delay, Fail, Outcome, Pass, Skip};
use std::{cell::RefCell, collections::HashMap, rc::Rc};

// ─── Backup chips ────────────────────────────────────────────────────────────

struct M95 {
    mem: Vec<u8>,
    wel: bool,
    busy: u32,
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
    Rc::new(RefCell::new(M95 { mem: vec![0xA5; 1 << 20], wel: false, busy: 0 }))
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
            0x9F => b[1..4].copy_from_slice(&[0x20, 0, 0x14]),
            0x05 => b[1] = (c.busy > 0) as u8 | (c.wel as u8) << 1,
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
    let (x, y) = (m95(), m95());
    let mut p = [
        Port { chip: x.clone(), fault: a },
        Port { chip: if same { x } else { y }, fault: b },
    ];
    let s = [memory::start(&mut p[0], 1), memory::start(&mut p[1], 2)];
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
        (BadByte, "read back wrong data"),
    ] {
        let r = backups(f, None, false);
        assert_eq!(r, [Err(why), Ok(())]);
        assert_eq!(backups(None, f, false), [Ok(()), Err(why)]);
    }
    assert!(backups(MosiLow, None, false)[0].is_err());
}
#[test]
fn two_selects_on_one_chip() {
    let r = backups(SpiFault::None, SpiFault::None, true);
    assert_eq!(r[0], Err("shares its wires with the other chip"));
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
                let s = self.mem.entry(a & !4095).or_insert([0x33; 4096]);
                for (i, x) in bytes.iter().enumerate() {
                    s[(a & 4095) as usize + i] &= x;
                }
                (self.wel, self.busy) = (false, 700);
            }
            (0x13 | 0x6C, Read(b)) => {
                assert_eq!((op == 0x6C, if op == 0x6C { 8 } else { 0 }), (four, dummy));
                let s = self.mem.get(&(a & !4095)).copied().unwrap_or([0x33; 4096]);
                for (i, x) in b.iter_mut().enumerate() {
                    *x = self.lines(s[(a & 4095) as usize + i], four);
                }
            }
            _ => panic!("unexpected command {op:02X}"),
        }
        true
    }
}

#[test]
fn good_flash() {
    let mut f = w25();
    assert_eq!(quad::test(&mut f, 7), Ok(()));
    assert!(f.mem.values().all(|s| s.iter().all(|&x| x == 0xFF)), "left empty");
    let mut im = w25();
    im.id[1] = 0x70;
    im.qe = false;
    assert!(quad::test(&mut im, 7).unwrap_err().starts_with("four-line mode is off"));
}
#[test]
fn faulty_flash() {
    for line in 0..4 {
        let mut f = w25();
        f.stuck = 1 << line;
        assert!(quad::test(&mut f, 7).is_err(), "IO{line} stuck");
    }
    for bit in [20, 24, 25] {
        let mut f = w25();
        f.lost = 1 << bit;
        assert!(quad::test(&mut f, 7).is_err(), "address bit {bit}");
    }
    let mut f = w25();
    f.swap23 = true;
    assert_eq!(quad::test(&mut f, 7), Err("reading on four lines fails"));
    let mut f = w25();
    f.id[2] = 0x19;
    assert_eq!(quad::test(&mut f, 7), Err("wrong size or version"));
    let mut f = w25();
    f.dead_bus = true;
    assert!(quad::test(&mut f, 7).is_err());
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
    Nxp { power: true, needs, mode: 9, held: false, since: 0, firmware: false, open: false, pullup: true, out: vec![] }
}
impl Delay for Nxp {
    fn delay_us(&mut self, us: u32) {
        self.since += us;
    }
}
impl w72::Link for Nxp {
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
    assert!(matches!(why(|l| l.power = false), Skip(_)));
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
    assert!(matches!(keys::test(&mut wires(&[arm])), Fail(m) if m.contains("switch 5")));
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
    /// What port 1 reads as inputs with nothing tied low.
    pull: u8,
}
impl selftest_core::expander::Regs for Tca {
    fn read(&mut self, reg: u8) -> Option<[u8; 2]> {
        assert_eq!(reg, 0);
        // Port 1's fifth leg has a pull-down that beats the chip's pull-up.
        let weak = [0xFF, self.pull];
        let mut v = [0, 1].map(|p| (self.out[p] & !self.dir[p] | self.dir[p] & weak[p]) & !self.low[p]);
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
        assert_eq!(self.dir[1] | 0x10, 0xFF, "never drives the switches");
        !self.missing
    }
}
#[test]
fn debug_lights() {
    use selftest_core::expander::{test, Board};
    let good = |low| Tca { out: [0xFF; 2], dir: [0xFF; 2], low: [0, low], touch: None, missing: false, pull: 0xEF };
    // Low legs: 1 = switch 6 on, 2 = LOADER open, 4 = switch 8 on, 0x20 = switch 7 on.
    assert_eq!(test(&mut good(0x82)), Ok(Board { w72_on: false, loader: false, spare: false, locked: false }));
    assert_eq!(test(&mut good(0x83)), Ok(Board { w72_on: true, loader: false, spare: false, locked: false }));
    assert_eq!(test(&mut good(0x81)), Ok(Board { w72_on: true, loader: true, spare: false, locked: false }));
    assert_eq!(test(&mut good(0x86)), Ok(Board { w72_on: false, loader: false, spare: false, locked: true }));
    assert!(test(&mut good(0xA2)).unwrap().spare);
    // The APPROVE lights: no pull-down, then a wire shorted to ground.
    assert!(test(&mut Tca { pull: 0xFF, ..good(0x82) }).is_err());
    assert!(test(&mut good(0x92)).is_err());
    assert!(test(&mut good(0)).is_err());
    assert!(test(&mut good(0xC0)).is_err());
    assert!(test(&mut Tca { missing: true, ..good(0x80) }).is_err());
    for i in 0..8 {
        assert!(test(&mut Tca { low: [1 << i, 0x80], ..good(0) }).is_err());
        if i > 0 {
            assert!(test(&mut Tca { touch: Some((i - 1, i)), ..good(0x80) }).is_err());
        }
    }
}
