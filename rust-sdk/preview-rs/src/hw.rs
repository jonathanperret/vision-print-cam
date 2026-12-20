//! Special registers and time. `spr.c` gives the SDK's inline l.mfspr / l.mtspr accessors as functions.
use apx::sys;

unsafe extern "C" {
    fn vpc_spr_read(spr: u32) -> u32;
    fn vpc_spr_write(spr: u32, value: u32);
}
#[inline(always)]
pub fn read(spr: u32) -> u32 {
    unsafe { vpc_spr_read(spr) }
}
/// Any special register. The pin and capture writes go through the checked helpers of `sensor` and `capture`.
#[inline(always)]
pub fn write(spr: u32, value: u32) {
    unsafe { vpc_spr_write(spr, value) }
}
#[inline(always)]
pub fn set(spr: u32, bits: u32) {
    write(spr, read(spr) | bits)
}
#[inline(always)]
pub fn clear(spr: u32, bits: u32) {
    write(spr, read(spr) & !bits)
}
pub const TICKS_PER_S: u32 = 32_768;
pub fn ticks() -> u32 {
    unsafe { sys::apx_ticks() }
}
/// soc.h apx_deadline_expired.
pub fn expired(deadline: u32) -> bool {
    ticks().wrapping_sub(deadline) as i32 >= 0
}
pub fn delay_ms(ms: u32) {
    unsafe { sys::apx_delay_ms(ms) }
}
pub fn maintenance() {
    unsafe { sys::apx_maintenance() }
}
pub fn ms_now() -> u32 {
    let t = ticks();
    (t >> 12) * 125 + (((t & 4095) * 125) >> 12)
}
