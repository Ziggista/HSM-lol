//! What only the 100-leg board, HSM6, has: the 64 MB flash on a plain port with
//! one data line each way, and an 8 MB HyperBus memory on eight lines.

use crate::{rig::Backup, window};
use embassy_stm32::mode::Blocking;
use embassy_stm32::pac::{self, xspi::vals};
use embassy_stm32::wdg::IndependentWatchdog;
use embassy_stm32::xspi::Xspi;
use embassy_stm32::peripherals;
use embassy_time::Instant;
use selftest_core::*;

pub struct Big(pub Backup);
impl quad::Flash for Big {
    const FOUR: bool = false;
    fn command(&mut self, op: u8, addr: Option<u32>, _: u8, _: bool, d: quad::Data) -> bool {
        let mut b = [0u8; 5 + 256];
        b[0] = op;
        let mut n = 1;
        if let Some(a) = addr {
            b[1..5].copy_from_slice(&a.to_be_bytes());
            n = 5;
        }
        match d {
            quad::Data::None => memory::Spi::frame(&mut self.0, &mut b[..n]),
            quad::Data::Write(w) => {
                b[n..n + w.len()].copy_from_slice(w);
                memory::Spi::frame(&mut self.0, &mut b[..n + w.len()]);
            }
            quad::Data::Read(r) => {
                let end = n + r.len();
                memory::Spi::frame(&mut self.0, &mut b[..end]);
                r.copy_from_slice(&b[n..end]);
            }
        }
        true
    }
}

/// The 8 MB memory.
///
/// embassy sets up the port and its pins.  It has no HyperBus commands, so
/// these follow ST's driver.
pub struct Work {
    /// Keeps the pins.
    pub _port: Xspi<'static, peripherals::XSPI1, Blocking>,
    pub dog: &'static mut IndependentWatchdog<'static, peripherals::IWDG>,
}
impl Work {
    /// Everything but the address, which starts a transfer.
    fn prepare(&mut self, registers: bool, mode: vals::Fmode) {
        let x = pac::XSPI1;
        x.cr().modify(|w| w.set_fmode(vals::Fmode::B_0X0));
        x.dcr1().modify(|w| w.set_mtyp(if registers { vals::Mtyp::B_0X5 } else { vals::Mtyp::B_0X4 }));
        // As the memory wakes up: seven clocks, always twice, for reading and
        // for writing.  Then 35 ns of rest, which seven clocks are at any
        // speed that it allows.
        x.hlcr().write(|w| {
            w.set_lm(vals::Lm::B_0X1);
            w.set_wzl(vals::Wzl::B_0X0);
            w.set_tacc(7);
            w.set_trwr(7);
        });
        // Address and data on eight lines, twice a clock, with strobes.
        x.ccr().write(|w| {
            w.set_admode(vals::CcrAdmode::B_0X4);
            w.set_addtr(true);
            w.set_adsize(vals::CcrAdsize::B_0X3);
            w.set_dmode(vals::CcrDmode::B_0X4);
            w.set_ddtr(true);
            w.set_dqse(true);
        });
        x.wccr().write(|w| {
            w.set_admode(vals::WccrAdmode::B_0X4);
            w.set_addtr(true);
            w.set_adsize(vals::WccrAdsize::B_0X3);
            w.set_dmode(vals::WccrDmode::B_0X4);
            w.set_ddtr(true);
            w.set_dqse(true);
        });
        x.cr().modify(|w| w.set_fmode(mode));
    }
}
impl hyper::Ram for Work {
    fn register(&mut self, at: u32) -> Option<[u8; 2]> {
        let x = pac::XSPI1;
        self.prepare(true, vals::Fmode::B_0X1);
        x.dlr().write(|w| w.set_dl(1));
        x.ar().write(|w| w.set_address(at));
        // A memory that isn't there sends no strobes, and the port would wait
        // for ever.
        let t = Instant::now();
        let mut b = [0u8; 2];
        for c in &mut b {
            while !(x.sr().read().ftf() || x.sr().read().tcf()) {
                if t.elapsed().as_millis() > 10 {
                    window::stop();
                    return None;
                }
            }
            // SAFETY: the data register, one byte wide.
            *c = unsafe { (x.dr().as_ptr() as *const u8).read_volatile() };
        }
        window::stop();
        Some(b)
    }
    fn open(&mut self) -> bool {
        self.prepare(false, vals::Fmode::B_0X3);
        window::opened();
        true
    }
    fn close(&mut self) {
        window::close();
    }
}
impl psram::Mem for Work {
    fn read(&mut self, at: u32, b: &mut psram::Block) -> bool {
        window::read(at, b)
    }
    fn write(&mut self, at: u32, b: &psram::Block) -> bool {
        window::write(at, b)
    }
    fn alive(&mut self) {
        self.dog.pet();
    }
}

pub fn test(w: &mut Work, f: &mut psram::Found) -> Step {
    hyper::test(w, hyper::SIZE, f)
}

/// Sets up both ports.  A macro, as it takes its pins one by one.
macro_rules! fast {
    ($p:ident, $w:ident, $dog:ident) => {{
        use crate::board::{Big, Work};
        use embassy_stm32::xspi::{self, Xspi};
        let mut f = spi::Config::default();
        f.frequency = Hertz(8_000_000);
        let mut m = xspi::Config::default();
        m.memory_type = xspi::MemoryType::HyperBusMemory;
        m.device_size = xspi::MemorySize::_8MiB;
        // 200 / 4 = 50 MHz: proves the wiring, not the speed.
        m.clock_prescaler = 3;
        m.fifo_threshold = xspi::FIFOThresholdLevel::_1Bytes;
        // The memory must be let go within 4 microseconds to refresh itself.
        // A run mustn't cross its 1 KB rows, to keep to the plain case.
        m.refresh = 150;
        m.chip_select_boundary = 10;
        (
            Big(Backup {
                cs: Output::new($w.F_CS, Level::High, Speed::Medium),
                spi: Spi::new_blocking($p.SPI1, $w.F_SCK, $w.F_MOSI, $w.F_MISO, f),
            }),
            Work {
                _port: Xspi::new_blocking_xspi_dqs(
                    $p.XSPI1, $w.M_CLK, $w.M_D0, $w.M_D1, $w.M_D2, $w.M_D3, $w.M_D4, $w.M_D5, $w.M_D6, $w.M_D7,
                    $w.M_CS, $w.M_DQS, m,
                ),
                dog: $dog,
            },
        )
    }};
}
pub(crate) use fast;
