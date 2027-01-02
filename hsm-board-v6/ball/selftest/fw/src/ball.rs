//! What only the ball board, HSM6B, has: the 64 MB flash on four lines of one
//! fast port, and the 32 MB memory on sixteen lines of the other.

use crate::window;
use embassy_stm32::mode::Blocking;
use embassy_stm32::wdg::IndependentWatchdog;
use embassy_stm32::xspi::{self, AddressSize, DummyCycles, TransferConfig, Xspi, XspiWidth};
use embassy_stm32::{pac, peripherals};
use selftest_core::*;

pub struct Big(pub Xspi<'static, peripherals::XSPI2, Blocking>);
impl quad::Flash for Big {
    const FOUR: bool = true;
    fn command(&mut self, op: u8, addr: Option<u32>, dummy: u8, four: bool, d: quad::Data) -> bool {
        let t = TransferConfig {
            iwidth: XspiWidth::SING,
            instruction: Some(op.into()),
            adwidth: if addr.is_some() { XspiWidth::SING } else { XspiWidth::NONE },
            address: addr,
            adsize: AddressSize::_32bit,
            dwidth: match d {
                quad::Data::None => XspiWidth::NONE,
                _ if four => XspiWidth::QUAD,
                _ => XspiWidth::SING,
            },
            dummy: if dummy == 8 { DummyCycles::_8 } else { DummyCycles::_0 },
            ..Default::default()
        };
        match d {
            quad::Data::None => self.0.blocking_command(&t),
            quad::Data::Read(b) => self.0.blocking_read(b, t),
            quad::Data::Write(b) => self.0.blocking_write(b, t),
        }
        .is_ok()
    }
}

/// The 32 MB memory.
///
/// Registers and the eight-line data go as single commands.  On sixteen lines
/// the memory counts in words, and ST's port translates for it in its "AP
/// Memory 16 bits" mode.  ST's own code, and everybody else's that we found,
/// uses that only through the window at 9000_0000h, so this does too.
pub struct Work {
    pub port: Xspi<'static, peripherals::XSPI1, Blocking>,
    pub dog: &'static mut IndependentWatchdog<'static, peripherals::IWDG>,
    pub window: bool,
}
impl Work {
    fn command(op: u32, at: u32) -> TransferConfig {
        TransferConfig {
            iwidth: XspiWidth::OCTO,
            instruction: Some(op),
            adwidth: XspiWidth::OCTO,
            address: Some(at),
            adsize: AddressSize::_32bit,
            addtr: true,
            ..Default::default()
        }
    }
    /// With data.  The memory starts with five waiting clocks for reading
    /// and writing; the port counts one less.  Reads follow its strobes, so
    /// they also fit when it needs longer.
    fn data(op: u32, at: u32, width: XspiWidth) -> TransferConfig {
        TransferConfig { dwidth: width, ddtr: true, dqse: true, dummy: DummyCycles::_4, ..Self::command(op, at) }
    }
    fn close(&mut self) {
        if self.window {
            window::close();
            self.window = false;
        }
    }
}
impl psram::Ram for Work {
    fn reset(&mut self) -> bool {
        self.close();
        let t = TransferConfig { addtr: false, ..Self::command(0xFF, 0) };
        let ok = self.port.blocking_command(&t).is_ok();
        self.delay_us(1000);
        ok
    }
    fn register(&mut self, r: u32) -> Option<u8> {
        let mut b = [0u8; 2];
        self.port.blocking_read(&mut b, Self::data(0x40, r, XspiWidth::OCTO)).ok()?;
        Some(b[0])
    }
    fn set_register(&mut self, r: u32, v: u8) -> bool {
        // No waiting clocks and no strobes here.
        let t = TransferConfig { dqse: false, dummy: DummyCycles::_0, ..Self::data(0xC0, r, XspiWidth::OCTO) };
        self.port.blocking_write(&[v, v], t).is_ok()
    }
    fn lines(&mut self, sixteen: bool) -> bool {
        self.close();
        let kind: u8 = if sixteen { xspi::MemoryType::APMemory16Bits } else { xspi::MemoryType::APMemory }.into();
        pac::XSPI1.cr().modify(|w| w.set_en(false));
        pac::XSPI1.dcr1().modify(|w| w.set_mtyp(pac::xspi::vals::Mtyp::from_bits(kind)));
        pac::XSPI1.cr().modify(|w| w.set_en(true));
        if sixteen {
            let (r, w) = (Self::data(0x20, 0, XspiWidth::HEXA), Self::data(0xA0, 0, XspiWidth::HEXA));
            let only = |t| TransferConfig { address: None, ..t };
            if self.port.enable_memory_mapped_mode(only(r), only(w)).is_err() {
                return false;
            }
            self.window = true;
            window::opened();
        }
        true
    }
}
impl psram::Mem for Work {
    fn read(&mut self, at: u32, b: &mut psram::Block) -> bool {
        if self.window {
            return window::read(at, b);
        }
        self.port.blocking_read(&mut b[..], Self::data(0x20, at, XspiWidth::OCTO)).is_ok()
    }
    fn write(&mut self, at: u32, b: &psram::Block) -> bool {
        if self.window {
            return window::write(at, b);
        }
        self.port.blocking_write(&b[..], Self::data(0xA0, at, XspiWidth::OCTO)).is_ok()
    }
    fn alive(&mut self) {
        self.dog.pet();
    }
}

pub fn test(w: &mut Work, f: &mut psram::Found) -> Step {
    psram::test(w, psram::SIZE, f)
}

/// Sets up both ports.  A macro, as it takes its pins one by one.
macro_rules! fast {
    ($p:ident, $w:ident, $dog:ident) => {{
        use crate::board::{Big, Work};
        use embassy_stm32::xspi::{self, Xspi};
        // 200 / 4 = 50 MHz for both fast ports: proves the wiring, not the
        // speed.
        let mut o = xspi::Config::default();
        o.memory_type = xspi::MemoryType::Standard;
        o.device_size = xspi::MemorySize::_64MiB;
        o.chip_select_high_time = xspi::ChipSelectHighTime::_4Cycle;
        o.clock_prescaler = 3;
        o.sample_shifting = true;
        let mut m = xspi::Config::default();
        m.memory_type = xspi::MemoryType::APMemory;
        m.device_size = xspi::MemorySize::_32MiB;
        m.clock_prescaler = 3;
        m.fifo_threshold = xspi::FIFOThresholdLevel::_2Bytes;
        // The memory must be let go within a microsecond to refresh itself,
        // and a run must not cross its 1 KB rows.
        m.refresh = 45;
        m.chip_select_boundary = 10;
        (
            Big(Xspi::new_blocking_quadspi(
                $p.XSPI2, $w.F_SCK, $w.F_MOSI, $w.F_MISO, $w.F_IO2, $w.F_IO3, $w.F_CS, o,
            )),
            Work {
                port: Xspi::new_blocking_xspi_hexa_dqs_dual(
                    $p.XSPI1, $w.M_CLK, $w.M_D0, $w.M_D1, $w.M_D2, $w.M_D3, $w.M_D4, $w.M_D5, $w.M_D6, $w.M_D7,
                    $w.M_D8, $w.M_D9, $w.M_D10, $w.M_D11, $w.M_D12, $w.M_D13, $w.M_D14, $w.M_D15, $w.M_CS, $w.M_DQS0,
                    $w.M_DQS1, m,
                ),
                dog: $dog,
                window: false,
            },
        )
    }};
}
pub(crate) use fast;
