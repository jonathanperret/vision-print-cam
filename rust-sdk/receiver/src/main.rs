//! Takes a program from the computer over the debug link and starts it. It does what the BootROM's USB loader does, but as a vendor device, which
//! macOS leaves alone: nothing on the computer has to run as root. `cargo vpc launch` sends it (../../tools/usb/src/receiver.rs, README.md).
//!
//! The debug link writes the program's pieces to memory and reads them back; besides that, two requests:
//! - CLEAR (48): zeros from `address`, `length` words of 1 KB;
//! - START (49): ends this program and enters the one at `address`.
//!
//! It restarts the camera if no program was started within [`PATIENCE`].
#![feature(asm_experimental_arch)]
#![no_std]
#![no_main]

use jt5295::{clock, end, global::Global, println, rt, service, spr, time, usb, watchdog};

const CLEAR: u8 = 48;
const START: u8 = 49;
const PATIENCE: u32 = 60_000;
/// Where this program is, its variables and its stack (receiver.ld).
const OURS: core::ops::Range<u32> = 0x023e_9000..0x0240_0000;
const RAM: core::ops::Range<u32> = 0x0200_0000..OURS.start;

// As the launcher's kernel enters a program (../../launcher/kernel/src/lib.rs, kernel_jump): the data cache written back and dropped, both off.
// No memory is used from the first line on.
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
    "l.mfspr r11, r0, 0x1800",
    "l.andi r11, r11, 0xfffe",
    "l.mtspr r0, r11, 0x1800",
    "l.mfspr r11, r0, 0x2000",
    "l.andi r11, r11, 0xfffe",
    "l.mtspr r0, r11, 0x2000",
    "l.ori r1, r3, 0",
    "l.ori r7, r0, 0",
    "l.ori r8, r0, 0",
    "l.jr r4",
    "l.nop",
);
unsafe extern "C" {
    fn enter(stack: u32, entry: u32) -> !;
}

/// The program to start, and when that was asked.
static ASKED: Global<Option<(u32, u32)>> = Global::new(None);

fn asked(operation: u8, address: u32, length: u32, _: &mut [u8]) -> Option<usize> {
    let end = address.checked_add(length * 1024)?;
    match operation {
        CLEAR if address % 4 == 0 && RAM.contains(&address) && end <= OURS.start => {
            for at in (address..end).step_by(4) {
                // SAFETY: in the RAM, and not ours.
                unsafe { core::ptr::without_provenance_mut::<u32>(at as usize).write_volatile(0) }
            }
            Some(0)
        }
        START if length == 0 && address % 4 == 0 && RAM.contains(&address) => {
            ASKED.set(Some((address, time::ticks())));
            Some(0)
        }
        _ => None,
    }
}

fn start(entry: u32) -> ! {
    println!("receiver: starting {entry:08x}");
    end::stop();
    // off the bus long enough for the computer to see it go
    spr::clear(0xa004, 0x40);
    let from = time::ticks();
    while time::ticks().wrapping_sub(from) < time::ms(100) {
        watchdog::poll();
    }
    // as the way to the BootROM's loader leaves them (jt5295's end.rs)
    spr::clear(0x18, 6);
    spr::clear(0x4800, 0x8000);
    spr::clear(0x9840, 0xc_0005);
    if !clock::restore() {
        watchdog::reset();
    }
    watchdog::stop();
    unsafe { enter(rt::loader_stack(), entry) }
}

#[unsafe(no_mangle)]
extern "C" fn main() -> i32 {
    usb::debug::on_other(asked);
    usb::start();
    println!("receiver: ready");
    let patience = time::Deadline::after_ms(PATIENCE);
    loop {
        service::main();
        if let Some((entry, when)) = ASKED.get() {
            // the answer goes first
            if time::ticks().wrapping_sub(when) > time::ms(100) {
                start(entry);
            }
        } else if patience.passed() {
            println!("receiver: nothing came");
            end::reboot();
        }
    }
}

#[panic_handler]
fn panic(info: &core::panic::PanicInfo) -> ! {
    println!("receiver: {info}");
    watchdog::reset()
}
