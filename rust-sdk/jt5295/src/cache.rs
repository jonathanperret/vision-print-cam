//! The two caches, 8 KB each, lines of 16 bytes. Range operations: number of lines less one (at most 256 lines) in SPR 0x181c, then the
//! address in 0x180c to write back or 0x1814 to write back and invalidate (re/cpu.md), with the numbers in the instructions, as the stock firmware does.
//!
//! Ported from `runtime.c` of matu6968's [appotech-sdk](https://github.com/matu6968/appotech-sdk) (the range operations): MIT licence, ../../LICENSE-appotech-sdk.
use crate::spr::{self, fixed};

pub const RAM: u32 = 0x0200_0000;
pub const RAM_END: u32 = 0x0240_0000;
pub const LINE: usize = 16;

fn each_block(address: u32, length: usize, f: impl Fn(u32, u32)) {
    let end = (address + length as u32 + 15) & !15;
    let mut at = address & !15;
    debug_assert!(at >= RAM && end <= RAM_END);
    while at < end {
        let count = (end - at).min(4096);
        f((count >> 4) - 1, at);
        at += count;
    }
}
/// Before a device reads this memory.
pub fn clean(address: u32, length: usize) {
    each_block(address, length, |lines, at| {
        fixed::write::<0x181c>(lines);
        fixed::write::<0x180c>(at);
    });
}
/// Before a device writes this memory, and again before the CPU reads it. A line the CPU changes in between is written over the device's: the range must
/// be whole lines, or else nothing next to it may be in use.
pub fn invalidate(address: u32, length: usize) {
    each_block(address, length, |lines, at| {
        fixed::write::<0x181c>(lines);
        fixed::write::<0x1814>(at);
    });
}
/// Writes back, then invalidates.
pub fn flush(address: u32, length: usize) {
    each_block(address, length, |lines, at| {
        fixed::write::<0x181c>(lines);
        fixed::write::<0x180c>(at);
        fixed::write::<0x181c>(lines);
        fixed::write::<0x1814>(at);
    });
}
pub fn clean_slice<T>(s: &[T]) {
    if !s.is_empty() {
        clean(s.as_ptr() as u32, size_of_val(s))
    }
}
/// For a buffer that begins and ends on a line.
pub fn invalidate_slice<T>(s: &mut [T]) {
    assert!((s.as_ptr() as usize | size_of_val(s)) % LINE == 0);
    if !s.is_empty() {
        invalidate(s.as_mut_ptr() as u32, size_of_val(s))
    }
}

/// As the stock firmware does first (0x02022c10, 0x02022c54). A data cache that is on stays as it is: it may hold what RAM does not yet.
/// The other is off and empty since the first instructions of the program (rt.rs).
pub(crate) fn enable() {
    if spr::read(0x1800) & 1 == 0 {
        spr::write(0x1808, RAM);
        spr::set(0x1800, 1);
    }
    if spr::read(0x2000) & 1 == 0 {
        spr::write(0x2008, 0);
        spr::set(0x2000, 1);
    }
}

/// Copies `code` to `at`, clears from its end to `end`, and makes the CPU see it there: the data cache written back and invalidated, then
/// the instruction cache emptied (off, `0x2008` = 0, on: ../../../re/cpu.md). For a program that carries the card launcher's kernel.
///
/// # Safety
/// `at..end` must be RAM that nothing else uses, `at` and `end` aligned to 4.
pub unsafe fn load(code: &[u8], at: *mut u8, end: *mut u8) {
    unsafe {
        core::ptr::copy_nonoverlapping(code.as_ptr(), at, code.len());
        core::ptr::write_bytes(at.add(code.len()), 0, end as usize - at as usize - code.len());
    }
    flush(at as u32, end as usize - at as usize);
    invalidate_code();
}
/// Empties the instruction cache, which else goes on giving the code that was there before. What was written must be in RAM already ([`clean`]).
pub fn invalidate_code() {
    let control = spr::read(0x2000);
    spr::write(0x2000, control & !1);
    spr::write(0x2008, 0);
    spr::write(0x2000, control);
}
