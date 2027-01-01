//! The three outside memories, seen from their wires.

use emu_hw_h7::{answers, cut, hold, memory, power_off, switch};
use pico2hsm_core::error::StorageError;
use pico2hsm_firmware::port::nor::NorPort;
use pico2hsm_firmware::storage::mirror::SpiPort;
use pico2hsm_firmware::storage::vouched::OWN_SECTORS;

const CHIP_LEN: usize = 4 << 20;

/// An M95P32 as far as `mirror::M95p` uses it, byte by byte.
pub struct Eeprom {
    chip: usize,
    /// Bytes of the current frame so far.
    n: usize,
    op: u8,
    at: usize,
    enabled: bool,
    page: [u8; 512],
    len: usize,
    /// Status reads that still answer "busy".
    busy: u32,
}

impl Eeprom {
    pub fn new(chip: usize) -> Self {
        Eeprom {
            chip,
            n: 0,
            op: 0,
            at: 0,
            enabled: false,
            page: [0; 512],
            len: 0,
            busy: 0,
        }
    }
    fn mem(&self) -> &'static mut [u8] {
        memory(1 + self.chip)
    }
    fn status(&self) -> &'static mut u32 {
        &mut hold().chip_status[self.chip]
    }
    fn protected(&self) -> bool {
        *self.status() & 0x1C != 0
    }
    fn byte(&mut self, b: u8) -> u8 {
        if !answers(1 + self.chip) {
            self.op = 0;
            return 0xFF;
        }
        let n = self.n;
        self.n += 1;
        if n == 0 {
            self.op = b;
            self.at = 0;
            self.len = 0;
            return 0;
        }
        if self.busy > 0 && self.op != 0x05 {
            self.op = 0; // ignored while busy
        }
        match self.op {
            0x05 => {
                let s = u8::from(self.busy > 0);
                self.busy = self.busy.saturating_sub(1);
                s | u8::from(self.enabled) << 1 | *self.status() as u8
            }
            0x9F => [0x20, 0x00, 0x16].get(n - 1).copied().unwrap_or(0),
            0x03 | 0x02 | 0x20 if n < 4 => {
                self.at = (self.at << 8 | usize::from(b)) % CHIP_LEN;
                0
            }
            0x03 => {
                let v = self.mem()[self.at];
                self.at = (self.at + 1) % CHIP_LEN;
                v
            }
            0x01 if n == 1 => {
                self.page[0] = b;
                0
            }
            0x02 => {
                self.page[self.len % 512] = b;
                self.len += 1;
                0
            }
            _ => 0,
        }
    }
    /// Chip select went up: the write starts.
    fn execute(&mut self) {
        match self.op {
            0x06 if self.n == 1 => self.enabled = true,
            // The W pin is low while the backup lock is on.
            0x01 if self.enabled && self.n == 2 => {
                if hold().switches & switch::LOCK == 0 || *self.status() & 0x80 == 0 {
                    *self.status() = (self.page[0] & 0xDC).into();
                }
                self.enabled = false;
            }
            0x02 | 0x20 if self.protected() => self.enabled = false,
            0x02 if self.enabled && self.len > 0 => {
                let (page, start) = (self.at & !511, self.at % 512);
                let half = cut().then_some(self.len / 2);
                for i in 0..half.unwrap_or(self.len) {
                    self.mem()[page + (start + i) % 512] = self.page[i % 512];
                }
                if half.is_some() {
                    power_off()
                }
                (self.enabled, self.busy) = (false, 3);
            }
            0x20 if self.enabled && self.n == 4 => {
                let s = self.at & !4095;
                let torn = cut();
                self.mem()[s..s + if torn { 2048 } else { 4096 }].fill(0xFF);
                if torn {
                    power_off()
                }
                (self.enabled, self.busy) = (false, 3);
            }
            _ => {}
        }
        self.op = 0;
    }
}

impl SpiPort for Eeprom {
    fn select(&mut self, on: bool) {
        if !on && self.n > 0 {
            self.execute();
        }
        self.n = 0;
    }
    fn transfer(&mut self, buf: &mut [u8]) -> Result<(), StorageError> {
        for b in buf {
            *b = self.byte(*b);
        }
        Ok(())
    }
    fn delay_us(&mut self, _: u32) {}
}

/// The W25Q512JV as far as `port::nor` uses it; only its first part exists.
#[derive(Default)]
pub struct BigFlash {
    enabled: bool,
    reset: bool,
    /// Status reads that still answer "busy".
    busy: u32,
}

impl NorPort for BigFlash {
    fn now_us(&mut self) -> u32 {
        embassy_time::Instant::now().as_micros() as u32
    }
    fn send(&mut self, op: u8, at: Option<u32>, data: &[u8]) -> bool {
        if !answers(0) || (self.busy > 0 && op != 0x66 && op != 0x99) {
            return true;
        }
        let enabled = core::mem::take(&mut self.enabled);
        match (op, at.map(|a| a as usize)) {
            (0x06, None) => self.enabled = true,
            (0x66, None) => self.reset = true,
            (0x99, None) if self.reset => self.busy = 0,
            (0x12, Some(at)) if enabled && data.len() <= 256 => {
                let page = &mut memory(0)[at & !255..][..256];
                let half = cut().then_some(data.len() / 2);
                for (i, &d) in data[..half.unwrap_or(data.len())].iter().enumerate() {
                    let m = &mut page[(at + i) % 256];
                    if !*m & d != 0 {
                        hold().refused += 1;
                    }
                    *m &= d;
                }
                if half.is_some() {
                    power_off()
                }
                self.busy = 3;
            }
            (0x21, Some(at)) if enabled => {
                let torn = cut();
                memory(0)[at & !4095..][..if torn { 2048 } else { 4096 }].fill(0xFF);
                if torn {
                    power_off()
                }
                self.busy = 3;
            }
            _ => {}
        }
        true
    }
    fn answer(&mut self, op: u8, buf: &mut [u8]) -> bool {
        buf.fill(0xFF);
        match op {
            _ if !answers(0) => {}
            0x05 => {
                buf.fill((self.busy > 0).into());
                self.busy = self.busy.saturating_sub(1);
            }
            // Quad enable is fixed.
            0x35 => buf.fill(2),
            0x9F if self.busy == 0 => buf.copy_from_slice(&[0xEF, 0x40, 0x20]),
            _ => {}
        }
        true
    }
    fn read(&mut self, at: u32, buf: &mut [u8]) -> bool {
        match memory(0)
            .get(at as usize..)
            .and_then(|m| m.get(..buf.len()))
        {
            Some(m) if answers(0) && self.busy == 0 => buf.copy_from_slice(m),
            _ => buf.fill(0xFF),
        }
        true
    }
    fn delay_us(&mut self, _: u32) {}
}

/// For the host: how many bytes of the key store's sectors aren't blank on
/// the flash, backup A and backup B.
pub fn left() -> [u32; 3] {
    [0, 1, 2].map(|i| {
        let m = memory(i);
        OWN_SECTORS
            .iter()
            .flat_map(|&(first, n)| &m[first as usize * 4096..(first + n) as usize * 4096])
            .filter(|&&b| b != 0xFF)
            .count() as u32
    })
}
