//! What the camera runs from its flash before our program: it takes the program from the flash, puts it in the RAM, checks it and starts it.
//! When anything is wrong, or BACK is held, it goes to the BootROM's USB loader instead, which takes a program from a computer.
//!
//! How it gets here (tools/flash_image.py, re/flash-replacement.md): the stock bootstrap enters 0x02000418, where either the stock entry has
//! been made a jump to this program, or the flash header names this program in place of the stock application. Its first instructions copy
//! the rest to 0x02380000 and enter it. It never writes the flash.
#![feature(asm_experimental_arch)]
#![no_std]
#![no_main]

use jt5295::{
    console, end, flash,
    keys::{self, Key},
    pm, println, rt, time,
};

// The first instructions, wherever they are run from: they copy the rest to where it is linked and enter it. No stack, no address of their own. The data
// cache is written back as in jt5295's `_start`, which does the rest.
core::arch::global_asm!(
    ".nodelay",
    ".section .prologue, \"ax\"",
    // r9 gets the address of the l.nop; what is to be copied follows these instructions
    "l.jal 0f",
    "9: l.nop",
    "0: l.addi r4, r9, 8f - 9b",
    "l.movhi r5, hi(__blob)",
    "l.ori r5, r5, lo(__blob)",
    "l.movhi r6, hi(__blob_end)",
    "l.ori r6, r6, lo(__blob_end)",
    "1: l.lwz r7, 0(r4)",
    "l.sw 0(r5), r7",
    "l.addi r4, r4, 4",
    "l.addi r5, r5, 4",
    "l.sfne r5, r6",
    "l.bf 1b",
    "l.nop",
    "l.ori r3, r0, 0x1800",
    "l.mfspr r4, r3, 0",
    "l.andi r4, r4, 1",
    "l.sfeqi r4, 0",
    "l.bf 3f",
    "l.nop",
    "l.movhi r5, 0x0200",
    "l.movhi r6, 0x0240",
    "l.addi r8, r0, 255",
    "2: l.mtspr r0, r8, 0x181c",
    "l.mtspr r0, r5, 0x180c",
    "l.mtspr r0, r8, 0x181c",
    "l.mtspr r0, r5, 0x1814",
    "l.addi r5, r5, 4096",
    "l.sfne r5, r6",
    "l.bf 2b",
    "l.nop",
    "3: l.movhi r3, hi(_start)",
    "l.ori r3, r3, lo(_start)",
    "l.jr r3",
    "l.nop",
    "8:",
);

#[path = "../../launcher/kernel/src/elf.rs"]
mod elf;

/// Where the program's file is in the flash (tools/flash_image.py).
const PROGRAM_AT: u32 = 0x10_0000;
/// The stock firmware's settings start here: the program ends before.
const PROGRAM_END: u32 = 0x1f_8000;
/// This program's own memory starts here (flashboot.ld).
const OWN: u32 = 0x0238_0000;

#[panic_handler]
fn panic(info: &core::panic::PanicInfo) -> ! {
    println!("FLASHBOOT: {info}");
    loader()
}

fn loader() -> ! {
    println!("FLASHBOOT: to the USB loader");
    end::to_loader();
    // Only if a card could not be closed, and none was opened.
    loop {}
}

#[repr(C, align(32))]
struct Sector([u32; 128]);

fn bytes(words: &mut [u32; 128]) -> &mut [u8; 512] {
    // SAFETY: the same 512 bytes.
    unsafe { &mut *words.as_mut_ptr().cast() }
}

/// Loads the program and checks it. Where to enter it, or what is wrong.
fn load() -> Result<u32, &'static str> {
    let mut flash = flash::Flash::open().map_err(|_| "the flash does not answer")?;
    let mut sector = Sector([0; 128]);
    flash.read(PROGRAM_AT, bytes(&mut sector.0)).map_err(|_| "no read")?;
    let mut header = elf::Header::EMPTY;
    header.read(&sector.0, PROGRAM_END - PROGRAM_AT).map_err(|_| "no program")?;
    let mut running = header.running;
    for piece in header.pieces.iter().filter(|p| p.end != 0) {
        if piece.end > OWN {
            return Err("the program is where this one is");
        }
        let length = piece.to - piece.from;
        // SAFETY: inside the program's part of the RAM, where nothing of ours is.
        let to = unsafe { core::slice::from_raw_parts_mut(piece.address as *mut u8, (piece.end - piece.address) as usize) };
        let (contents, rest) = to.split_at_mut(length as usize);
        flash.read(PROGRAM_AT + piece.from, contents).map_err(|_| "no read")?;
        running = contents.iter().fold(running, |c, &b| elf::crc_byte(c ^ b as u32));
        rest.fill(0);
    }
    if !running != header.crc {
        return Err("wrong checksum");
    }
    Ok(header.entry)
}

/// Enters the program as the BootROM's loader would, with r7 = 'SPIB' to say that it comes from the flash.
///
/// # Safety
/// `entry` is the entry of a program that is loaded, and every device of ours is put away.
unsafe fn start(entry: u32, stack: u32) -> ! {
    unsafe {
        core::arch::asm!(
            ".nodelay",
            "l.ori r1, {stack}, 0",
            "l.movhi r7, 0x5350",
            "l.ori r7, r7, 0x4942",
            "l.movhi r9, 0x0010",
            "l.ori r9, r9, 0x385c",
            "l.jr {entry}",
            "l.nop",
            entry = in(reg) entry,
            stack = in(reg) stack,
            options(noreturn),
        )
    }
}

fn key() -> Option<Key> {
    time::delay_ms(5);
    jt5295::watchdog::poll();
    keys::read_ladder().and_then(Key::from_ladder)
}

/// The window before the program is read: BACK seen in it asks for the USB loader. While POWER is down the ladder shows nothing else, so the
/// window opens when it is let go, which covers "hold BACK, press POWER". It opens anyway after [`MOST_POWER`]: a POWER held on, or stuck,
/// only delays the start.
fn asked_for_loader() -> bool {
    let start = time::ticks();
    while key() == Some(Key::Power) && time::ticks().wrapping_sub(start) < MOST_POWER {}
    let (start, mut seen) = (time::ticks(), 0);
    // Three readings in a row, 5 ms apart: the ladder passes other keys' values while it changes.
    while seen < 3 {
        seen = if key() == Some(Key::Back) { seen + 1 } else { 0 };
        if seen == 0 && time::ticks().wrapping_sub(start) >= WINDOW {
            return false;
        }
    }
    true
}
const MOST_POWER: u32 = time::ms(2000);
const WINDOW: u32 = time::ms(300);

#[unsafe(no_mangle)]
pub extern "C" fn main() -> i32 {
    // Before anything that takes time: without it the camera goes off when POWER is let go.
    let supplies = pm::enable_supplies();
    console::init();
    println!("FLASHBOOT: supplies {}, ticks {}", if supplies.is_some() { "on" } else { "NOT answering" }, time::ticks());
    // The way back that does not need the program to be good.
    if asked_for_loader() {
        println!("FLASHBOOT: BACK held");
        loader()
    }
    match load() {
        Ok(entry) => {
            println!("FLASHBOOT: program loaded and checked, entry {entry:08x}, ticks {}", time::ticks());
            // The UART, the flash's pins, the ADC, the exception slots, as they were.
            if !end::stop() {
                loader()
            }
            jt5295::watchdog::stop();
            // SAFETY: loaded and checked just now.
            unsafe { start(entry, rt::loader_stack()) }
        }
        Err(why) => {
            println!("FLASHBOOT: {why}");
            loader()
        }
    }
}
