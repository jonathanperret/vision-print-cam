//! The CPU's special-purpose registers, where this SoC has its peripherals. Two forms: the number in a variable, or in the instruction.
use core::arch::asm;

#[inline(always)]
pub fn read(spr: u32) -> u32 {
    let value: u32;
    unsafe { asm!("l.mfspr {},{},0", out(reg) value, in(reg) spr, options(nostack)) };
    value
}
#[inline(always)]
pub fn write(spr: u32, value: u32) {
    unsafe { asm!("l.mtspr {},{},0", in(reg) spr, in(reg) value, options(nostack)) };
}
#[inline(always)]
pub fn set(spr: u32, bits: u32) {
    write(spr, read(spr) | bits)
}
#[inline(always)]
pub fn clear(spr: u32, bits: u32) {
    write(spr, read(spr) & !bits)
}
/// The bits of `mask` become those of `value`.
#[inline(always)]
pub fn update(spr: u32, mask: u32, value: u32) {
    write(spr, read(spr) & !mask | value & mask)
}

/// A register's number, loaded where this stands: the compiler can neither keep it over a call nor share it.
#[inline(always)]
pub fn number<const REG: u32>() -> u32 {
    let reg: u32;
    unsafe { asm!("l.ori {},r0,{}", out(reg) reg, const REG, options(nostack)) };
    reg
}

/// The same with the number in the instruction, as the stock firmware does it.
pub mod fixed {
    use core::arch::asm;
    #[inline(always)]
    pub fn read<const REG: u32>() -> u32 {
        let value: u32;
        unsafe { asm!("l.mfspr {},r0,{}", out(reg) value, const REG, options(nostack)) };
        value
    }
    #[inline(always)]
    pub fn write<const REG: u32>(value: u32) {
        unsafe { asm!("l.mtspr r0,{},{}", in(reg) value, const REG, options(nostack)) };
    }
    #[inline(always)]
    pub fn set<const REG: u32>(bits: u32) {
        write::<REG>(read::<REG>() | bits)
    }
    #[inline(always)]
    pub fn clear<const REG: u32>(bits: u32) {
        write::<REG>(read::<REG>() & !bits)
    }
}
