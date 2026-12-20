//! Time from the SDK's 32768 Hz tick counter.

/// Ticks per second of [`ticks`].
pub const TICK_HZ: u32 = 32_768;

/// The tick counter (wraps after 36 hours). The SDK extends a 14-bit hardware counter, so something must read it at least every
/// 0.5 s; [`crate::service`] does.
pub fn ticks() -> u32 {
    unsafe { crate::sys::apx_ticks() }
}

/// Milliseconds since start-up (the DOOM port's conversion: no divide).
pub fn ms() -> u32 {
    let t = ticks();
    (t >> 12) * 125 + (((t & 4095) * 125) >> 12)
}

/// Ticks to microseconds.
pub const fn ticks_to_us(t: u32) -> u32 {
    ((t as u64 * 15_625) >> 9) as u32
}

/// A point in time.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Instant(u32);

impl Instant {
    pub fn now() -> Self {
        Instant(ticks())
    }
    pub fn ticks_since(self) -> u32 {
        ticks().wrapping_sub(self.0)
    }
    pub fn us_since(self) -> u32 {
        ticks_to_us(self.ticks_since())
    }
    pub fn ms_since(self) -> u32 {
        self.us_since() / 1000
    }
}

/// Waits, serving the board meanwhile.
pub fn delay_ms(ms: u32) {
    let start = Instant::now();
    while start.ms_since() < ms {
        crate::service();
    }
}
