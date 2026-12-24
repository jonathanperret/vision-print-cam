//! Code in on-chip RAM: no cache there and none needed, an instruction a cycle (`re/cpu.md`). The program's `code-inside.ld` says which
//! functions run from it, only Rust ones: the SDK runs before [`load`]; the program file has them with the rest, and [`load`] puts them in place.

/// Puts in place what the program's `code-inside.ld` lists. The first thing `main` does.
#[macro_export]
macro_rules! load_internal_code {
    () => {{
        unsafe extern "C" {
            static mut __internal_start: u32;
            static __internal_end: u32;
            static __internal_source: u32;
        }
        // SAFETY: the linker script's, and nothing in there has been called yet
        unsafe { $crate::internal::load(&raw mut __internal_start, &raw const __internal_end, &raw const __internal_source) }
    }};
}

/// Copies `source`, as long as from `start` to `end`, to `start`, and has the CPU see it.
///
/// # Safety
/// The three are the linker script's `__internal_*`; nothing in there has been called yet.
#[inline(always)]
pub unsafe fn load(start: *mut u32, end: *const u32, source: *const u32) {
    // word by word, volatile: not a call to memcpy, which may be one of those to copy
    let (mut to, mut from) = (start, source);
    while to.cast_const() < end {
        unsafe {
            to.write_volatile(from.read_volatile());
            to = to.add(1);
            from = from.add(1);
        }
    }
    // the instruction cache off, dropped, on again if it was on: the way that works (`re/cpu.md`)
    let control = crate::spr::read(0x2000);
    crate::spr::write(0x2000, control & !1);
    crate::spr::write(0x2008, 0);
    crate::spr::write(0x2000, control);
}
