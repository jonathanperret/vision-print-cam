//! The chip's registers. Each write has its register's number in the instruction, where ../../tools/check_kernel.py reads it.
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

/// The 32768 Hz counter, 14 bits.
fn counter() -> u32 {
    read::<0x9804>() & 0x3fff
}

/// Time since its creation, right as long as it is asked at least every half second.
pub struct Timer {
    last: u32,
    ticks: u32,
}
impl Timer {
    pub fn start() -> Timer {
        Timer { last: counter(), ticks: 0 }
    }
    pub fn ticks(&mut self) -> u32 {
        let now = counter();
        self.ticks += now.wrapping_sub(self.last) & 0x3fff;
        self.last = now;
        self.ticks
    }
}

/// As the stock firmware does (0x02027f64), with the timeout our programs use (appotech-sdk/src/watchdog.c).
pub fn feed_watchdog() {
    write::<0x880c>(0x0005_0005);
}
