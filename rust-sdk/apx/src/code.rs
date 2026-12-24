//! Code put into RAM while the program runs: the card launcher's kernel, which a program that starts others carries with it.
use core::arch::asm;

/// Copies `code` to `at`, clears from its end to `end`, and makes the CPU see it there: the data cache written back and emptied, then
/// the instruction cache emptied (off, `0x2008` = 0, on: ../../../re/cpu.md), as the SDK's start-up does.
///
/// # Safety
/// `at..end` must be RAM that nothing else uses, `at` and `end` aligned to 4.
pub unsafe fn load(code: &[u8], at: *mut u8, end: *mut u8) {
    unsafe {
        core::ptr::copy_nonoverlapping(code.as_ptr(), at, code.len());
        core::ptr::write_bytes(at.add(code.len()), 0, end as usize - at as usize - code.len());
        asm!(
            "l.movhi {page},0x0200",
            "l.movhi {stop},0x0240",
            "l.addi {lines},r0,255",
            "2:",
            "l.mtspr r0,{lines},0x181c",
            "l.mtspr r0,{page},0x180c",
            "l.mtspr r0,{lines},0x181c",
            "l.mtspr r0,{page},0x1814",
            "l.addi {page},{page},4096",
            "l.sfne {page},{stop}",
            "l.bf 2b",
            "l.nop",
            "l.mfspr {page},r0,0x2000",
            "l.andi {stop},{page},0xfffe",
            "l.mtspr r0,{stop},0x2000",
            "l.mtspr r0,r0,0x2008",
            "l.mtspr r0,{page},0x2000",
            page = out(reg) _,
            stop = out(reg) _,
            lines = out(reg) _,
            options(nostack),
        );
    }
}
