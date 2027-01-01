//! Dates (UTC, proleptic Gregorian) from and to seconds since 1970.

use core::fmt;

pub const DAY: u64 = 86_400;
/// The first second that a date here can't be: 2106-01-01.  Dates are kept
/// in 32 bits.
pub const LIMIT: u64 = 4_291_747_200;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Date {
    pub year: u32,
    pub month: u32,
    pub day: u32,
    pub hour: u32,
    pub minute: u32,
    pub second: u32,
}

const fn leap(y: u32) -> bool {
    y % 4 == 0 && (y % 100 != 0 || y % 400 == 0)
}

const fn days_in(y: u32, m: u32) -> u32 {
    match m {
        4 | 6 | 9 | 11 => 30,
        2 => 28 + leap(y) as u32,
        _ => 31,
    }
}

const fn days_before(y: u32) -> u64 {
    let n = y as u64 - 1;
    n * 365 + n / 4 - n / 100 + n / 400 - 719_162
}

impl Date {
    pub fn of(t: u64) -> Self {
        let (mut days, rest) = (t / DAY, (t % DAY) as u32);
        let mut year = 1970;
        while days >= 365 + u64::from(leap(year)) {
            days -= 365 + u64::from(leap(year));
            year += 1;
        }
        let mut month = 1;
        while days >= days_in(year, month).into() {
            days -= u64::from(days_in(year, month));
            month += 1;
        }
        Date {
            year,
            month,
            day: days as u32 + 1,
            hour: rest / 3600,
            minute: rest / 60 % 60,
            second: rest % 60,
        }
    }

    /// `None`: there is no such date, or it is before 1970.
    pub fn seconds(&self) -> Option<u64> {
        let d = self;
        if !(1970..=9999).contains(&d.year)
            || !(1..=12).contains(&d.month)
            || !(1..=days_in(d.year, d.month)).contains(&d.day)
            || d.hour > 23
            || d.minute > 59
            || d.second > 59
        {
            return None;
        }
        let days = days_before(d.year)
            + (1..d.month)
                .map(|m| u64::from(days_in(d.year, m)))
                .sum::<u64>()
            + u64::from(d.day - 1);
        Some(days * DAY + u64::from(d.hour * 3600 + d.minute * 60 + d.second))
    }

    /// The numbers of a text like `2027-01-31 13:05` or `2027-01-31T13:05:59Z`.
    pub fn parse(text: &str) -> Option<Self> {
        let mut n = [0u32; 6];
        let mut seen = 0;
        for part in text
            .trim()
            .trim_end_matches(['Z', 'z'])
            .split(['-', ' ', ':', 'T', 't'])
        {
            if part.is_empty() || part.len() > 4 || !part.bytes().all(|b| b.is_ascii_digit()) {
                return None;
            }
            *n.get_mut(seen)? = part.parse().ok()?;
            seen += 1;
        }
        let [year, month, day, hour, minute, second] = n;
        let d = Date {
            year,
            month,
            day,
            hour,
            minute,
            second,
        };
        (seen >= 5 && d.seconds().is_some()).then_some(d)
    }
}

/// `2027-01-31`
impl fmt::Display for Date {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{:04}-{:02}-{:02}", self.year, self.month, self.day)?;
        if f.alternate() {
            write!(f, " {:02}:{:02}:{:02}", self.hour, self.minute, self.second)?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn there_and_back() {
        for (t, text) in [
            (0, "1970-01-01 00:00:00"),
            (951_782_400, "2000-02-29 00:00:00"),
            (1_798_771_517, "2027-01-01 02:45:17"),
            (4_107_542_399, "2100-02-28 23:59:59"),
            (4_107_542_400, "2100-03-01 00:00:00"),
            (LIMIT, "2106-01-01 00:00:00"),
        ] {
            let d = Date::of(t);
            assert_eq!(std::format!("{d:#}"), text);
            assert_eq!(d.seconds(), Some(t));
            assert_eq!(Date::parse(text), Some(d));
        }
        for t in (0..LIMIT).step_by(86_400 * 13 + 4321) {
            assert_eq!(Date::of(t).seconds(), Some(t));
        }
        for bad in [
            "",
            "2027-02-29 00:00",
            "2027-13-01 00:00",
            "2027-01-01",
            "2027-01-01 24:00",
            "1-1-1 1:1",
            "2027-01-01 1:1:1:1",
            "x",
        ] {
            assert_eq!(Date::parse(bad), None, "{bad}");
        }
    }
    extern crate std;
}
