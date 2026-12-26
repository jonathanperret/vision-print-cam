//! The date and time: a count of seconds since 2000 in the PMIC, which keeps going when the camera is off, as this camera's
//! stock firmware keeps it (read 0x0202acac, set 0x0202ad00, through 0x0202a854 and 0x0202a8dc). Feature `clock`. Read on the camera
//! (2026-12-24, never set: 13 June 2000, the count had run for months through power-offs); setting it: emulator only.
//!
//! Four bytes of the chip's memory read `RTC` and 0 once the stock firmware has started the count (0x02035f60); without them
//! [`now`] gives nothing.
//!
//! The only writes to the chip here are the count and those four bytes: none of its supply registers.
use jt5295::pmic;

const READ_COUNT: u8 = 0xe0;
const SET_COUNT: u8 = 0xf0;
const READ_MEMORY: u8 = 0x52;
const WRITE_MEMORY: u8 = 0x53;
const MARKER_AT: u8 = 4;
const MARKER: [u8; 4] = *b"RTC\0";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DateTime {
    /// 2000 to 2099.
    pub year: u16,
    pub month: u8,
    pub day: u8,
    pub hour: u8,
    pub minute: u8,
    pub second: u8,
}

pub fn days_in_month(year: u16, month: u8) -> u8 {
    match month {
        2 => 28 + year.is_multiple_of(4) as u8, // right from 2000 to 2099
        4 | 6 | 9 | 11 => 30,
        _ => 31,
    }
}

impl DateTime {
    /// `s` seconds after the start of 2000.
    pub fn from_seconds(s: u32) -> DateTime {
        let (mut days, rest) = (s / 86_400, s % 86_400);
        let mut year = 2000;
        while days >= 365 + year_is_leap(year) {
            days -= 365 + year_is_leap(year);
            year += 1;
        }
        let mut month = 1;
        while days >= days_in_month(year, month) as u32 {
            days -= days_in_month(year, month) as u32;
            month += 1;
        }
        DateTime { year, month, day: days as u8 + 1, hour: (rest / 3600) as u8, minute: (rest / 60 % 60) as u8, second: (rest % 60) as u8 }
    }
    /// Seconds since the start of 2000, the chip's count.
    pub fn seconds(self) -> u32 {
        let years: u32 = (2000..self.year).map(|y| 365 + year_is_leap(y)).sum();
        let months: u32 = (1..self.month).map(|m| days_in_month(self.year, m) as u32).sum();
        let days = years + months + self.day as u32 - 1;
        days * 86_400 + self.hour as u32 * 3600 + self.minute as u32 * 60 + self.second as u32
    }
}

fn year_is_leap(year: u16) -> u32 {
    (days_in_month(year, 2) == 29) as u32
}

/// The date and time, if the clock was ever set.
pub fn now() -> Option<DateTime> {
    let mut marker = [0; 4];
    pmic::command(&[READ_MEMORY, MARKER_AT], &mut marker)?;
    // the last byte reads 'A' when the stock firmware was woken by the clock
    if marker[..3] != MARKER[..3] {
        return None;
    }
    let mut count = [0; 4];
    pmic::command(&[READ_COUNT], &mut count)?;
    Some(DateTime::from_seconds(u32::from_be_bytes(count)))
}

/// Sets the clock. False if the chip did not answer, or the date is not one.
pub fn set_time(t: DateTime) -> bool {
    if !(2000..2100).contains(&t.year) || !(1..=12).contains(&t.month) || t.day < 1 || t.day > days_in_month(t.year, t.month) || t.hour > 23
        || t.minute > 59 || t.second > 59
    {
        return false;
    }
    let [a, b, c, d] = t.seconds().to_be_bytes();
    let [m0, m1, m2, m3] = MARKER;
    pmic::command(&[SET_COUNT, a, b, c, d], &mut [])
        .and_then(|()| pmic::command(&[WRITE_MEMORY, MARKER_AT, m0, m1, m2, m3], &mut []))
        .is_some()
}
