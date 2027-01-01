//! Reads of the image outside.  The memory protection stops them, and the
//! fault handler does them instead: a constant from a checked copy of its
//! page, anything else as it is.
//!
//! "Anything else" is only read by code that looks at the image as a whole
//! (is it signed, is it the same as the copies on the flash), which decides
//! by the signature or by comparing, and the signature block itself.

use crate::{copy, layout, mpu, refused, sha256, Hash, PAGE, SIZE};

/// Checked copies of pages, at the end of the code memory: `inside.py` ends
/// the work area there (`PAGES`).  Each page can be in one of two places.
const SETS: usize = 4;
pub const PAGES: u32 = 2 * SETS as u32 * PAGE;
/// Number of the page + 1 in each place; the one used last comes first.
static mut HOLDS: [[u32; 2]; SETS] = [[0; 2]; SETS];
/// Which of the two places that is.
static mut NEWEST: [usize; SETS] = [0; SETS];

/// Reads done here, and pages brought in, since the start.
static mut READS: u32 = 0;
static mut FETCHED: u32 = 0;

pub fn counts() -> (u32, u32) {
    // SAFETY: two words, read whole.
    unsafe {
        (
            core::ptr::addr_of!(READS).read_volatile(),
            core::ptr::addr_of!(FETCHED).read_volatile(),
        )
    }
}

/// The word at `at`, which is aligned and in the image.
unsafe fn word(at: u32) -> u32 {
    let l = layout();
    let page = at.wrapping_sub(l.cold) / PAGE;
    if at < l.cold || page >= l.pages {
        return mpu::open(false, || (at as *const u32).read_volatile());
    }
    let set = page as usize % SETS;
    let holds = HOLDS.get_unchecked_mut(set);
    let newest = NEWEST.get_unchecked_mut(set);
    if *holds.get_unchecked(*newest & 1) != page + 1 {
        *newest = (*newest ^ 1) & 1;
    }
    let here = l.base + SIZE - PAGES + (2 * set as u32 + (*newest as u32 & 1)) * PAGE;
    let have = holds.get_unchecked_mut(*newest & 1);
    if *have != page + 1 {
        *have = 0;
        FETCHED = FETCHED.wrapping_add(1);
        let want: &Hash = &*l.page_hashes.add(page as usize);
        let mut tries = 0;
        loop {
            mpu::open(true, || copy(l.cold + page * PAGE, here, PAGE));
            if sha256::digest(here, PAGE) == *want {
                break;
            }
            tries += 1;
            if tries == 3 {
                refused(1);
            }
        }
        *have = page + 1;
    }
    ((here + (at % PAGE & !3)) as *const u32).read_volatile()
}

unsafe fn fetch(at: u32, bytes: u32) -> u32 {
    let low = at & 3;
    let mut v = word(at & !3) >> (8 * low);
    if low + bytes > 4 {
        v |= word((at & !3) + 4) << (32 - 8 * low);
    }
    match bytes {
        1 => v & 0xFF,
        2 => v & 0xFFFF,
        _ => v,
    }
}

/// What `inside_fault` has put on the stack, then what the processor had.
#[repr(C)]
struct Stopped {
    _pad: u32,
    r4_11: [u32; 8],
    back: u32,
    r0_3: [u32; 4],
    r12: u32,
    lr: u32,
    pc: u32,
    psr: u32,
    /// Only if `back` says so; the processor fills it when this handler
    /// uses a floating point register for the first time.
    s0_15: [u32; 16],
}

impl Stopped {
    fn floats(&self) -> bool {
        self.back & 1 << 4 == 0
    }
    fn sp(&self) -> u32 {
        let frame = self.r0_3.as_ptr() as u32;
        frame + if self.floats() { 104 } else { 32 } + (self.psr >> 9 & 1) * 4
    }
    fn get(&self, r: u32) -> u32 {
        match r {
            0..=3 => self.r0_3[r as usize & 3],
            4..=11 => self.r4_11[(r as usize - 4) & 7],
            12 => self.r12,
            13 => self.sp(),
            14 => self.lr,
            _ => (self.pc + 4) & !3,
        }
    }
    /// `false`: not a register that a compiler loads like this.
    fn set(&mut self, r: u32, v: u32) -> bool {
        match r {
            0..=3 => self.r0_3[r as usize & 3] = v,
            4..=11 => self.r4_11[(r as usize - 4) & 7] = v,
            12 => self.r12 = v,
            14 => self.lr = v,
            _ => return false,
        }
        true
    }
    unsafe fn set_float(&mut self, s: u32, v: u32) {
        if s < 16 && self.floats() {
            // Makes the processor store them first.
            core::arch::asm!("vmrs {0}, fpscr", out(reg) _, options(nostack));
            (self.s0_15.as_mut_ptr().add(s as usize & 15)).write_volatile(v);
            return;
        }
        // They are still in the processor.
        let low = s < 16;
        let mut all = [0u32; 16];
        if low {
            core::arch::asm!("vstmia {0}, {{s0-s15}}", in(reg) all.as_mut_ptr(), options(nostack));
        } else {
            core::arch::asm!("vstmia {0}, {{s16-s31}}", in(reg) all.as_mut_ptr(), options(nostack));
        }
        all.as_mut_ptr().add(s as usize & 15).write_volatile(v);
        if low {
            // Without a frame for them nothing of this is used, and the
            // compiler's own use of them ends with this function.
            core::arch::asm!("vldmia {0}, {{s0-s15}}", in(reg) all.as_ptr(), options(nostack));
        } else {
            core::arch::asm!("vldmia {0}, {{s16-s31}}", in(reg) all.as_ptr(), options(nostack));
        }
    }
    /// On to the next instruction, also inside an if-then block.
    fn step(&mut self, bytes: u32) {
        self.pc += bytes;
        let it = self.psr >> 8 & 0xFC | self.psr >> 25 & 3;
        if it != 0 {
            let next = if it & 7 == 0 {
                0
            } else {
                it & 0xE0 | it << 1 & 0x1F
            };
            self.psr = self.psr & !(0xFC << 8 | 3 << 25) | (next & 0xFC) << 8 | (next & 3) << 25;
        }
    }
}

fn signed(v: u32, bytes: u32, sign: bool) -> u32 {
    match (sign, bytes) {
        (true, 1) => v as u8 as i8 as i32 as u32,
        (true, 2) => v as u16 as i16 as i32 as u32,
        _ => v,
    }
}

/// Do the load that stopped.  `false`: it is none of those below.
unsafe fn load(s: &mut Stopped) -> bool {
    let code = s.pc as *const u16;
    let a = u32::from(code.read_volatile());
    if a >> 11 < 0b11101 {
        let (rt, rn, rm) = (a & 7, a >> 3 & 7, a >> 6 & 7);
        let imm = a >> 6 & 31;
        let (at, bytes, sign) = match a >> 11 {
            0b01101 => (s.get(rn) + 4 * imm, 4, false),
            0b01111 => (s.get(rn) + imm, 1, false),
            0b10001 => (s.get(rn) + 2 * imm, 2, false),
            0b01010 | 0b01011 => {
                let (bytes, sign) = match a >> 9 & 7 {
                    0b011 => (1, true),
                    0b100 => (4, false),
                    0b101 => (2, false),
                    0b110 => (1, false),
                    0b111 => (2, true),
                    _ => return false,
                };
                (s.get(rn).wrapping_add(s.get(rm)), bytes, sign)
            }
            0b11001 => {
                // LDM: the base goes up, unless it is loaded.
                let rn = a >> 8 & 7;
                let end = many(s, s.get(rn), a & 0xFF);
                if a >> rn & 1 == 0 {
                    s.set(rn, end);
                }
                s.step(2);
                return true;
            }
            _ => return false,
        };
        let v = fetch(at, bytes);
        s.set(rt, signed(v, bytes, sign));
        s.step(2);
        return true;
    }
    let b = u32::from(code.add(1).read_volatile());
    let rn = a & 15;
    let base = s.get(rn);
    let up = a >> 7 & 1 != 0;
    let moved = |by: u32| {
        if up {
            base.wrapping_add(by)
        } else {
            base.wrapping_sub(by)
        }
    };
    let ok = match a >> 4 {
        // LDRB, LDRH, LDR, LDRSB, LDRSH
        0xF81 | 0xF83 | 0xF85 | 0xF89 | 0xF8B | 0xF8D | 0xF91 | 0xF93 | 0xF99 | 0xF9B => {
            let (bytes, sign) = (1 << (a >> 5 & 3), a >> 8 & 1 != 0);
            let mut back = None;
            let at = if up {
                base.wrapping_add(b & 0xFFF)
            } else if b >> 11 & 1 == 0 {
                if b >> 6 & 0x1F != 0 {
                    return false;
                }
                base.wrapping_add(s.get(b & 15) << (b >> 4 & 3))
            } else {
                // P, U, W: before or after, up or down, and keep it?
                let by = b & 0xFF;
                let there = if b >> 9 & 1 != 0 {
                    base.wrapping_add(by)
                } else {
                    base.wrapping_sub(by)
                };
                if b >> 8 & 1 != 0 {
                    back = Some(there);
                }
                if b >> 10 & 1 != 0 {
                    there
                } else {
                    base
                }
            };
            let v = fetch(at, bytes);
            back.is_none_or(|x| s.set(rn, x)) && s.set(b >> 12, signed(v, bytes, sign))
        }
        // LDRD, with the address before, after, or kept
        0xE87 | 0xE8F | 0xE95 | 0xE97 | 0xE9D | 0xE9F | 0xE85 | 0xE8D
            if a >> 8 & 1 != 0 || a >> 5 & 1 != 0 =>
        {
            let there = moved(4 * (b & 0xFF));
            let at = if a >> 8 & 1 != 0 { there } else { base };
            let (x, y) = (fetch(at, 4), fetch(at.wrapping_add(4), 4));
            (a >> 5 & 1 == 0 || s.set(rn, there)) && s.set(b >> 12, x) && s.set(b >> 8 & 15, y)
        }
        // LDMIA and LDMDB
        0xE89 | 0xE8B | 0xE91 | 0xE93 => {
            let bytes = 4 * b.count_ones();
            let down = a >> 8 & 1 != 0;
            let from = if down { base.wrapping_sub(bytes) } else { base };
            if b >> 15 != 0 {
                return false;
            }
            let end = many(s, from, b);
            let end = if down { from } else { end };
            a >> 5 & 1 == 0 || b >> rn & 1 != 0 || s.set(rn, end)
        }
        // VLDR and VLDM
        _ if a >> 9 == 0b1110110 && a >> 4 & 1 == 1 && b >> 9 & 7 == 0b101 => {
            let double = b >> 8 & 1 != 0;
            let (vd, x) = (b >> 12 & 15, a >> 6 & 1);
            let first = if double {
                if x != 0 {
                    return false;
                }
                2 * vd
            } else {
                2 * vd + x
            };
            let by = 4 * (b & 0xFF);
            let (from, words, back) = if a >> 8 & 1 != 0 && a >> 5 & 1 == 0 {
                (moved(by), 1 + u32::from(double), None)
            } else {
                // Up from the base, or down and back to it.
                let from = if up { base } else { base.wrapping_sub(by) };
                let end = if up { base.wrapping_add(by) } else { from };
                (
                    from,
                    (b & 0xFF) & !u32::from(double),
                    (a >> 5 & 1 != 0).then_some(end),
                )
            };
            for i in 0..words {
                let v = fetch(from.wrapping_add(4 * i), 4);
                s.set_float(first + i, v);
            }
            back.is_none_or(|x| s.set(rn, x))
        }
        _ => false,
    };
    if ok {
        s.step(4);
    }
    ok
}

/// Registers of a list, from `at` up; where it ends.
unsafe fn many(s: &mut Stopped, mut at: u32, list: u32) -> u32 {
    // The base may be in the list, so nothing is read from it again.
    for r in 0..15 {
        if list >> r & 1 != 0 {
            let v = fetch(at, 4);
            s.set(r, v);
            at = at.wrapping_add(4);
        }
    }
    at
}

const CFSR: *mut u32 = 0xE000_ED28 as *mut u32;
const HFSR: *mut u32 = 0xE000_ED2C as *mut u32;
const MMFAR: *const u32 = 0xE000_ED34 as *const u32;
/// A read or write that isn't allowed, and `MMFAR` says where.
const DATA: u32 = 1 << 1 | 1 << 7;

/// For `inside_fault`: `false` if it was a real fault.
#[no_mangle]
unsafe extern "C" fn inside_serve(s: &mut Stopped) -> bool {
    let (why, at) = (CFSR.read_volatile(), MMFAR.read_volatile());
    let l = layout();
    // Its stack is the main one: there is no other.
    if why != DATA || at.wrapping_sub(l.window) >= 1 << 20 {
        return false;
    }
    READS = READS.wrapping_add(1);
    if !load(s) {
        return false;
    }
    CFSR.write_volatile(why);
    HFSR.write_volatile(1 << 30);
    cortex_m::asm::dsb();
    true
}

// Faults of the memory protection have no handler of their own, so they come
// here, also where interrupts are off.
core::arch::global_asm!(
    r#"
    .syntax unified
    .section .text.inside_fault,"ax",%progbits
    .global inside_fault
    .type inside_fault,%function
    .thumb_func
inside_fault:
    push {{r3-r11, lr}}
    mov r0, sp
    bl inside_serve
    cbz r0, 1f
    pop {{r3-r11, pc}}
1:  pop {{r3-r11, lr}}
    ldr r0, =__inside_fault
    bx r0
    .ltorg
"#
);
