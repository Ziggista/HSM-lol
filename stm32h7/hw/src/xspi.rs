//! The two fast memory ports.
//!
//! Port 1, 16 lines, 1.8 V: the 32 MB working memory (APS256XXN).  The
//! firmware runs from its first megabyte, which only the loader fills.
//! Port 2, 4 lines, 3.3 V: the 64 MB flash (W25Q512JV).
//!
//! Both run at 50 MHz, a quarter of what the parts can do: a speed at which
//! neither the "high speed at low voltage" option nor the automatic pin
//! tuning is needed.  That tuning is what ST's errata 2.2.15 is about, and
//! it stays off.

use crate::start::hand_over;
use pico2hsm_u5boot::outside::{Slot, IMAGE_AT, SECTOR};
use stm32_metapac::xspi::vals::*;
use stm32_metapac::xspi::{regs, Xspi};
use stm32_metapac::{GPION, GPIOO, GPIOP, PWR, RCC, XSPI1, XSPI2, XSPIM};

/// Where port 1 shows up in the processor's memory.
pub const WINDOW: u32 = 0x9000_0000;

const POLLS: u32 = 10_000_000;
/// 200 MHz / 4.
const PRESCALER: u8 = 3;
const FOUR_BYTES: Fthres = Fthres::from_bits(3);

/// Widths, as the command registers count them.
const ONE: u32 = 1;
const FOUR: u32 = 3;
const EIGHT: u32 = 4;
const SIXTEEN: u32 = 5;

/// A command register from its parts: instruction, address (32 bits) and
/// data widths.
const fn command(i: u32, a: u32, d: u32) -> u32 {
    i | a << 8 | 3 << 12 | d << 24
}
/// Address and data on both edges of the clock.
const A_BOTH: u32 = 1 << 11;
const D_BOTH: u32 = 1 << 27;
const STROBE: u32 = 1 << 29;

pub enum Data<'a> {
    None,
    Read(&'a mut [u8]),
    Write(&'a [u8]),
}

fn idle(x: Xspi) -> bool {
    crate::wait(POLLS, || !x.sr().read().busy())
}

/// One command, start to end.
fn run(x: Xspi, op: u32, at: Option<u32>, ccr: u32, dummy: u8, data: Data<'_>) -> bool {
    if !idle(x) {
        return false;
    }
    let read = matches!(data, Data::Read(_));
    let len = match &data {
        Data::None => 0,
        Data::Read(b) => b.len(),
        Data::Write(b) => b.len(),
    };
    x.cr()
        .modify(|w| w.set_fmode(if read { Fmode::B_0X1 } else { Fmode::B_0X0 }));
    x.fcr().write(|w| {
        w.set_ctef(true);
        w.set_ctcf(true);
    });
    x.dlr().write(|w| w.set_dl((len as u32).saturating_sub(1)));
    x.tcr().modify(|w| w.set_dcyc(dummy));
    x.ccr().write_value(regs::Ccr(ccr));
    // The last register that the command needs starts it.
    x.ir().write(|w| w.set_instruction(op));
    if let Some(at) = at {
        x.ar().write(|w| w.set_address(at));
    }
    let dr = x.dr().as_ptr() as *mut u8;
    let room = || {
        crate::wait(POLLS, || {
            let s = x.sr().read();
            s.ftf() || s.tcf() || s.tef()
        })
    };
    let moved = match data {
        Data::None => true,
        Data::Read(b) => {
            // Four bytes at a time: the flag is set up for that many, or for
            // what is left at the end.
            b.chunks_mut(4).all(|c| {
                let ok = room();
                if c.len() == 4 {
                    c.copy_from_slice(&x.dr().read().0.to_le_bytes());
                } else {
                    for b in c {
                        // SAFETY: a byte read of the data register takes one
                        // byte out of its queue.
                        *b = unsafe { dr.read_volatile() };
                    }
                }
                ok
            })
        }
        Data::Write(b) => b.iter().all(|b| {
            let ok = room();
            // SAFETY: as above.
            unsafe { dr.write_volatile(*b) };
            ok
        }),
    };
    let done = crate::wait(POLLS, || {
        let s = x.sr().read();
        s.tcf() || s.tef()
    });
    let ok = moved && done && !x.sr().read().tef();
    x.fcr().write(|w| {
        w.set_ctef(true);
        w.set_ctcf(true);
    });
    ok
}

fn manager() {
    RCC.ahb5enr().modify(|w| w.set_iomngren(true));
    let _ = RCC.ahb5enr().read();
    // Port 1 to unit 1, port 2 to unit 2, each with its first select pin.
    XSPIM.cr().write(|w| w.set_req2ack_time(1));
}

// ─── The 64 MB flash ─────────────────────────────────────────────────────────

/// Only one may exist at a time.
pub struct Flash(());

impl Flash {
    /// PN1 select, PN2 to PN5 data, PN6 clock.
    pub fn open() -> Self {
        PWR.csr2().modify(|w| w.set_en_xspim2(true));
        manager();
        RCC.ahb5enr().modify(|w| w.set_xspi2en(true));
        let _ = RCC.ahb5enr().read();
        RCC.ahb5rstr().modify(|w| w.set_xspi2rst(true));
        RCC.ahb5rstr().modify(|w| w.set_xspi2rst(false));
        hand_over(GPION, &[1, 2, 3, 4, 5, 6], 9);
        let x = XSPI2;
        x.dcr1().write(|w| {
            w.set_mtyp(Mtyp::B_0X2);
            w.set_devsize(25); // 2^26 bytes
            w.set_csht(Csht::from_bits(3)); // 4 clocks
        });
        x.dcr2().write(|w| w.set_prescaler(PRESCALER));
        let _ = idle(x);
        // Look at the data half a clock later.
        x.tcr().write(|w| w.set_sshift(true));
        x.cr().write(|w| {
            w.set_fthres(FOUR_BYTES);
            w.set_en(true);
        });
        Self(())
    }

    /// An instruction on one line, with an address and data if there are
    /// any.
    pub fn send(&mut self, op: u8, at: Option<u32>, data: &[u8]) -> bool {
        // 34: the only one whose data goes over four lines.
        let d = match (data.is_empty(), op) {
            (true, _) => 0,
            (_, 0x34) => FOUR,
            _ => ONE,
        };
        let data = if data.is_empty() {
            Data::None
        } else {
            Data::Write(data)
        };
        run(
            XSPI2,
            op.into(),
            at,
            command(ONE, at.is_some() as u32, d),
            0,
            data,
        )
    }

    pub fn answer(&mut self, op: u8, buf: &mut [u8]) -> bool {
        run(
            XSPI2,
            op.into(),
            None,
            command(ONE, 0, ONE),
            0,
            Data::Read(buf),
        )
    }

    /// 6C: address on one line, 8 clocks, data from four lines.
    pub fn read(&mut self, at: u32, buf: &mut [u8]) -> bool {
        buf.is_empty()
            || run(
                XSPI2,
                0x6C,
                Some(at),
                command(ONE, ONE, FOUR),
                8,
                Data::Read(buf),
            )
    }

    /// 13: on one line, as a chip straight from the factory reads.
    pub fn read_plain(&mut self, at: u32, buf: &mut [u8]) -> bool {
        buf.is_empty()
            || run(
                XSPI2,
                0x13,
                Some(at),
                command(ONE, ONE, ONE),
                0,
                Data::Read(buf),
            )
    }

    /// Whether four-line reads work: status register 2, bit 1.
    fn quad(&mut self) -> bool {
        let mut s = [0];
        self.answer(0x35, &mut s) && s[0] & 2 != 0
    }
}

/// For the loader, which never writes.
impl Slot for Flash {
    fn read(&mut self, at: u32, buf: &mut [u8]) -> bool {
        // It may still be erasing, if only the main chip was reset.
        let ready = crate::wait(200_000, || {
            let mut s = [0xFF];
            self.answer(0x05, &mut s) && s[0] & 1 == 0
        });
        if !ready {
            return false;
        }
        if self.quad() {
            return Flash::read(self, IMAGE_AT + at, buf);
        }
        self.read_plain(IMAGE_AT + at, buf)
    }
    fn replace(&mut self, _: u32, _: &[u8; SECTOR]) -> bool {
        false
    }
}

// ─── The 32 MB working memory ────────────────────────────────────────────────

/// Commands that the memory takes on eight lines.
const REGISTERS: u32 = command(EIGHT, EIGHT, EIGHT) | A_BOTH | D_BOTH;
/// Its mode register 8, bit 6: 16 lines.
const WIDE: u8 = 0x40;

fn register(r: u32) -> Option<u8> {
    let mut b = [0u8; 2];
    run(
        XSPI1,
        0x40,
        Some(r),
        REGISTERS | STROBE,
        4,
        Data::Read(&mut b),
    )
    .then_some(b[0])
}

fn kind(mtyp: u8) {
    XSPI1.cr().modify(|w| w.set_en(false));
    XSPI1.dcr1().modify(|w| w.set_mtyp(Mtyp::from_bits(mtyp)));
    XSPI1.cr().modify(|w| w.set_en(true));
}

/// Bring the working memory up, on 16 lines, and show it at [`WINDOW`].
/// The caller opens the window (`mpu`) afterwards.
///
/// PO0 select, PO2 and PO3 strobes, PO4 clock, port P data.
pub fn working_memory() -> bool {
    PWR.csr2().modify(|w| w.set_en_xspim1(true));
    manager();
    RCC.ahb5enr().modify(|w| w.set_xspi1en(true));
    let _ = RCC.ahb5enr().read();
    RCC.ahb5rstr().modify(|w| w.set_xspi1rst(true));
    RCC.ahb5rstr().modify(|w| w.set_xspi1rst(false));
    hand_over(GPIOO, &[0, 2, 3, 4], 9);
    hand_over(GPIOP, &core::array::from_fn::<_, 16, _>(|i| i), 9);
    let x = XSPI1;
    x.dcr1().write(|w| {
        w.set_mtyp(Mtyp::B_0X2);
        w.set_devsize(24); // 2^25 bytes
        w.set_csht(Csht::from_bits(4)); // 5 clocks
    });
    // The memory must be let go within a microsecond to refresh itself, and
    // a run must not cross its 1 KB rows.
    x.dcr3().write(|w| w.set_csbound(Csbound::from_bits(10)));
    x.dcr4().write(|w| w.set_refresh(Refresh::from_bits(45)));
    x.dcr2().write(|w| w.set_prescaler(PRESCALER));
    let _ = idle(x);
    x.cr().write(|w| {
        w.set_fthres(FOUR_BYTES);
        w.set_en(true);
    });

    // It has no reset pin.  After a reset of the main chip alone it is
    // still on 16 lines, so the reset command comes first.
    let _ = run(x, 0xFF, Some(0), command(EIGHT, EIGHT, 0), 0, Data::None);
    cortex_m::asm::delay(400_000);
    // Its maker and its size.
    let (Some(maker), Some(size)) = (register(1), register(2)) else {
        return false;
    };
    if maker & 0x1F != 0x0D || size & 7 != 7 {
        return false;
    }
    let Some(mode) = register(8) else {
        return false;
    };
    // No strobes and no waiting clocks when a register is written.
    let wide = [mode | WIDE; 2];
    if !run(x, 0xC0, Some(8), REGISTERS, 0, Data::Write(&wide))
        || register(8).is_none_or(|m| m & WIDE == 0)
    {
        return false;
    }
    // On 16 lines the memory counts in words; the port translates in this
    // type, which ST uses only through the window.
    kind(6);
    let data = command(EIGHT, EIGHT, SIXTEEN) | A_BOTH | D_BOTH | STROBE;
    x.wccr().write_value(regs::Wccr(data));
    x.wtcr().write(|w| w.set_dcyc(4));
    x.wir().write(|w| w.set_instruction(0xA0));
    x.tcr().modify(|w| w.set_dcyc(4));
    x.ccr().write_value(regs::Ccr(data));
    x.ir().write(|w| w.set_instruction(0x20));
    if !idle(x) {
        return false;
    }
    // Lets the memory go after a few idle clocks, so that it can refresh.
    x.lptr().write(|w| w.set_timeout(8));
    x.cr().modify(|w| {
        w.set_fmode(Fmode::B_0X3);
        w.set_tcen(true);
    });
    cortex_m::asm::dsb();
    true
}
