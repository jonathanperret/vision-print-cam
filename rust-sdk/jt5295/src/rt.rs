//! The start of a program. It is entered by the BootROM's loader or the kernel at 96 MHz, with their stack and return address;
//! or by the flash's starter, with r7 = [`FROM_FLASH`] and r8 = SPR 0x88e0 as it was before the starter switched the supplies on, and
//! [`SCREEN_LIT`]. It calls the program's `main`.
//!
//! Ported from `startup.S` of matu6968's [appotech-sdk](https://github.com/matu6968/appotech-sdk) (the entry code): MIT licence, ../../LICENSE-appotech-sdk.
use crate::{cache, clock, cold, exception, heap, println, service, spr, time, watchdog};

core::arch::global_asm!(
    ".nodelay",
    ".section .text.entry, \"ax\"",
    ".global _start",
    ".type _start, @function",
    "_start:",
    // The instruction cache off and emptied, before anything else: the stock firmware leaves it on, with its own code of these addresses. A C
    // program that did not do this started 0 times of 9 from there, and 3 of 3 with it (camera, 2026-12-24). `cache::enable` puts it on.
    "l.ori r4, r0, 0x2000",
    "l.mfspr r5, r4, 0",
    "l.addi r6, r0, -2",
    "l.and r5, r5, r6",
    "l.mtspr r4, r5, 0",
    "l.mtspr r4, r0, 8",
    "l.nop",
    "l.nop",
    // every interrupt line masked: the stock firmware leaves 16, 23 and 26 on
    "l.ori r4, r0, 0x4800",
    "l.mtspr r4, r0, 0",
    // The data cache, if it is on: written back, then invalidated, 4 KB at a time, and off. The C start-up did the same (camera, 2026-12-24).
    "l.ori r3, r0, 0x1800",
    "l.mfspr r4, r3, 0",
    "l.andi r5, r4, 1",
    "l.sfeqi r5, 0",
    "l.bf 4f",
    "l.nop",
    "l.movhi r5, 0x0200",
    "l.movhi r6, 0x0240",
    "l.addi r11, r0, 255",
    "3: l.mtspr r0, r11, 0x181c",
    "l.mtspr r0, r5, 0x180c",
    "l.mtspr r0, r11, 0x181c",
    "l.mtspr r0, r5, 0x1814",
    "l.addi r5, r5, 4096",
    "l.sfne r5, r6",
    "l.bf 3b",
    "l.nop",
    "l.addi r5, r0, -2",
    "l.and r4, r4, r5",
    "l.mtspr r3, r4, 0",
    "4:",
    "l.movhi r10, hi(entry_context)",
    "l.ori r10, r10, lo(entry_context)",
    "l.sw 0(r10), r1",
    "l.sw 4(r10), r9",
    "l.sw 8(r10), r7",
    "l.sw 12(r10), r8",
    // interrupts off (bits 1 and 2 of the status register), the rest of it as it is
    "l.ori r4, r0, 0x18",
    "l.mfspr r5, r4, 0",
    "l.addi r6, r0, -7",
    "l.and r5, r5, r6",
    "l.mtspr r4, r5, 0",
    "l.movhi r1, hi(__stack_top)",
    "l.ori r1, r1, lo(__stack_top)",
    "l.jal rt_start",
    "l.nop",
);

/// In r7 at the entry: the letters SPIB.
pub const FROM_FLASH: u32 = 0x5350_4942;
/// With it, in r8, a bit that SPR 0x88e0 does not have: the starter has left the screen on, as [`crate::lcd::already_up`] wants it, showing
/// `splash::AWAKE`.
pub const SCREEN_LIT: u32 = 1 << 31;
/// And a sound plays that the program is to take over ([`crate::audio::take_over`]).
pub const SOUNDS: u32 = 1 << 30;
/// And there too, the panel's period as the starter has measured it, in ticks (0: it has not): ten bits from here on.
pub const PERIOD_AT: u32 = 20;
pub const PERIOD_MOST: u32 = 0x3ff;

/// The stack pointer, the return address, r7 and r8 at the entry. Not cleared with the other variables.
#[unsafe(no_mangle)]
#[unsafe(link_section = ".noinit")]
static mut entry_context: [u32; 4] = [0; 4];

/// What the flash's starter found in SPR 0x88e0; `None` if it did not start this program.
pub(crate) fn power_word_of_starter() -> Option<u32> {
    let [_, _, from, word] = unsafe { (&raw const entry_context).read_volatile() };
    (from == FROM_FLASH).then_some(word)
}
/// The panel's period, if the starter has measured it: for [`crate::lcd::period_known`].
pub fn starter_period() -> Option<u32> {
    power_word_of_starter().map(|word| word >> PERIOD_AT & PERIOD_MOST).filter(|&period| period != 0)
}

/// The stack pointer of whoever started the program: the loader wants it back, and the camera application gives it to the next one.
pub fn loader_stack() -> u32 {
    unsafe { (&raw const entry_context as *const u32).read_volatile() }
}

/// Whether code of the flash started the program (rust-sdk/flashboot): r7 was 'SPIB'. The loader, the stock firmware's ways in and the
/// kernel leave something else there.
pub fn from_flash() -> bool {
    unsafe { (&raw const entry_context as *const u32).add(2).read_volatile() == FROM_FLASH }
}

/// Timer 0 as this program found it, control and count, before the clock was set up. For the starter: the stock bootstrap's check of the 32768 Hz
/// oscillator (0x830) sets the count to 0 in each of its rounds and leaves it running, so it says how long ago the last round began.
pub fn timer_at_entry() -> [u32; 2] {
    unsafe { (&raw const TIMER_AT_ENTRY).read_volatile() }
}
#[unsafe(link_section = ".noinit")]
static mut TIMER_AT_ENTRY: [u32; 2] = [0; 2];

/// Whether the starter's face is on the screen ([`SCREEN_LIT`]).
pub fn starter_shows() -> bool {
    power_word_of_starter().is_some_and(|word| word & SCREEN_LIT != 0)
}

/// Whether the starter's sound still plays ([`SOUNDS`]).
pub fn starter_sounds() -> bool {
    power_word_of_starter().is_some_and(|word| word & SOUNDS != 0)
}

unsafe extern "C" {
    static mut __bss_start: u32;
    static __bss_end: u32;
    static mut __stack_bottom: u32;
    fn main() -> i32;
}

/// The least the stack ever had left, in bytes. It is painted at the start.
pub fn stack_left() -> usize {
    let bottom = &raw const __stack_bottom;
    let mut n = 0;
    while unsafe { bottom.add(n).read_volatile() } == PAINT {
        n += 1;
    }
    4 * n
}
const PAINT: u32 = 0xa5a5_a5a5;

#[unsafe(no_mangle)]
extern "C" fn rt_start() -> ! {
    // SAFETY: nothing else runs yet. Two registers, some cycles.
    unsafe { (&raw mut TIMER_AT_ENTRY).write_volatile([spr::read(0x9800), spr::read(0x9804)]) };
    // Before all else, the variables included: a camera switched on by its clock's alarm has no finger on POWER to keep it on.
    let power = cold::power();
    unsafe {
        // before the stack is painted: 50 ms without them
        cache::enable();
        let here = 0u32;
        let (mut p, end) = (&raw mut __stack_bottom, &raw const here as usize - 512);
        while (p as usize) < end {
            p.write_volatile(PAINT);
            p = p.add(1);
        }
        let mut p = &raw mut __bss_start;
        // (the starter that leaves the screen on has cleared them, and written that back: 60 ms for the camera application's)
        while !starter_shows() && (p as usize) < &raw const __bss_end as usize {
            p.write_volatile(0);
            p = p.add(1);
        }
    }
    exception::boot();
    exception::install();
    watchdog::start();
    if !clock::start() {
        watchdog::reset();
    }
    time::init();
    let chip = cold::start(power);
    heap::init();
    match power.supplies {
        Some(true) if chip => {}
        Some(on) => println!(
            "cold start: supplies were {}, chip {}, alarm {}",
            if on { "on" } else { "off" },
            if chip { "set up" } else { "not set up" },
            if power.alarm { "pending" } else { "not pending" }
        ),
        None => println!("the PMIC does not answer"),
    }
    if let Some(crash) = exception::previous() {
        println!("previous run died in CPU exception {:#x} ({}): {crash:x?}", crash.vector, exception::name(crash.vector));
    }
    unsafe { main() };
    println!("main returned");
    loop {
        service::main();
    }
}
