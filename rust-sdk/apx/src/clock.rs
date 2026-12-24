//! The date and time: a count of seconds since 2000 in the power chip, which keeps going when the camera is off, as this camera's
//! stock firmware keeps it (read 0x0202acac, set 0x0202ad00, through 0x0202a854 and 0x0202a8dc). Feature `clock`. Read on the camera
//! (2026-12-24, never set: 13 June 2000, the count had run for months through power-offs); setting it: emulator only.
//!
//! Four bytes of the chip's memory read `RTC` and 0 once the stock firmware has started the count (0x02035f60); without them
//! [`now`] gives nothing.
//!
//! The only writes to the chip here are the count and those four bytes: none of its supply registers.
use crate::spr::{clear, read, set, write};
use crate::time::Instant;

const CONTROL: u32 = 0x88e0;
const DATA: u32 = 0x88ec;
const BUSY: u32 = 8;
const CLAIM: u32 = 0x100;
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

/// One byte each way: what the chip answers to `value`. `None` if it stays busy.
#[inline(never)]
pub(crate) fn exchange(value: u8) -> Option<u8> {
    // (the call first: the backend gives the instructions of a function's first line no line number, and the register checks go by it)
    let from = Instant::now();
    write(DATA, value as u32);
    while read(CONTROL) & BUSY != 0 {
        if from.ticks_since() > 164 {
            return None;
        }
    }
    Some(read(DATA) as u8)
}

/// Runs one command with the bus claimed.
pub(crate) fn command<T>(what: impl FnOnce() -> Option<T>) -> Option<T> {
    if read(CONTROL) & CLAIM != 0 {
        return None;
    }
    set(CONTROL, CLAIM);
    let r = what();
    clear(CONTROL, CLAIM);
    r
}

/// The date and time, if the clock was ever set.
pub fn now() -> Option<DateTime> {
    let marker = command(|| {
        exchange(READ_MEMORY)?;
        exchange(MARKER_AT)?;
        let mut b = [0; 4];
        for v in &mut b {
            *v = exchange(0)?;
        }
        Some(b)
    })?;
    // the last byte reads 'A' when the stock firmware was woken by the clock
    if marker[..3] != MARKER[..3] {
        return None;
    }
    let count = command(|| {
        exchange(READ_COUNT)?;
        let mut b = [0; 4];
        for v in &mut b {
            *v = exchange(0)?;
        }
        Some(u32::from_be_bytes(b))
    })?;
    Some(DateTime::from_seconds(count))
}

/// Sets the clock. False if the chip did not answer, or the date is not one.
pub fn set_time(t: DateTime) -> bool {
    if !(2000..2100).contains(&t.year) || !(1..=12).contains(&t.month) || t.day < 1 || t.day > days_in_month(t.year, t.month) || t.hour > 23
        || t.minute > 59 || t.second > 59
    {
        return false;
    }
    command(|| {
        exchange(SET_COUNT)?;
        for v in t.seconds().to_be_bytes() {
            exchange(v)?;
        }
        Some(())
    })
    .and_then(|()| {
        command(|| {
            exchange(WRITE_MEMORY)?;
            exchange(MARKER_AT)?;
            for v in MARKER {
                exchange(v)?;
            }
            Some(())
        })
    })
    .is_some()
}
