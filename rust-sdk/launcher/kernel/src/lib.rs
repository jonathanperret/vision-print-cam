//! The launcher's kernel: the only part of it that reads the card, and the part that is still there while a program takes the place of
//! the rest. The menu lists, checks and starts programs with these functions, so it cannot show a file that is then read differently.
//!
//! Code, constants, variables and buffers are together at the top of the RAM, above the stack (../../launcher.ld). It is linked on its own
//! first (../../Makefile), which fails if it needs anything from outside, a panic included.
//!
//! While a program runs, the kernel stays in RAM. The program ends by going to `kernel_return`, which loads again whoever started it: the
//! launcher, or the camera application (record.rs).
#![no_std]
#![feature(asm_experimental_arch)]

mod api;
mod app;
mod elf;
mod fat;
mod power;
mod record;
mod sd;
mod spr;

use api::{Entry, Error, MORE};
use app::Program;
use core::ptr::addr_of_mut;
use elf::RAM_END;
use fat::{File, Folder, Volume};
use record::Record;
use sd::Card;
use spr::Timer;

struct Kernel {
    card: Card,
    volume: Volume,
    /// The first cluster of the folder chosen, and how far its listing is.
    folder: u32,
    list: Folder,
    program: Program,
    cluster: u32,
    size: u32,
    good: bool,
    returned: bool,
    found: Entry,
}
// All zero: kernel_return clears it, and kernel.ld makes sure that no variable starts otherwise.
static mut KERNEL: Kernel = Kernel {
    card: Card::NONE,
    volume: Volume::EMPTY,
    folder: 0,
    list: Folder::EMPTY,
    program: Program::EMPTY,
    cluster: 0,
    size: 0,
    good: false,
    returned: false,
    found: Entry::EMPTY,
};
/// One at a time: nothing here is called from an interrupt, nor from `idle`.
fn kernel() -> &'static mut Kernel {
    unsafe { &mut *addr_of_mut!(KERNEL) }
}

unsafe extern "C" {
    /// The kernel's first byte (../../launcher.ld): the only name that comes from outside.
    static __kernel_start: u8;
    /// appotech-sdk/src/clock_pair.S, which the Makefile links into the kernel: from 144 MHz to the 96 MHz a program expects.
    fn apx_clock_apply_96();
    fn kernel_jump(stack: u32, entry: u32) -> !;
    fn kernel_return() -> !;
    /// The end of the code and constants (../kernel.ld).
    static __kernel_fixed_end: u8;
}
fn kernel_start_address() -> u32 {
    &raw const __kernel_start as u32
}

/// At the kernel's first byte.
#[unsafe(link_section = ".record")]
static mut RECORD: Record = Record::EMPTY;

fn code(result: Result<(), Error>) -> u32 {
    match result {
        Ok(()) => 0,
        Err(e) => e as u32,
    }
}

#[unsafe(no_mangle)]
pub extern "C" fn kernel_mount(idle: extern "C" fn()) -> u32 {
    let k = kernel();
    k.good = false;
    k.card.idle = Some(idle);
    if k.card.start().is_err() {
        return Error::NoCard as u32;
    }
    code(k.volume.mount(&mut k.card))
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn kernel_open_folder(name: *const u8, length: usize) -> u32 {
    let k = kernel();
    let root = k.volume.root();
    let name = unsafe { core::slice::from_raw_parts(name, length) };
    let found = k.list.find(&mut k.volume, &mut k.card, root, name, &mut k.found);
    // Not `root` for a folder without a cluster: on FAT16 both are 0.
    let found = found.and(if k.found.folder && k.found.cluster != 0 { Ok(()) } else { Err(Error::NotFound) });
    if found.is_ok() {
        k.folder = k.found.cluster;
        k.list.open(k.folder);
    }
    code(found)
}

#[unsafe(no_mangle)]
pub extern "C" fn kernel_next(entry: &mut Entry) -> u32 {
    let k = kernel();
    match k.list.next(&mut k.volume, &mut k.card, entry) {
        Ok(true) => 0,
        Ok(false) => Error::NotFound as u32,
        Err(e) => e as u32,
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn kernel_find(name: *const u8, length: usize, entry: &mut Entry) -> u32 {
    let k = kernel();
    let name = unsafe { core::slice::from_raw_parts(name, length) };
    code(k.list.find(&mut k.volume, &mut k.card, k.folder, name, entry))
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn kernel_read(cluster: u32, size: u32, to: *mut u8, most: usize, read: &mut usize) -> u32 {
    let k = kernel();
    let wanted = most.min(size as usize);
    *read = 0;
    let mut file = File::open(cluster, wanted as u32);
    code(file.read_all(&mut k.volume, &mut k.card, &mut |block| {
        let count = (wanted - *read).min(512);
        unsafe { core::ptr::copy_nonoverlapping(block.as_ptr() as *const u8, to.add(*read), count) };
        *read += count;
    }))
}

#[unsafe(no_mangle)]
pub extern "C" fn kernel_check(cluster: u32, size: u32) -> u32 {
    let k = kernel();
    (k.cluster, k.size, k.good) = (cluster, size, false);
    code(k.program.open(&mut k.volume, &mut k.card, cluster, size, kernel_start_address(), false))
}

#[unsafe(no_mangle)]
pub extern "C" fn kernel_check_more(most: u32) -> u32 {
    let k = kernel();
    match k.program.read(&mut k.volume, &mut k.card, most, 0, false) {
        Ok(true) => {
            k.good = true;
            0
        }
        Ok(false) => MORE,
        Err(e) => e as u32,
    }
}

#[unsafe(no_mangle)]
pub extern "C" fn kernel_card_off() {
    kernel().card.off();
}

#[unsafe(no_mangle)]
pub extern "C" fn kernel_returned(cluster: &mut u32, size: &mut u32) -> u32 {
    let k = kernel();
    if !core::mem::take(&mut k.returned) {
        return Error::NotFound as u32;
    }
    (*cluster, *size) = (k.cluster, k.size);
    0
}

#[unsafe(no_mangle)]
pub extern "C" fn kernel_start(stack: u32, home: u32) -> ! {
    let k = kernel();
    if !k.good {
        restart();
    }
    k.card.idle = None;
    let mut unplugged = unplug();
    if load(k, k.cluster, k.size, &mut unplugged).is_err() {
        restart() // the menu is gone
    }
    let end = &raw const __kernel_fixed_end as u32;
    Record { end, back: kernel_return as *const () as u32, stack, cluster: k.cluster, size: k.size, home, ..Record::EMPTY }.put();
    leave(k, stack, unplugged)
}

/// The end of a program: loads the menu (or the camera application) below the kernel and starts it. `kernel_return` has cleared the kernel's variables.
#[unsafe(no_mangle)]
extern "C" fn kernel_returned_to() -> ! {
    let record = unsafe { addr_of_mut!(RECORD).read_volatile() };
    // As in the file, which it is about to be compared with.
    unsafe { addr_of_mut!(RECORD).write_volatile(Record::EMPTY) };
    let k = kernel();
    spr::feed_watchdog();
    let mut unplugged = unplug();
    if home(k, record.home, &mut unplugged).is_err() {
        k.card.off();
        unsafe { apx_clock_apply_96() };
        spr::write::<0x880c>(0x5500);
        power::off()
    }
    (k.cluster, k.size, k.returned) = (record.cluster, record.size, true);
    leave(k, record.stack, unplugged)
}

/// Loads what comes after a program.
fn home(k: &mut Kernel, which: u32, unplugged: &mut Timer) -> Result<(), Error> {
    k.card.start()?;
    k.volume.mount(&mut k.card)?;
    if which == record::HOME_CAMERA && from_apps(k, b"camera.elf", false, unplugged).is_ok() {
        return Ok(());
    }
    from_apps(k, b"launcher.elf", true, unplugged)
}

/// Loads `APPS/name`. The `launcher` has this kernel as one of its pieces; anything else is a program like the others.
fn from_apps(k: &mut Kernel, name: &[u8], launcher: bool, unplugged: &mut Timer) -> Result<(), Error> {
    let mut folder = k.volume.root();
    for (name, is_folder) in [(&b"APPS"[..], true), (name, false)] {
        k.list.find(&mut k.volume, &mut k.card, folder, name, &mut k.found)?;
        folder = k.found.cluster;
        if k.found.folder != is_folder || folder == 0 {
            return Err(Error::NotFound);
        }
    }
    let (cluster, size) = (folder, k.found.size);
    k.program.open(&mut k.volume, &mut k.card, cluster, size, kernel_start_address(), launcher)?;
    while !k.program.read(&mut k.volume, &mut k.card, 64, 0, false)? {
        unplugged.ticks();
    }
    load(k, cluster, size, unplugged)
}

/// The USB pull-up goes off, so that the computer sees what is started as something newly plugged in.
fn unplug() -> Timer {
    spr::clear::<0xa004>(0x40);
    Timer::start()
}

/// Puts the program last checked in its place.
fn load(k: &mut Kernel, cluster: u32, size: u32, unplugged: &mut Timer) -> Result<(), Error> {
    k.program.clear(0, || {
        spr::feed_watchdog();
        unplugged.ticks();
    });
    k.program.rewind(cluster, size);
    while !k.program.read(&mut k.volume, &mut k.card, 64, 0, true)? {
        unplugged.ticks();
    }
    Ok(())
}

/// Goes to what was loaded, with the chip in the state apx_app_launch (appotech-sdk/src/app_launch.c) left it in, which is about that of
/// a start over USB.
fn leave(k: &mut Kernel, stack: u32, mut unplugged: Timer) -> ! {
    while unplugged.ticks() < 3277 {
        spr::feed_watchdog();
    }
    k.card.off();
    unsafe { apx_clock_apply_96() };
    spr::write::<0x880c>(0x5500); // the watchdog off
    unsafe { kernel_jump(stack, k.program.header.entry) }
}

/// The camera starts again, with the stock firmware: 0x02027f7c.
fn restart() -> ! {
    loop {
        spr::write::<0x880c>(0x39);
    }
}

// Where a program goes at its end. Its memory, stack included, is of no use any more: the kernel takes that stack from its top, the variables
// are cleared.
core::arch::global_asm!(
    ".nodelay",
    ".section .text.kernel_return,\"ax\",@progbits",
    ".global kernel_return",
    ".type kernel_return,@function",
    "kernel_return:",
    "l.movhi r1,hi(__kernel_start)",
    "l.ori r1,r1,lo(__kernel_start)",
    "l.movhi r3,hi(__kernel_variables)",
    "l.ori r3,r3,lo(__kernel_variables)",
    "l.movhi r4,hi(__kernel_end)",
    "l.ori r4,r4,lo(__kernel_end)",
    "1: l.sw 0(r3),r0",
    "l.addi r3,r3,4",
    "l.sfne r3,r4",
    "l.bf 1b",
    "l.nop",
    "l.j kernel_returned_to",
    "l.nop",
    ".size kernel_return,.-kernel_return",
    ".text",
);

// Writes the data cache back and empties it, 4 KB at a time, puts both caches off, and goes. No memory is used from the first line on.
core::arch::global_asm!(
    ".nodelay",
    ".section .text.kernel_jump,\"ax\",@progbits",
    ".global kernel_jump",
    ".type kernel_jump,@function",
    "kernel_jump:",
    "l.movhi r5,{start}",
    "l.movhi r6,{end}",
    "l.addi r8,r0,255",
    "1: l.mtspr r0,r8,0x181c",
    "l.mtspr r0,r5,0x180c",
    "l.mtspr r0,r8,0x181c",
    "l.mtspr r0,r5,0x1814",
    "l.addi r5,r5,4096",
    "l.sfne r5,r6",
    "l.bf 1b",
    "l.nop",
    "l.mfspr r7,r0,0x1800",
    "l.andi r7,r7,0xfffe",
    "l.mtspr r0,r7,0x1800",
    "l.mfspr r7,r0,0x2000",
    "l.andi r7,r7,0xfffe",
    "l.mtspr r0,r7,0x2000",
    "l.ori r1,r3,0",
    "l.jr r4",
    "l.nop",
    ".size kernel_jump,.-kernel_jump",
    ".text",
    start = const 0x0200,
    end = const RAM_END >> 16,
);

unsafe extern "C" {
    /// Exists nowhere: the kernel does not link if the compiler left a way to panic in it.
    fn the_kernel_must_not_panic() -> !;
}
#[panic_handler]
fn panic(_: &core::panic::PanicInfo) -> ! {
    unsafe { the_kernel_must_not_panic() }
}
