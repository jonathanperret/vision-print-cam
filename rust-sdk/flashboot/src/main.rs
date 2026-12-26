//! What the camera runs from its flash before our program: it takes the program from the flash, unpacks it into the RAM, checks it and starts
//! it. When anything is wrong, or BACK is held, it goes to the BootROM's USB loader instead, which takes a program from a computer; with M
//! held it puts the stock firmware back in the RAM and enters it. It waits for no key.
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
    cold, pmic, println, rt, spr, time,
};

// The rehearsal is launched over USB with a stack in on-chip RAM, where [`end::to_loader`] has nothing to correct. So it first does as the stock
// bootstrap does at power-on (0x340): the page of the BootROM's stack to 0x1e6c, the pointer in its first word, then its own stack at the top
// of the RAM chip.
#[cfg(feature = "from-ram")]
core::arch::global_asm!(
    ".nodelay",
    ".section .prologue, \"ax\"",
    "l.andi r5, r1, 0xff00",
    "l.ori r6, r0, 0x1e6c",
    "l.addi r8, r0, 64",
    "1: l.lwz r7, 0(r5)",
    "l.sw 0(r6), r7",
    "l.addi r5, r5, 4",
    "l.addi r6, r6, 4",
    "l.addi r8, r8, -1",
    "l.sfnei r8, 0",
    "l.bf 1b",
    "l.nop",
    "l.addi r7, r1, -4",
    "l.sw 0x1e6c(r0), r7",
    "l.movhi r1, 0x023f",
    "l.ori r1, r1, 0xfffc",
);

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
    // the instruction cache off and emptied: what was just copied is code
    "3: l.ori r3, r0, 0x2000",
    "l.mfspr r4, r3, 0",
    "l.andi r4, r4, 0xfffe",
    "l.mtspr r3, r4, 0",
    "l.mtspr r3, r0, 8",
    "l.nop",
    "l.nop",
    "l.movhi r3, hi(_start)",
    "l.ori r3, r3, lo(_start)",
    "l.jr r3",
    "l.nop",
    "8:",
);

#[path = "../../launcher/kernel/src/elf.rs"]
mod elf;
mod inflate;

/// The program in the flash, packed by tools/flash_image.py: "PACK", the length packed, the length unpacked, a raw deflate stream. It lies in
/// the sectors of the stock photo frames.
const PROGRAM_AT: u32 = 0x08_3000;
/// The end of the stock photo frames' sectors (the tool keeps the program shorter when their last 48 KB hold something else).
const PROGRAM_END: u32 = 0x0e_3000;
/// The program's file is unpacked here, and its pieces copied down from there: nothing of a program may be from here on.
const BUFFER: u32 = 0x0228_0000;
/// This program's own memory starts here (flashboot.ld).
const OWN: u32 = 0x0238_0000;

#[cfg(feature = "stock-mode")]
/// The stock application: where it is in the flash and in the RAM, and its checksum (zlib's) as the camera came.
const STOCK_AT: u32 = 0x2200;
#[cfg(feature = "stock-mode")]
const STOCK_BYTES: u32 = 994 * 512;
#[cfg(feature = "stock-mode")]
const STOCK_CRC: u32 = 0x9caa_2985;
#[cfg(feature = "stock-mode")]
/// Its entry, and what is there in a stock flash and in one where it jumps to us.
const ENTRY: u32 = 0x0200_0418;
#[cfg(feature = "stock-mode")]
const STOCK_WORD: u32 = 0xd7e1_4ffc;
#[cfg(feature = "stock-mode")]
const JUMP_WORD: u32 = 0x0001_4000;
#[cfg(feature = "stock-mode")]
/// The twelve sectors that this program lies over when the entry is a jump, and where the tool keeps a copy of what was there.
const DISPLACED_AT: u32 = 0x5_2000;
#[cfg(feature = "stock-mode")]
const DISPLACED_BYTES: u32 = 0xc000;
#[cfg(feature = "stock-mode")]
const COPY_AT: u32 = 0x0d_7000;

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
struct Chunk([u8; 4096]);

/// A piece of the flash from `at` on, in the packed program's part.
#[cfg(not(feature = "from-ram"))]
fn fetch(flash: &mut flash::Flash, at: u32, to: &mut [u8]) -> Result<(), ()> {
    flash.read(at, to).map_err(|_| ())
}
/// The same from the RAM, where rehearsal.py has put what the flash would hold.
#[cfg(feature = "from-ram")]
fn fetch(_: &mut flash::Flash, at: u32, to: &mut [u8]) -> Result<(), ()> {
    const IN_RAM: u32 = 0x0218_0000;
    // SAFETY: a piece of this program's file, loaded by whoever started it, below the buffer.
    let from = unsafe { core::slice::from_raw_parts((IN_RAM + (at - PROGRAM_AT)) as *const u8, to.len()) };
    to.copy_from_slice(from);
    Ok(())
}

/// Reads the packed program and unpacks it at [`BUFFER`]; the file it is.
fn unpack(flash: &mut flash::Flash) -> Result<&'static [u8], &'static str> {
    let mut chunk = Chunk([0; 4096]);
    fetch(flash, PROGRAM_AT, &mut chunk.0).map_err(|_| "no read")?;
    let word = |n: usize| u32::from_le_bytes([chunk.0[n], chunk.0[n + 1], chunk.0[n + 2], chunk.0[n + 3]]);
    let (packed, size) = (word(4), word(8));
    if &chunk.0[..4] != b"PACK" || packed > PROGRAM_END - PROGRAM_AT - 12 || size < 512 || size > OWN - BUFFER {
        return Err("no program");
    }
    // SAFETY: memory between the program's and ours, which nothing else uses.
    let out = unsafe { core::slice::from_raw_parts_mut(BUFFER as *mut u8, size as usize) };
    let (mut at, mut from, mut left) = (PROGRAM_AT, 12, packed);
    let next = move || {
        left = left.checked_sub(1)?;
        if from == chunk.0.len() {
            at += chunk.0.len() as u32;
            from = 0;
            fetch(flash, at, &mut chunk.0).ok()?;
        }
        from += 1;
        Some(chunk.0[from - 1])
    };
    inflate::Input::new(next).inflate(out).ok_or("the program does not unpack")?;
    Ok(out)
}

/// Puts the program in its place and checks it. Where to enter it, or what is wrong.
fn load() -> Result<u32, &'static str> {
    let mut flash = flash::Flash::open().map_err(|_| "the flash does not answer")?;
    let file = unpack(&mut flash)?;
    let mut sector = [0u32; 128];
    for (word, bytes) in sector.iter_mut().zip(file.chunks_exact(4)) {
        *word = u32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]);
    }
    let mut header = elf::Header::EMPTY;
    header.read(&sector, file.len() as u32).map_err(|_| "no program")?;
    let mut running = header.running;
    for piece in header.pieces.iter().filter(|p| p.end != 0) {
        if piece.end > BUFFER {
            return Err("the program is too big");
        }
        let contents = &file[piece.from as usize..piece.to as usize];
        // SAFETY: inside the program's part of the RAM, below what it is copied from.
        let to = unsafe { core::slice::from_raw_parts_mut(piece.address as *mut u8, (piece.end - piece.address) as usize) };
        let (start, rest) = to.split_at_mut(contents.len());
        start.copy_from_slice(contents);
        rest.fill(0);
        running = start.iter().fold(running, |c, &b| elf::crc_byte(c ^ b as u32));
        jt5295::watchdog::poll();
    }
    if !running != header.crc {
        return Err("wrong checksum");
    }
    Ok(header.entry)
}

#[cfg(feature = "stock-mode")]
/// The stock application in its place in the RAM, byte for byte as the camera came, whichever way led here.
fn load_stock() -> Result<(), &'static str> {
    let mut flash = flash::Flash::open().map_err(|_| "the flash does not answer")?;
    // SAFETY: the stock application's place, far below ours.
    let ram = unsafe { core::slice::from_raw_parts_mut((ENTRY - 0x418) as *mut u8, STOCK_BYTES as usize) };
    flash.read(STOCK_AT, ram).map_err(|_| "no read")?;
    let entry = ENTRY as *mut u32;
    // SAFETY: a word of what was just read.
    if unsafe { entry.read_volatile() } == JUMP_WORD {
        unsafe { entry.write_volatile(STOCK_WORD) };
        let at = (DISPLACED_AT - STOCK_AT) as usize;
        flash.read(COPY_AT, &mut ram[at..at + DISPLACED_BYTES as usize]).map_err(|_| "no read")?;
    }
    jt5295::watchdog::poll();
    if !ram.iter().fold(!0, |c, &b| elf::crc_byte(c ^ b as u32)) != STOCK_CRC {
        return Err("the stock application is not whole");
    }
    Ok(())
}

// The way out of this program, to ours or to the stock firmware (r3 = entry, r4 = stack, r5 and r6 = what r7 and r8 get): all of the RAM
// written back and invalidated, then both caches off, as the BootROM's loader and the stock bootstrap leave them. What was loaded is still in the data
// cache, and the instruction cache must not run anything older.
core::arch::global_asm!(
    ".nodelay",
    ".section .text.enter, \"ax\"",
    ".global enter",
    ".type enter, @function",
    "enter:",
    "l.movhi r11, 0x0200",
    "l.movhi r13, 0x0240",
    "l.addi r15, r0, 255",
    "1: l.mtspr r0, r15, 0x181c",
    "l.mtspr r0, r11, 0x180c",
    "l.mtspr r0, r15, 0x181c",
    "l.mtspr r0, r11, 0x1814",
    "l.addi r11, r11, 4096",
    "l.sfne r11, r13",
    "l.bf 1b",
    "l.nop",
    "l.addi r11, r0, 0x1800",
    "l.mfspr r13, r11, 0",
    "l.andi r13, r13, 0xfffe",
    "l.mtspr r11, r13, 0",
    "l.addi r11, r0, 0x2000",
    "l.mfspr r13, r11, 0",
    "l.andi r13, r13, 0xfffe",
    "l.mtspr r11, r13, 0",
    // emptied too (SPR 0x2008), now that it is off: off and on alone would keep the old code
    "l.mtspr r11, r0, 8",
    "l.nop",
    "l.nop",
    "l.ori r1, r4, 0",
    "l.ori r7, r5, 0",
    "l.ori r8, r6, 0",
    "l.movhi r9, 0x0010",
    "l.ori r9, r9, 0x385c",
    "l.jr r3",
    "l.nop",
);
unsafe extern "C" {
    /// # Safety
    /// A program is loaded at `entry`, and every device of ours is put away.
    fn enter(entry: u32, stack: u32, r7: u32, r8: u32) -> !;
}
#[cfg(feature = "stock-mode")]
/// The stock bootstrap's stack, at the top of the RAM.
const STOCK_STACK: u32 = 0x023f_fffc;

#[derive(Clone, Copy, PartialEq)]
enum Asked {
    Program,
    Loader,
    Stock,
}

fn key() -> Option<Key> {
    time::delay_ms(5);
    jt5295::watchdog::poll();
    keys::read_ladder().and_then(Key::from_ladder)
}

/// The window before the program is read: BACK seen in it asks for the USB loader, M for the stock firmware. While POWER is down the ladder
/// shows nothing else, so the window opens when it is let go, which covers "hold the key, press POWER". It opens anyway after
/// [`MOST_POWER`]: a POWER held on, or stuck, only delays the start.
fn asked(window: u32) -> Asked {
    let start = time::ticks();
    while key() == Some(Key::Power) && time::ticks().wrapping_sub(start) < MOST_POWER {}
    let (start, mut last, mut seen) = (time::ticks(), Asked::Program, 0);
    // Three readings in a row, 5 ms apart: the ladder passes other keys' values while it changes.
    loop {
        let now = match key() {
            Some(Key::Back) => Asked::Loader,
            Some(Key::M) if cfg!(feature = "stock-mode") => Asked::Stock,
            _ => Asked::Program,
        };
        seen = if now == last { seen + 1 } else { 1 };
        last = now;
        if now != Asked::Program {
            if seen >= 3 {
                return now;
            }
        } else if time::ticks().wrapping_sub(start) >= window {
            return now;
        }
    }
}
const MOST_POWER: u32 = time::ms(2000);
const WINDOW: u32 = time::ms(300);
/// After the clock's alarm nobody is at the keys: one short look, for a key already down.
const WINDOW_AFTER_ALARM: u32 = 0;

/// The UART, the flash's pins, the ADC, the exception slots, the watchdog, as they were.
fn put_away() {
    if !end::stop() {
        loader()
    }
    jt5295::watchdog::stop();
}

#[unsafe(no_mangle)]
pub extern "C" fn main() -> i32 {
    // jt5295's start has switched the supplies on already, before anything else, and noted whether the clock's alarm was pending, which that
    // clears: the program is told in r8, the PMIC's control word with that bit as it was.
    let power = spr::read(0x88e0) & !2 | if cold::alarm_at_start() { 2 } else { 0 };
    let supplies = pmic::enable_supplies();
    console::init();
    if cfg!(feature = "from-ram") {
        println!("FLASHBOOT: rehearsal, the program is read from the RAM");
    }
    println!("FLASHBOOT: supplies {}, alarm {}, ticks {}", if supplies.is_some() { "on" } else { "NOT answering" }, cold::alarm_at_start(), time::ticks());
    // The ways out that do not need the program to be good.
    // bit 1: the clock's alarm has come and nobody has cleared it (stock 0x0202aa48)
    match asked(if power & 2 != 0 { WINDOW_AFTER_ALARM } else { WINDOW }) {
        Asked::Loader => {
            println!("FLASHBOOT: BACK held");
            loader()
        }
        #[cfg(not(feature = "stock-mode"))]
        Asked::Stock => {}
        #[cfg(feature = "stock-mode")]
        Asked::Stock => {
            println!("FLASHBOOT: M held");
            if let Err(why) = load_stock() {
                println!("FLASHBOOT: {why}");
                loader()
            }
            println!("FLASHBOOT: stock firmware in place, ticks {}", time::ticks());
            put_away();
            // The USB pull-up off (a start from the RAM has it on). The clock stays at the 144 MHz that the bootstrap gives it.
            spr::clear(0xa004, 0x40);
            // SAFETY: the stock application is in its place, and checked.
            unsafe { enter(ENTRY, STOCK_STACK, 0, 0) }
        }
        Asked::Program => {}
    }
    match load() {
        Ok(entry) => {
            println!("FLASHBOOT: program loaded and checked, entry {entry:08x}, ticks {}", time::ticks());
            // the sensors' supply has had its time when the program starts, however quickly it was loaded
            cold::sensors_ready();
            put_away();
            // SAFETY: loaded and checked just now. r7 = 'SPIB': from the flash. r8: the PMIC's control word as it was before anything
            // here wrote to it.
            unsafe { enter(entry, rt::loader_stack(), 0x5350_4942, power) }
        }
        Err(why) => {
            println!("FLASHBOOT: {why}");
            loader()
        }
    }
}
