//! The battery clock: the calendar in the backup domain, on the 32.768 kHz
//! crystal and the coin cell.  Whoever calls this has chosen the crystal as
//! its source (`RTCSEL`) and opened the domain (`tamp::open`).

use stm32_metapac::rtc::vals::Key;
use stm32_metapac::rtc::{regs, Rtc};
use stm32_metapac::RTC;

const POLLS: u32 = 1_000_000;
/// The calendar has two digits for the year, and ST's "was set" flag is a
/// year other than zero.
const CENTURY: u32 = 2000;

/// Year, month, day, hour, minute, second.
pub type Time = [u32; 6];

const fn two(digits: u32) -> u32 {
    (digits >> 4) * 10 + (digits & 15)
}
const fn bcd(n: u32) -> u32 {
    ((n / 10) << 4) | (n % 10)
}

/// The registers' contents.  The day of the week counts for nothing here,
/// but zero is not allowed.
const fn pack([y, mo, d, h, mi, s]: Time) -> (u32, u32) {
    (
        (bcd(h) << 16) | (bcd(mi) << 8) | bcd(s),
        (bcd(y - CENTURY) << 16) | (1 << 13) | (bcd(mo) << 8) | bcd(d),
    )
}
const fn unpack(tr: u32, dr: u32) -> Time {
    [
        CENTURY + two((dr >> 16) & 0xFF),
        two((dr >> 8) & 0x1F),
        two(dr & 0x3F),
        two((tr >> 16) & 0x3F),
        two((tr >> 8) & 0x7F),
        two(tr & 0x7F),
    ]
}
const _: () = {
    let (t, d) = pack([2027, 12, 31, 23, 59, 8]);
    assert!(t == 0x235908 && d == 0x273231);
    let [y, mo, dd, h, mi, s] = unpack(t, d);
    assert!(y == 2027 && mo == 12 && dd == 31 && h == 23 && mi == 59 && s == 8);
};

fn unlocked(rtc: Rtc, f: impl FnOnce()) {
    rtc.wpr().write(|w| w.set_key(Key::DEACTIVATE1));
    rtc.wpr().write(|w| w.set_key(Key::DEACTIVATE2));
    f();
    rtc.wpr().write(|w| w.set_key(Key::ACTIVATE));
}

/// `None`: never set, or the coin cell was out.
pub fn read() -> Option<Time> {
    if !RTC.icsr().read().inits() {
        return None;
    }
    // Straight from the counters, so twice, until both are the same.
    if !RTC.cr().read().bypshad() {
        unlocked(RTC, || RTC.cr().modify(|w| w.set_bypshad(true)));
    }
    let now = || (RTC.tr().read().0, RTC.dr().read().0);
    let mut last = now();
    for _ in 0..10 {
        let next = now();
        if next == last {
            return Some(unpack(next.0, next.1));
        }
        last = next;
    }
    None
}

/// The years 2001 to 2099.  `false`: not possible, or the clock doesn't run.
pub fn write(t: Time) -> bool {
    if !(CENTURY + 1..CENTURY + 100).contains(&t[0]) {
        return false;
    }
    let (tr, dr) = pack(t);
    let mut ok = false;
    unlocked(RTC, || {
        RTC.icsr().modify(|w| w.set_init(true));
        ok = crate::wait(POLLS, || RTC.icsr().read().initf());
        if ok {
            // 32768 = 128 x 256.
            RTC.prer().write(|w| {
                w.set_prediv_s(255);
                w.set_prediv_a(127);
            });
            RTC.tr().write_value(regs::Tr(tr));
            RTC.dr().write_value(regs::Dr(dr));
            RTC.cr().modify(|w| w.set_bypshad(true));
        }
        RTC.icsr().modify(|w| w.set_init(false));
    });
    ok && crate::wait(POLLS, || read().is_some())
}
