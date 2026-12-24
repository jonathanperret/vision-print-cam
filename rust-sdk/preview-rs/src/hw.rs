//! Time, and the registers this program reads for its reports.
pub use apx::spr::read;
pub use apx::time::{TICK_HZ as TICKS_PER_S, ms as ms_now, ticks};

pub fn expired(deadline: u32) -> bool {
    ticks().wrapping_sub(deadline) as i32 >= 0
}
pub use apx::hw::time::delay_ms;
