//! Time, and the registers this program reads for its reports.
use apx::sys;
pub use apx::spr::read;
pub use apx::time::{TICK_HZ as TICKS_PER_S, ms as ms_now, ticks};

/// soc.h apx_deadline_expired.
pub fn expired(deadline: u32) -> bool {
    ticks().wrapping_sub(deadline) as i32 >= 0
}
pub fn delay_ms(ms: u32) {
    unsafe { sys::apx_delay_ms(ms) }
}
