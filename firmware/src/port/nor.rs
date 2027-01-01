//! Winbond W25Q512JV, the 64 MB flash of family 6: what goes over its
//! wires.  The board brings the wires ([`NorPort`]).
//!
//! Every instruction used here carries a four-byte address, so the chip's
//! address mode never matters, and none leaves it in a mode of its own.

use crate::storage::mirror::{MirrorChip, Wiped};
use crate::storage::wear::{Kind, Wear};
use pico2hsm_core::error::StorageError;
use pico2hsm_u5boot::flash::{PAGE, QUAD};

/// The flash's own erase unit and program unit.
const SECTOR: u32 = 4096;
const PROGRAM: u32 = 256;
pub const BYTES: u32 = 64 << 20;

pub trait NorPort {
    /// An instruction on one line, with an address and data if there are any.
    fn send(&mut self, op: u8, at: Option<u32>, data: &[u8]) -> bool;
    /// An instruction, then `buf` from one line.
    fn answer(&mut self, op: u8, buf: &mut [u8]) -> bool;
    /// 6C: address on one line, 8 clocks, `buf` from four lines.
    fn read(&mut self, at: u32, buf: &mut [u8]) -> bool;
    fn delay_us(&mut self, us: u32);
    /// A clock that runs on, for how long an erase took.
    fn now_us(&mut self) -> u32;
}

pub struct Nor<P>(pub P, pub Wear);

const POLL_US: u32 = 20;
/// Longest sector erase: 400 ms in the data sheet.
const BUSY_US: u32 = 1_000_000;
/// Quad enable, in status register 2.  Parts with a Q at the end have it
/// fixed at 1.
const QE: u8 = 2;

fn ok(r: bool, e: StorageError) -> Result<(), StorageError> {
    if r {
        Ok(())
    } else {
        Err(e)
    }
}

impl<P: NorPort> Nor<P> {
    pub const fn new(port: P) -> Self {
        Nor(port, Wear::NEW)
    }

    fn wait(&mut self) -> bool {
        for _ in 0..BUSY_US / POLL_US {
            let mut s = [0];
            if !self.0.answer(0x05, &mut s) {
                return false;
            }
            if s[0] & 1 == 0 {
                return true;
            }
            self.0.delay_us(POLL_US);
        }
        false
    }

    fn answers(&mut self) -> bool {
        let mut id = [0u8; 3];
        self.0.answer(0x9F, &mut id) && matches!(id, [0xEF, 0x40 | 0x70, 0x20])
    }

    /// A failure says something about a sector only if the chip is there.
    fn failed(&mut self, sector: u32, kind: Kind) -> bool {
        if self.answers() {
            self.1.note(sector, kind);
        }
        false
    }

    fn change(&mut self, op: u8, at: Option<u32>, data: &[u8]) -> bool {
        self.wait() && self.0.send(0x06, None, &[]) && self.0.send(op, at, data) && self.wait()
    }

    fn blank(&mut self, sector: u32) -> bool {
        let mut b = [0u8; 256];
        (0..SECTOR / 256)
            .all(|i| self.0.read(sector * SECTOR + i * 256, &mut b) && b.iter().all(|&x| x == 0xFF))
    }

    /// Unless it is blank already; read back.
    fn erase(&mut self, sector: u32) -> bool {
        if sector >= BYTES / SECTOR {
            return false;
        }
        if self.blank(sector) {
            return true;
        }
        let sent = self.wait()
            && self.0.send(0x06, None, &[])
            && self.0.send(0x21, Some(sector * SECTOR), &[]);
        let start = self.0.now_us();
        let done = sent && self.wait();
        let took = self.0.now_us().wrapping_sub(start);
        if !done || !self.blank(sector) {
            return self.failed(sector, Kind::EraseFailed);
        }
        self.1.erased(sector, took);
        true
    }

    /// Onto blank bytes; read back.
    fn program(&mut self, at: u32, data: &[u8]) -> bool {
        let (mut at, mut rest) = (at, data);
        let mut back = [0u8; PROGRAM as usize];
        while !rest.is_empty() {
            crate::watchdog::progress();
            let n = rest.len().min((PROGRAM - at % PROGRAM) as usize);
            let back = &mut back[..n];
            if !self.change(0x12, Some(at), &rest[..n])
                || !self.0.read(at, back)
                || *back != rest[..n]
            {
                return self.failed(at / SECTOR, Kind::WriteFailed);
            }
            self.1.wrote(1);
            at += n as u32;
            rest = &rest[n..];
        }
        true
    }

    pub fn wipe_sectors(&mut self, runs: &[(u32, u32)], each: &mut dyn FnMut()) -> Wiped {
        if !self.probe() {
            return Wiped::NoAnswer;
        }
        for s in runs.iter().flat_map(|&(first, n)| first..first + n) {
            each();
            if !self.erase(s) {
                return Wiped::Failed;
            }
        }
        Wiped::Yes
    }

    // For the slot of a new firmware (`pico2hsm_u5boot::flash::PageFlash`).
    pub fn page_read(&mut self, at: u32, buf: &mut [u8]) -> bool {
        in_range(at, buf.len()) && self.0.read(at, buf)
    }
    pub fn page_program(&mut self, at: u32, quad: &[u8; QUAD]) -> bool {
        in_range(at, QUAD) && self.program(at, quad)
    }
    pub fn page_erase(&mut self, page: u32) -> bool {
        const N: u32 = PAGE / SECTOR;
        (page * N..(page + 1) * N).all(|s| self.erase(s))
    }
}

fn in_range(at: u32, len: usize) -> bool {
    at as usize + len <= BYTES as usize
}

impl<P: NorPort> MirrorChip for Nor<P> {
    fn probe(&mut self) -> bool {
        // Out of whatever it was in when the processor was reset: an erase
        // (then the reset waits for nothing), deep power-down, or a mode.
        let _ = self.0.send(0xAB, None, &[]);
        self.0.delay_us(10);
        let _ = self.0.send(0x66, None, &[]) && self.0.send(0x99, None, &[]);
        self.0.delay_us(100);
        if !self.wait() || !self.answers() {
            return false;
        }
        let mut s = [0u8];
        if !self.0.answer(0x35, &mut s) {
            return false;
        }
        if s[0] & QE != 0 {
            return true;
        }
        // For good: the two data wires are never used as hold or protect.
        self.change(0x31, None, &[s[0] | QE]) && self.0.answer(0x35, &mut s) && s[0] & QE != 0
    }
    fn read(&mut self, offset: u32, buf: &mut [u8]) -> Result<(), StorageError> {
        let r = in_range(offset, buf.len()) && self.0.read(offset, buf);
        ok(r, StorageError::ReadError)
    }
    /// Only onto blank bytes, unlike the backup chips: the key store and the
    /// firmware's installer never do anything else.
    fn write(&mut self, offset: u32, data: &[u8]) -> Result<(), StorageError> {
        let r = in_range(offset, data.len()) && self.program(offset, data);
        ok(r, StorageError::WriteError)
    }
    fn erase_sector(&mut self, sector: u32) -> Result<(), StorageError> {
        ok(self.erase(sector), StorageError::EraseError)
    }
    fn wear(&mut self, f: &mut dyn FnMut(&mut Wear)) {
        f(&mut self.1);
    }
}

#[cfg(test)]
pub(crate) mod model {
    extern crate std;
    use super::*;
    use std::vec::Vec;

    /// The chip as far as [`Nor`] uses it.
    pub struct Chip {
        pub mem: Vec<u8>,
        pub qe: bool,
        pub dead: bool,
        enabled: bool,
        reset: bool,
        busy: u32,
        us: u32,
        /// Cells asked to go from 0 to 1 without an erase.
        pub refused: u32,
    }

    impl Chip {
        pub fn new(bytes: usize) -> Self {
            Chip {
                mem: std::vec![0xFF; bytes],
                qe: true,
                dead: false,
                enabled: false,
                reset: false,
                busy: 0,
                us: 0,
                refused: 0,
            }
        }
    }

    impl NorPort for Chip {
        fn send(&mut self, op: u8, at: Option<u32>, data: &[u8]) -> bool {
            if self.busy > 0 && op != 0x66 && op != 0x99 {
                return true;
            }
            let at = at.map(|a| a as usize);
            match (op, at, core::mem::take(&mut self.enabled)) {
                (0x06, None, _) => self.enabled = true,
                (0x66, ..) => self.reset = true,
                (0x99, ..) if self.reset => self.busy = 0,
                (0x31, None, true) => self.qe = data[0] & QE != 0,
                (0x12, Some(at), true) => {
                    let page = at & !255;
                    assert!(data.len() <= 256);
                    for (i, &d) in data.iter().enumerate() {
                        let m = &mut self.mem[page + (at + i) % 256];
                        self.refused += u32::from(!*m & d != 0);
                        *m &= d;
                    }
                    self.busy = 3;
                }
                (0x21, Some(at), true) => {
                    self.mem[at & !4095..][..4096].fill(0xFF);
                    self.busy = 9;
                }
                _ => {}
            }
            true
        }
        fn answer(&mut self, op: u8, buf: &mut [u8]) -> bool {
            buf.fill(0xFF);
            match op {
                _ if self.dead => {}
                0x05 => {
                    buf.fill(u8::from(self.busy > 0));
                    self.busy = self.busy.saturating_sub(1);
                }
                _ if self.busy > 0 => {}
                0x35 => buf.fill(u8::from(self.qe) * QE),
                0x9F => buf.copy_from_slice(&[0xEF, 0x40, 0x20]),
                _ => {}
            }
            true
        }
        fn read(&mut self, at: u32, buf: &mut [u8]) -> bool {
            if self.dead || self.busy > 0 || !self.qe {
                buf.fill(0xFF);
            } else {
                buf.copy_from_slice(&self.mem[at as usize..][..buf.len()]);
            }
            true
        }
        fn delay_us(&mut self, us: u32) {
            self.us += us;
        }
        fn now_us(&mut self) -> u32 {
            self.us
        }
    }

    #[test]
    fn it_programs_across_pages_and_erases_sectors() {
        let mut n = Nor::new(Chip::new(1 << 20));
        n.0.qe = false;
        assert!(n.probe() && n.0.qe);
        let data: Vec<u8> = (0..700).map(|i| i as u8).collect();
        n.write(4096 + 100, &data).unwrap();
        let mut b = std::vec![0; 700];
        n.read(4096 + 100, &mut b).unwrap();
        assert_eq!(b, data);
        // Onto something else: it says so.
        assert!(n.write(4096 + 100, &[0xFF; 4]).is_err());
        n.erase_sector(1).unwrap();
        // Blank already: that is no erase.
        n.erase_sector(1).unwrap();
        let (mut s, mut sector) = Default::default();
        n.wear(&mut |w| (s, sector) = (w.take_sums(|_| {}), w.take(1)));
        assert_eq!((s.pages, s.erases, s.events), (4, 1, [0, 1, 0, 0, 0, 0]));
        assert!(s.slowest_us >= 8 * POLL_US && sector == (1, 0, true));
        assert!(n.0.mem.iter().all(|&b| b == 0xFF));
        assert!(n.read(BYTES - 1, &mut [0; 2]).is_err());
        assert!(n.erase_sector(BYTES / 4096).is_err());
    }

    #[test]
    fn a_chip_that_is_gone_or_another_is_no_flash() {
        let mut n = Nor::new(Chip::new(1 << 16));
        n.0.dead = true;
        assert!(!n.probe() && n.write(0, &[1; 4]).is_err());
        n.wear(&mut |w| assert!(!w.noted()));
        assert_eq!(n.wipe_sectors(&[(0, 1)], &mut || {}), Wiped::NoAnswer);
    }
}
