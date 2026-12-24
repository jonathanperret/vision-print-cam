//! The launcher's kernel: the only part of it that reads the card, and the part that is still there while a program takes the place of
//! the rest. The menu lists, checks and starts programs with these functions, so it cannot show a file that is then read differently.
//!
//! Code, constants, variables and buffers are together at the top of the RAM, under the stack (../../launcher.ld). It is linked on its own
//! first (../../Makefile), which fails if it needs anything from outside, a panic included.
#![no_std]
#![feature(asm_experimental_arch)]

mod api;
mod app;
mod fat;
mod sd;
mod spr;

use api::{Entry, Error, MORE};
use app::{Program, RAM_END};
use core::ptr::addr_of_mut;
use fat::{File, Folder, Volume};
use sd::Card;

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
    found: Entry,
}
static mut KERNEL: Kernel = Kernel {
    card: Card::NONE,
    volume: Volume::EMPTY,
    folder: 0,
    list: Folder::EMPTY,
    program: Program::EMPTY,
    cluster: 0,
    size: 0,
    good: false,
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
}
fn kernel_start_address() -> u32 {
    &raw const __kernel_start as u32
}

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
    code(k.program.open(&mut k.volume, &mut k.card, cluster, size, kernel_start_address()))
}

#[unsafe(no_mangle)]
pub extern "C" fn kernel_check_more(most: u32) -> u32 {
    let k = kernel();
    match k.program.read(&mut k.volume, &mut k.card, most, None) {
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
pub extern "C" fn kernel_start(stack: u32) -> ! {
    let k = kernel();
    if !k.good {
        restart();
    }
    k.card.idle = None;
    // The USB pull-up goes off, so that the computer sees the program as something newly plugged in.
    spr::clear::<0xa004>(0x40);
    let mut unplugged = spr::Timer::start();

    // What the program does not find at zero, if it reserved it: the kernel and the stack.
    let kernel = kernel_start_address();
    for range in &k.program.ranges {
        let mut at = range.start;
        while at < range.end.min(kernel) {
            unsafe { (at as *mut u32).write(0) };
            at += 4;
        }
        spr::feed_watchdog();
        unplugged.ticks();
    }
    k.program.rewind(k.cluster, k.size);
    loop {
        match k.program.read(&mut k.volume, &mut k.card, 64, Some(0)) {
            Ok(true) => break,
            Ok(false) => {}
            Err(_) => restart(), // the menu is gone
        }
        unplugged.ticks();
    }
    while unplugged.ticks() < 3277 {
        spr::feed_watchdog();
    }

    // The state apx_app_launch (appotech-sdk/src/app_launch.c) left the chip in, which is about that of a start over USB.
    k.card.off();
    unsafe { apx_clock_apply_96() };
    spr::write::<0x880c>(0x5500); // the watchdog off
    unsafe { kernel_jump(stack, k.program.entry) }
}

/// The camera starts again, with the stock firmware: 0x02027f7c.
fn restart() -> ! {
    loop {
        spr::write::<0x880c>(0x39);
    }
}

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
