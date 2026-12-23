//! The CPU's special-purpose registers, where this SoC has its peripherals: the SDK's `apx_spr_read` / `apx_spr_write` (soc.h), inlined.
//!
//! Always inlined, with the register's number a constant at every write of [`crate::sensor`] and [`crate::capture`]: the checks of the built
//! images (`check_disasm.py`, `check_writes.py`) read that number in the listing and name the source file each write comes from.
use core::arch::asm;

/// Reads one register.
#[inline(always)]
pub fn read(spr: u32) -> u32 {
    let value: u32;
    unsafe { asm!("l.mfspr {},{},0", out(reg) value, in(reg) spr, options(nostack)) };
    value
}
/// A register's number, loaded where this stands: the compiler can neither keep it over a call nor share it.
#[cfg(feature = "printer")]
#[inline(always)]
pub(crate) fn number<const REG: u32>() -> u32 {
    let reg: u32;
    unsafe { asm!("l.ori {},r0,{}", out(reg) reg, const REG, options(nostack)) };
    reg
}
/// Writes one register. Not public: programs change the pins and the capture block through the functions that limit what they may touch.
#[inline(always)]
pub(crate) fn write(spr: u32, value: u32) {
    unsafe { asm!("l.mtspr {},{},0", in(reg) spr, in(reg) value, options(nostack)) };
}
#[inline(always)]
pub(crate) fn set(spr: u32, bits: u32) {
    write(spr, read(spr) | bits)
}
#[inline(always)]
pub(crate) fn clear(spr: u32, bits: u32) {
    write(spr, read(spr) & !bits)
}
