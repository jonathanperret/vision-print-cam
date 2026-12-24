//! Time, from the 32768 Hz counter (SPR 0x9804). It has 14 bits: something must read it at least every half second; [`crate::service::poll`] does.
use crate::{global::Global, service, spr};

pub const HZ: u32 = 32_768;

pub fn counter() -> u32 {
    spr::read(0x9804) & 0x3fff
}

/// (ticks so far, the counter then)
static SEEN: Global<(u32, u32)> = Global::new((0, 0));

pub(crate) fn init() {
    SEEN.set((0, counter()));
}

/// Ticks since the start, 32768 per second. Wraps after 36 hours.
pub fn ticks() -> u32 {
    let (ticks, last) = SEEN.get();
    let now = counter();
    let ticks = ticks.wrapping_add(now.wrapping_sub(last) & 0x3fff);
    SEEN.set((ticks, now));
    ticks
}

pub const fn ms(ms: u32) -> u32 {
    (ms * HZ).div_ceil(1000)
}

/// A moment by which something must have happened.
#[derive(Clone, Copy, Debug)]
pub struct Deadline(u32);
impl Deadline {
    pub fn after_ticks(n: u32) -> Deadline {
        Deadline(ticks().wrapping_add(n))
    }
    pub fn after_ms(n: u32) -> Deadline {
        Deadline::after_ticks(ms(n))
    }
    pub fn passed(self) -> bool {
        ticks().wrapping_sub(self.0) as i32 >= 0
    }
}

/// Waits, with everything served that must be while a driver waits (watchdog, speaker, USB).
pub fn delay_ms(n: u32) {
    let (start, duration) = (ticks(), ms(n));
    while ticks().wrapping_sub(start) < duration {
        service::poll();
        service::waiting();
    }
}

/// Waits while `busy`, at most `most` ticks; false if it still was.
pub fn wait_while(most: u32, mut busy: impl FnMut() -> bool) -> bool {
    let end = Deadline::after_ticks(most);
    while busy() {
        if end.passed() {
            return !busy();
        }
    }
    true
}
