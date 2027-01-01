//! What the emulated board of family 6 keeps through a reset, for the
//! loader and the firmware: the main chip's own flash, the 64 MB flash, the
//! two M95P32, and the lines to the host.  All of it is in the external RAM
//! of QEMU's mps2-an500, which a reset leaves alone.
//!
//! ```text
//! 6000_0000  1 MiB   the firmware that runs (on the board: in the PSRAM)
//! 6010_0000  5 MiB   the first part of the 64 MB flash
//! 6060_0000  4 MiB   backup A
//! 60A0_0000  4 MiB   backup B
//! 60E0_0000  64 KiB  the main chip's flash, then a byte for each 16 of it
//! 60E2_0000          [`Hold`]
//! 0010_0000  192 KiB where its pieces run (on the board: ITCM)
//! 2010_0000  1 MiB   the firmware a new board comes with (from the host)
//! ```
#![no_std]

use pico2hsm_u5boot::flash::{PageFlash, PAGE, QUAD};
use pico2hsm_u5boot::outside::{Slot, IMAGE_AT, IMAGE_MAX, PAGES, SECTOR};

pub const RUN: usize = 0x6000_0000;
/// Plain memory in place of the code memory inside the chip.
pub const CODE: usize = 0x0010_0000;
/// The 64 MB flash, backup A, backup B.
pub const MEMORIES: [usize; 3] = [0x6010_0000, 0x6060_0000, 0x60A0_0000];
pub const LENGTHS: [usize; 3] = [5 << 20, 4 << 20, 4 << 20];
const INSIDE: usize = 0x60E0_0000;
const INSIDE_LEN: usize = (PAGES * PAGE) as usize;
const STATE: usize = 0x60E1_0000;
const HOLD: usize = 0x60E2_0000;
const FACTORY: usize = 0x2010_0000;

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
    pub writes: u32,
    /// Rules of the chips broken.
    pub refused: u32,
    pub noise: u64,
    /// Status registers of the two backup chips.
    pub chip_status: [u32; 2],
    /// DIP switches and faults ([`switch`]).
    pub switches: u32,
    /// Which memory the loader took the firmware from.
    pub from: u32,
    /// The clock runs this much faster, unless 0.
    pub haste: u32,
}

/// Bits of [`Hold::switches`].
pub mod switch {
    pub const ARM: u32 = 1;
    pub const LOCK: u32 = 2;
    pub const W72: u32 = 4;
    /// The light chip doesn't answer.
    pub const NO_EXPANDER: u32 = 8;
    /// This memory doesn't answer; the next two bits: the next two.
    pub const NO_FLASH: u32 = 16;
    /// A key board is plugged in.
    pub const KEYS: u32 = 128;
}

/// Emulated hardware: everything may touch it at any time, one word at a
/// time, on one core.
#[allow(clippy::mut_from_ref)]
pub fn hold() -> &'static mut Hold {
    // SAFETY: zeroed at power-on, used by nothing else; test code.
    let h = unsafe { &mut *(HOLD as *mut Hold) };
    if h.ready != 0x600D_0007 {
        h.ready = 0x600D_0007;
        bytes(INSIDE, INSIDE_LEN).fill(0xFF);
        bytes(STATE, INSIDE_LEN / QUAD).fill(ERASED);
        for (at, len) in MEMORIES.into_iter().zip(LENGTHS) {
            bytes(at, len).fill(0xFF);
            bytes(at + IMAGE_AT as usize, IMAGE_MAX as usize)
                .copy_from_slice(bytes(FACTORY, IMAGE_MAX as usize));
        }
    }
    h
}

/// Any of the board's memory.
#[allow(clippy::mut_from_ref)]
pub fn bytes(at: usize, len: usize) -> &'static mut [u8] {
    // SAFETY: as above.
    unsafe { core::slice::from_raw_parts_mut(at as *mut u8, len) }
}

pub fn memory(i: usize) -> &'static mut [u8] {
    bytes(MEMORIES[i], LENGTHS[i])
}

/// It is fitted and works.
pub fn answers(i: usize) -> bool {
    hold().switches & switch::NO_FLASH << i == 0
}

/// Count one write.  `true`: the power goes now, in the middle of it.
pub fn cut() -> bool {
    let h = hold();
    h.writes += 1;
    if h.fuel == 0 {
        return false;
    }
    h.fuel -= 1;
    h.fuel == 0
}

pub fn power_off() -> ! {
    cortex_m::peripheral::SCB::sys_reset()
}

/// The main chip's own flash, with its rules: 16 bytes at a time, once per
/// erase, unreadable after a cut.
pub struct Inside;

impl PageFlash for Inside {
    fn read(&self, at: u32, buf: &mut [u8]) -> bool {
        let at = at as usize;
        buf.copy_from_slice(&bytes(INSIDE, INSIDE_LEN)[at..at + buf.len()]);
        let last = (at + buf.len()).div_ceil(QUAD);
        let sound = bytes(STATE, INSIDE_LEN / QUAD)[at / QUAD..last]
            .iter()
            .all(|&s| s != TORN);
        if !sound {
            buf.fill(0x5A);
        }
        sound
    }
    fn program(&self, at: u32, quad: &[u8; QUAD]) -> bool {
        let at = at as usize;
        let state = &mut bytes(STATE, INSIDE_LEN / QUAD)[at / QUAD];
        if at % QUAD != 0 || (*state != ERASED && *quad != [0; QUAD]) {
            hold().refused += 1;
            return false;
        }
        if cut() {
            *state = TORN;
            power_off()
        }
        *state = WRITTEN;
        bytes(INSIDE + at, QUAD).copy_from_slice(quad);
        true
    }
    fn erase(&self, page: u32) -> bool {
        let (at, len) = ((page * PAGE) as usize, PAGE as usize);
        let state = &mut bytes(STATE, INSIDE_LEN / QUAD)[at / QUAD..(at + len) / QUAD];
        if cut() {
            state.fill(TORN);
            power_off()
        }
        state.fill(ERASED);
        bytes(INSIDE + at, len).fill(0xFF);
        true
    }
}

/// A memory as the loader sees it: read only.
pub struct ReadOnly(pub usize);

impl Slot for ReadOnly {
    fn read(&mut self, at: u32, buf: &mut [u8]) -> bool {
        if !answers(self.0) {
            buf.fill(0xFF);
            return true;
        }
        buf.copy_from_slice(&memory(self.0)[(IMAGE_AT + at) as usize..][..buf.len()]);
        true
    }
    fn replace(&mut self, _: u32, _: &[u8; SECTOR]) -> bool {
        false
    }
}

/// The serial ports of the machine.
pub struct Uart(pub usize);
pub const HOST: Uart = Uart(0x4000_4000);
/// To the model of the secure chip, which runs on the host.
pub const SECURE_CHIP: Uart = Uart(0x4000_5000);

impl Uart {
    fn reg(&self, at: usize) -> *mut u32 {
        (self.0 + at) as *mut u32
    }
    // SAFETY (all): the CMSDK UART's registers.
    pub fn init(&self) {
        unsafe {
            self.reg(0x10).write_volatile(16);
            self.reg(0x08).write_volatile(0b11);
        }
    }
    pub fn try_get(&self) -> Option<u8> {
        unsafe { (self.reg(4).read_volatile() & 2 != 0).then(|| self.reg(0).read_volatile() as u8) }
    }
    pub fn get(&self) -> u8 {
        loop {
            if let Some(b) = self.try_get() {
                return b;
            }
        }
    }
    pub fn put(&self, b: u8) {
        unsafe {
            while self.reg(4).read_volatile() & 1 != 0 {}
            self.reg(0).write_volatile(b.into());
        }
    }
    /// kind, length (2 bytes, little-endian), data
    pub fn frame(&self, kind: u8, data: &[u8]) {
        self.put(kind);
        for b in (data.len() as u16).to_le_bytes() {
            self.put(b);
        }
        for &b in data {
            self.put(b);
        }
    }
}
