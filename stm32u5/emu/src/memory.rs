//! Memory that stays through a reset: internal flash with the chip's rules,
//! the two M95P08, and what the backup registers hold.  All of it is in the
//! machine's external RAM, which a reset leaves alone.

use pico2hsm_core::error::StorageError;
use pico2hsm_firmware::storage::flash_layout as fl;
use pico2hsm_firmware::storage::mirror::SpiPort;
use pico2hsm_u5boot::flash::{PageFlash, PAGE, QUAD};
use pico2hsm_u5boot::map;

const FLASH: usize = 0x8000_0000;
const FLASH_LEN: usize = 4 << 20;
/// One byte for each 16 of flash.
const STATE: usize = 0x8040_0000;
const CHIPS: [usize; 2] = [0x8050_0000, 0x8060_0000];
const CHIP_LEN: usize = 1 << 20;
const HOLD: usize = 0x8070_0000;
/// The big flash, a small one here.
const BULK: usize = 0x8080_0000;
const BULK_LEN: usize = 1 << 20;

const ERASED: u8 = 1;
const WRITTEN: u8 = 2;
const TORN: u8 = 3;

#[repr(C)]
pub struct Hold {
    /// Set by the host for each device (QEMU's loader device).
    pub seed: u64,
    pub device: u32,
    _gap: u32,
    ready: u32,
    pub boots: u32,
    pub by_watchdog: u32,
    pub scratch: [u32; 4],
    /// The power goes in the middle of this many writes from now; 0: stays.
    pub fuel: u32,
    /// Only the records of PIN tries count for `fuel`.
    pub only_tries: u32,
    pub writes: u32,
    pub refused: u32,
    pub noise: u64,
    /// Status registers of the two memory chips.
    pub chip_status: [u32; 2],
    /// DIP switches ([`switch`]).
    pub switches: u32,
}

/// Bits of [`Hold::switches`].
pub mod switch {
    pub const ARM: u32 = 1;
    pub const LOCK: u32 = 2;
    pub const W72: u32 = 4;
    /// The light chip doesn't answer.
    pub const NO_EXPANDER: u32 = 8;
    /// Memory chip B doesn't answer.
    pub const NO_CHIP_B: u32 = 16;
    /// A key board is plugged in.
    pub const KEYS: u32 = 32;
}

/// Emulated hardware: everything may touch it at any time, one word at a
/// time, on one core.
#[allow(clippy::mut_from_ref)]
pub fn hold() -> &'static mut Hold {
    // SAFETY: zeroed at power-on, used by nothing else; test code.
    let h = unsafe { &mut *(HOLD as *mut Hold) };
    if h.ready != 0x600D_0001 {
        h.ready = 0x600D_0001;
        bytes(FLASH, FLASH_LEN).fill(0xFF);
        bytes(STATE, FLASH_LEN / QUAD).fill(ERASED);
        for c in CHIPS {
            bytes(c, CHIP_LEN).fill(0xFF);
        }
        bytes(BULK, BULK_LEN).fill(0xFF);
    }
    h
}

fn bytes(at: usize, len: usize) -> &'static mut [u8] {
    // SAFETY: as above.
    unsafe { core::slice::from_raw_parts_mut(at as *mut u8, len) }
}

/// A record of a PIN's tries (`storage::retry_counter`), not one of the other
/// values in the same log: the RSA stock writes those by itself.
fn is_try(at: usize, quad: &[u8; QUAD]) -> bool {
    // One sector of the store is one page here.
    let first = fl::RETRY_COUNTER_OFFSET / fl::SECTOR;
    let log = first..first + fl::RETRY_COUNTER_SECTORS;
    log.contains(&(at as u32 / PAGE)) && quad[0] == b'R'
}

/// Count one write.  `true`: the power goes now, in the middle of it.
fn cut(is_try: bool) -> bool {
    let h = hold();
    h.writes += 1;
    if h.fuel == 0 || (h.only_tries != 0 && !is_try) {
        return false;
    }
    h.fuel -= 1;
    h.fuel == 0
}

fn power_off() -> ! {
    cortex_m::peripheral::SCB::sys_reset()
}

/// Where the loader leaves the image; the emulator runs its own code.
pub fn installed_image() -> *const u8 {
    (FLASH + (map::IMAGE * PAGE) as usize) as *const u8
}

pub struct RamFlash;

impl PageFlash for RamFlash {
    fn read(&self, at: u32, buf: &mut [u8]) -> bool {
        let at = at as usize;
        buf.copy_from_slice(&bytes(FLASH, FLASH_LEN)[at..at + buf.len()]);
        let last = (at + buf.len()).div_ceil(QUAD);
        let sound = bytes(STATE, FLASH_LEN / QUAD)[at / QUAD..last]
            .iter()
            .all(|&s| s != TORN);
        if !sound {
            buf.fill(0x5A);
        }
        sound
    }
    fn program(&self, at: u32, quad: &[u8; QUAD]) -> bool {
        let at = at as usize;
        let state = &mut bytes(STATE, FLASH_LEN / QUAD)[at / QUAD];
        if at % QUAD != 0 || (*state != ERASED && *quad != [0; QUAD]) {
            hold().refused += 1;
            return false;
        }
        if cut(is_try(at, quad)) {
            *state = TORN;
            power_off()
        }
        *state = WRITTEN;
        bytes(FLASH + at, QUAD).copy_from_slice(quad);
        true
    }
    fn erase(&self, page: u32) -> bool {
        let (at, len) = ((page * PAGE) as usize, PAGE as usize);
        let state = &mut bytes(STATE, FLASH_LEN / QUAD)[at / QUAD..(at + len) / QUAD];
        if cut(false) {
            // Some cells erased, some not, some neither.
            for (i, s) in state.iter_mut().enumerate() {
                match i % 3 {
                    0 => *s = TORN,
                    1 => {
                        *s = ERASED;
                        bytes(FLASH + at + i * QUAD, QUAD).fill(0xFF);
                    }
                    _ => {}
                }
            }
            power_off()
        }
        state.fill(ERASED);
        bytes(FLASH + at, len).fill(0xFF);
        true
    }
}

/// An M95P08 as far as `mirror::M95p` uses it, byte by byte.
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
        bytes(CHIPS[self.chip], CHIP_LEN)
    }
    fn status(&self) -> &'static mut u32 {
        &mut hold().chip_status[self.chip]
    }
    fn protected(&self) -> bool {
        *self.status() & 0x1C != 0
    }
    fn byte(&mut self, b: u8) -> u8 {
        if self.chip == 1 && hold().switches & switch::NO_CHIP_B != 0 {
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
            0x9F => [0x20, 0x00, 0x14].get(n - 1).copied().unwrap_or(0),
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
                let half = cut(false).then_some(self.len / 2);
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
                let torn = cut(false);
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

/// The big flash: `erase` takes a few looks at it.
pub struct Big(pub u32);

impl pico2hsm_firmware::port::zeroise::Bulk for Big {
    fn probe(&mut self) -> Option<u32> {
        Some(BULK_LEN as u32)
    }
    fn read(&mut self, at: u32, buf: &mut [u8]) -> bool {
        buf.copy_from_slice(&bytes(BULK, BULK_LEN)[at as usize..][..buf.len()]);
        true
    }
    fn erase(&mut self) -> bool {
        self.0 = 4;
        true
    }
    fn busy(&mut self) -> bool {
        self.0 -= 1;
        if self.0 == 0 {
            bytes(BULK, BULK_LEN).fill(0xFF);
        }
        self.0 > 0
    }
    fn sleep_ms(&mut self, ms: u32) {
        embassy_time::block_for(embassy_time::Duration::from_millis(ms.into()));
    }
}

/// For the host: how many bytes aren't blank in the main chip's store, in
/// each memory chip, and in the big flash.
pub fn left() -> [u32; 4] {
    use pico2hsm_u5boot::map;
    let count = |at, len| bytes(at, len).iter().filter(|&&b| b != 0xFF).count() as u32;
    let page = PAGE as usize;
    let (from, to) = (map::STORE as usize * page, map::END as usize * page);
    [
        count(FLASH + from, to - from),
        count(CHIPS[0], CHIP_LEN),
        count(CHIPS[1], CHIP_LEN),
        count(BULK, BULK_LEN),
    ]
}

pub fn soil_big() {
    bytes(BULK, BULK_LEN)[12_345] = 1;
}

/// Garbage in one of the three copies of the key store.
pub fn damage(copy: u8) {
    use pico2hsm_u5boot::map;
    if let Some(&at) = CHIPS.get(usize::from(copy)) {
        for (i, b) in bytes(at, CHIP_LEN).iter_mut().enumerate() {
            *b = (i * 7) as u8 ^ 0x5A;
        }
    } else {
        let (from, to) = (map::KEYSTORE * PAGE, map::END * PAGE);
        bytes(STATE, FLASH_LEN / QUAD)[from as usize / QUAD..to as usize / QUAD].fill(TORN);
    }
}
