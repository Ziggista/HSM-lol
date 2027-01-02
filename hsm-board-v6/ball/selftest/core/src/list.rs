//! Every test, once: its name in the report, which of the eight lights shows
//! it, its name on the screen and the part to look at when it fails.

use crate::LEGS;

pub struct Item {
    pub name: &'static str,
    pub light: u8,
    /// Ten letters fit on a line of the screen.
    pub screen: &'static str,
    pub part: &'static str,
}

macro_rules! list {
    ($($id:ident $name:literal $light:literal $screen:literal $part:expr;)*) => {
        #[derive(Clone, Copy, PartialEq, Eq, Debug)]
        #[repr(u8)]
        pub enum Test { $($id),* }
        pub const LIST: &[Item] = &[$(Item { name: $name, light: $light, screen: $screen, part: $part }),*];
        pub const ALL: [Test; LIST.len()] = [$(Test::$id),*];
    };
}
list! {
    CoreSupply "core-supply" 0 "CORE POWER" if LEGS { "C11 C12" } else { "L2" };
    Supply "supply" 0 "3.3 VOLT" "U2 L1";
    MainCrystal "main-crystal" 0 "24 MHZ" "Y1";
    TimeCrystal "time-crystal" 0 "32 KHZ" "Y2";
    Memory "memory" 0 "CHIP RAM" "U1";
    OwnFlash "own-flash" 0 "CHIP FLASH" "U1";
    Random "random" 0 "RANDOM" "U1";
    Sha256 "sha256" 0 "SHA256" "U1";
    BigRam "big-ram" 1 "BIG RAM" if LEGS { "U13" } else { "U13 U14" };
    Flash64 "flash-64mb" 2 "FLASH 64MB" "U7";
    BackupA "backup-a" 3 "BACKUP A" "U3";
    BackupB "backup-b" 3 "BACKUP B" "U4";
    BackupLock "backup-lock" 3 "LOCK WIRE" "R56 R59";
    Se052f "se052f" 4 "SE052F" "U6";
    W72 "w72" 5 "W72" "U10";
    LightChip "light-chip" 6 "LIGHT CHIP" "U12";
    ApproveWire "approve-wire" 6 "APPROVE" "R117";
    Screen "screen" 6 "SCREEN" "J3";
    LightsSeen "lights-seen" 6 "LIGHTS" "D1 TO D21";
    Keys "keys" 6 "KEYS" if LEGS { "J12 SW4" } else { "J7 SW4" };
    Switches "switches" 6 "SWITCHES" "SW4";
    CaseSwitch "case-switch" 6 "CASE" "J11";
    ResetButton "reset-button" 6 "RESET" "SW3";
    SerialUsb "serial-usb" 7 "SERIAL USB" "U8 J4";
    PcUsb "pc-usb" 7 "PC USB" "J1 U5";
    CoinCell "coin-cell" 7 "COIN CELL" "BT1";
}
pub const N: usize = LIST.len();

impl Test {
    pub const fn bit(self) -> u32 {
        1 << self as u32
    }
    pub fn item(self) -> &'static Item {
        &LIST[self as usize]
    }
}

#[test]
fn fits() {
    assert!(N <= 32, "one bit each");
    for i in LIST {
        assert!(i.screen.len() <= 10 && i.part.len() <= 10, "{}", i.name);
        for c in i.screen.bytes().chain(i.part.bytes()) {
            assert!(c == b' ' || crate::font::glyph(c) != [0; 5], "no letter for {}", c as char);
        }
    }
    for light in 0..8 {
        assert!(LIST.iter().any(|i| i.light == light));
    }
}
