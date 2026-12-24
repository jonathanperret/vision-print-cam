//! The start of a program. It is entered by the BootROM's loader or the launcher's kernel at 96 MHz, with their stack and return address;
//! or by code from the flash, which then has set r7 to 'SPIB' (not used yet). It calls the program's `main`.
use crate::{cache, clock, cold, exception, heap, println, service, time, watchdog};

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
    // The data cache, if it is on: written back, then dropped, 4 KB at a time, and off. The C start-up did the same (camera, 2026-12-24).
    "l.ori r3, r0, 0x1800",
    "l.mfspr r4, r3, 0",
    "l.andi r5, r4, 1",
    "l.sfeqi r5, 0",
    "l.bf 4f",
    "l.nop",
    "l.movhi r5, 0x0200",
    "l.movhi r6, 0x0240",
    "l.addi r8, r0, 255",
    "3: l.mtspr r0, r8, 0x181c",
    "l.mtspr r0, r5, 0x180c",
    "l.mtspr r0, r8, 0x181c",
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

/// The stack pointer and the return address at the entry. Not cleared with the other variables.
#[unsafe(no_mangle)]
#[unsafe(link_section = ".noinit")]
static mut entry_context: [u32; 2] = [0; 2];

/// The stack pointer of whoever started the program: the loader wants it back, and the launcher gives it to the next one.
pub fn loader_stack() -> u32 {
    unsafe { (&raw const entry_context as *const u32).read_volatile() }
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
    // Before all else, the variables included: a camera switched on by its clock's alarm has no finger on POWER to keep it on.
    let power = cold::power();
    unsafe {
        let here = 0u32;
        let (mut p, end) = (&raw mut __stack_bottom, &raw const here as usize - 512);
        while (p as usize) < end {
            p.write_volatile(PAINT);
            p = p.add(1);
        }
        cache::enable();
        let mut p = &raw mut __bss_start;
        while (p as usize) < &raw const __bss_end as usize {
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
        None => println!("the power chip does not answer"),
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
