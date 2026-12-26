//! The launcher's kernel: the only part of it that reads the card, and the part that is still there while a program takes the place of
//! the rest. The menu lists, checks and starts programs with these functions, so it cannot show a file that is then read differently.
//!
//! Code, constants, variables and buffers are together at the top of the RAM, above the stack (../../launcher.ld). It is linked on its own
//! first (../../Makefile), which fails if it needs anything from outside, a panic included. The card's driver and the rest of the hardware are those of
//! ../../../jt5295, without its start: whatever is kept in variables starts from zero here.
//!
//! While a program runs, the kernel stays in RAM. The program ends by going to `kernel_return`, which loads again whoever started it: the
//! launcher, or the camera application, from the card (`home`) or from the flash (flash.rs). If its starter gave a message, the screen shows it meanwhile
//! (screen.rs).
#![no_std]
#![feature(asm_experimental_arch)]

mod api;
mod app;
mod elf;
mod fat;
mod flash;
mod record;
mod screen;

use api::{Entry, Error, MORE};
use app::Program;
use core::ffi::c_void;
use core::ptr::addr_of_mut;
use elf::RAM_END;
use fat::{Block, Disk, File, Folder, Volume};
use jt5295::{clock, pmic, sd, sd::Card, spr::fixed, time, watchdog};
use record::{Message, Record, SAYS};

/// Free memory once a program has ended, above what is loaded from the flash and below the stack. What is loaded from the card may lie over it.
///   +0x0000  the kernel's variables as the program left them: the message
///   +0x2000  the message's picture (screen.rs)
///   +0x6000  the flash's data (flash.rs)
const WORK: u32 = 0x0239_0000;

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
    /// The message is on the screen, and its light on.
    shown: bool,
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
    shown: false,
    found: Entry::EMPTY,
};
impl From<sd::Error> for Error {
    fn from(e: sd::Error) -> Error {
        if e == sd::Error::Range { Error::Damaged } else { Error::Read }
    }
}
impl Disk for Card {
    fn sectors(&self) -> u32 {
        Card::sectors(self)
    }
    fn read(&mut self, sector: u32, go_on: bool) -> Result<&Block, Error> {
        Ok(self.read_block(sector, go_on)?)
    }
}

/// What the menu wants done while the card is waited for; nothing once the menu is overwritten.
static mut IDLE: Option<extern "C" fn()> = None;
fn idle() {
    if let Some(idle) = unsafe { IDLE } {
        idle()
    }
}

/// One at a time: nothing here is called from an interrupt, nor from `idle`.
fn kernel() -> &'static mut Kernel {
    unsafe { &mut *addr_of_mut!(KERNEL) }
}

unsafe extern "C" {
    /// The kernel's first byte (../../launcher.ld): the only name that comes from outside.
    static __kernel_start: u8;
    fn kernel_jump(stack: u32, entry: u32, r7: u32, r8: u32) -> !;
    fn kernel_return() -> !;
    /// The end of the code and constants (../kernel.ld).
    static __kernel_fixed_end: u8;
    /// The loader (../kernel.ld).
    static __loader_start: u8;
    static __loader_end: u8;
    /// The variables, a message in their place while a program runs.
    static mut __kernel_variables: u8;
}
fn kernel_start_address() -> u32 {
    &raw const __kernel_start as u32
}

/// At the kernel's first byte.
#[unsafe(link_section = ".record")]
static mut RECORD: Record = Record::EMPTY;

fn loader_sum() -> u32 {
    record::sum(&raw const __loader_start as u32, &raw const __loader_end as u32)
}

fn code(result: Result<(), Error>) -> u32 {
    match result {
        Ok(()) => 0,
        Err(e) => e as u32,
    }
}

#[unsafe(no_mangle)]
pub extern "C" fn kernel_mount(meanwhile: extern "C" fn()) -> u32 {
    let k = kernel();
    k.good = false;
    unsafe { IDLE = Some(meanwhile) };
    k.card.serve = Some(idle);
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
    while *read < wanted {
        let block = match file.next(&mut k.volume, &mut k.card) {
            Ok(block) => block,
            Err(e) => return e as u32,
        };
        let count = (wanted - *read).min(512);
        unsafe { core::ptr::copy_nonoverlapping(block.as_ptr() as *const u8, to.add(*read), count) };
        *read += count;
    }
    0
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
    kernel().card.stop();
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

/// Whether the message of the last start is on the screen: only after `kernel_returned` has said yes.
#[unsafe(no_mangle)]
pub extern "C" fn kernel_shown() -> u32 {
    kernel().shown as u32
}

#[unsafe(no_mangle)]
pub extern "C" fn kernel_start(stack: u32, home: u32, message: Option<&Message>) -> ! {
    let k = kernel();
    if !k.good {
        restart();
    }
    unsafe { IDLE = None };
    // whoever called may have stopped a driver of its own for the card meanwhile: the camera application does
    if k.card.start().is_err() {
        restart()
    }
    let unplugged = unplug();
    if load(k, k.cluster, k.size).is_err() {
        restart() // the menu is gone
    }
    let (entry, cluster, size) = (k.program.header.entry, k.cluster, k.size);
    leave(k, unplugged);
    // From here on the variables are of no use. (The message is on the caller's stack, which nothing was loaded over.)
    let end = match message {
        Some(message) => unsafe {
            let there = &raw mut __kernel_variables as *mut Message;
            memcpy(there as *mut c_void, message as *const Message as *const c_void, size_of::<Message>());
            let words = there.add(1) as *mut u32;
            words.write_volatile(loader_sum());
            words.add(1).write_volatile(SAYS);
            words.add(2) as u32
        },
        None => &raw const __kernel_fixed_end as u32,
    };
    Record { end, back: kernel_return as *const () as u32, stack, cluster, size, home, ..Record::EMPTY }.put();
    unsafe { kernel_jump(stack, entry, 0, 0) }
}

/// The end of a program: loads the menu (or the camera application) below the kernel and starts it. `kernel_return` has cleared the kernel's variables.
#[unsafe(no_mangle)]
extern "C" fn kernel_returned_to() -> ! {
    let record = unsafe { addr_of_mut!(RECORD).read_volatile() };
    let k = kernel();
    watchdog::poll();
    let unplugged = unplug();
    let fixed_end = &raw const __kernel_fixed_end as u32;
    let message = WORK as *const Message;
    // A program made before the loader had its place has put its stack there: then as without a message.
    let loader = record.end > fixed_end && unsafe { (message.add(1) as *const u32).read_volatile() } == loader_sum();
    if loader {
        k.shown = screen::show(unsafe { &*message });
    }
    if record.home == record::HOME_FLASH {
        // without the message, whose place is taken
        Record { end: fixed_end, ..record }.put();
        if !loader || flash::load(&mut k.program).is_err() {
            restart();
        }
        (k.cluster, k.size, k.returned) = (record.cluster, record.size, true);
        leave(k, unplugged);
        // as the starter does: `SPIB`, and the PMIC's control word, which says whether the clock's alarm has come;
        // without the bits from 20 on, where the starter says that its face is on the screen (jt5295, rt.rs)
        unsafe { kernel_jump(record.stack, k.program.header.entry, 0x5350_4942, fixed::read::<0x88e0>() & 0xf_ffff) }
    }
    // As in the file, which it is about to be compared with.
    unsafe { addr_of_mut!(RECORD).write_volatile(Record::EMPTY) };
    if home(k, record.home).is_err() {
        put_away(k);
        if record.home == record::HOME_CAMERA {
            restart();
        }
        match pmic::read(0x54) {
            Some(supplies) => pmic::cut(supplies),
            None => loop {},
        }
    }
    (k.cluster, k.size, k.returned) = (record.cluster, record.size, true);
    leave(k, unplugged);
    unsafe { kernel_jump(record.stack, k.program.header.entry, 0, 0) }
}

/// Loads what comes after a program.
fn home(k: &mut Kernel, which: u32) -> Result<(), Error> {
    k.card.start()?;
    k.volume.mount(&mut k.card)?;
    if which == record::HOME_CAMERA && from_apps(k, b"camera.elf", false).is_ok() {
        return Ok(());
    }
    from_apps(k, b"launcher.elf", true)
}

/// Loads `APPS/name`. The `launcher` has this kernel as one of its pieces; anything else is a program like the others.
fn from_apps(k: &mut Kernel, name: &[u8], launcher: bool) -> Result<(), Error> {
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
    while !k.program.read(&mut k.volume, &mut k.card, 64, 0, false)? {}
    load(k, cluster, size)
}

/// The USB pull-up goes off, so that the computer sees what is started as something newly plugged in. Returns when.
fn unplug() -> u32 {
    fixed::clear::<0xa004>(0x40);
    time::ticks()
}

/// Puts the program last checked in its place. (Reading the card keeps the time and feeds the watchdog.)
fn load(k: &mut Kernel, cluster: u32, size: u32) -> Result<(), Error> {
    k.program.clear(0, || {
        watchdog::poll();
        time::ticks();
    });
    k.program.rewind(cluster, size);
    while !k.program.read(&mut k.volume, &mut k.card, 64, 0, true)? {}
    Ok(())
}

/// The card, the clock and the watchdog as a start over USB has them.
fn put_away(k: &mut Kernel) {
    k.card.stop();
    clock::restore();
    watchdog::stop();
}

/// The last things before what was loaded is entered, 100 ms after the USB was unplugged.
fn leave(k: &mut Kernel, unplugged: u32) {
    while time::ticks().wrapping_sub(unplugged) < const { time::ms(100) } {
        watchdog::poll();
    }
    put_away(k);
}

/// The camera starts again, with what its flash holds: 0x02027f7c.
fn restart() -> ! {
    watchdog::reset()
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
    // the message, if there is one, first goes to free memory
    "l.movhi r5,{work}",
    "1: l.lwz r6,0(r3)",
    "l.sw 0(r5),r6",
    "l.sw 0(r3),r0",
    "l.addi r5,r5,4",
    "l.addi r3,r3,4",
    "l.sfne r3,r4",
    "l.bf 1b",
    "l.nop",
    "l.j kernel_returned_to",
    "l.nop",
    ".size kernel_return,.-kernel_return",
    ".text",
    work = const WORK >> 16,
);

// Writes the data cache back and empties it, 4 KB at a time, puts both caches off, and goes. No memory is used from the first line on.
core::arch::global_asm!(
    ".nodelay",
    ".section .text.kernel_jump,\"ax\",@progbits",
    ".global kernel_jump",
    ".type kernel_jump,@function",
    "kernel_jump:",
    "l.movhi r11,{start}",
    "l.movhi r13,{end}",
    "l.addi r15,r0,255",
    "1: l.mtspr r0,r15,0x181c",
    "l.mtspr r0,r11,0x180c",
    "l.mtspr r0,r15,0x181c",
    "l.mtspr r0,r11,0x1814",
    "l.addi r11,r11,4096",
    "l.sfne r11,r13",
    "l.bf 1b",
    "l.nop",
    "l.mfspr r11,r0,0x1800",
    "l.andi r11,r11,0xfffe",
    "l.mtspr r0,r11,0x1800",
    "l.mfspr r11,r0,0x2000",
    "l.andi r11,r11,0xfffe",
    "l.mtspr r0,r11,0x2000",
    "l.ori r7,r5,0",
    "l.ori r8,r6,0",
    "l.ori r1,r3,0",
    "l.jr r4",
    "l.nop",
    ".size kernel_jump,.-kernel_jump",
    ".text",
    start = const 0x0200,
    end = const RAM_END >> 16,
);

/// The compiler's own is 500 bytes longer, for speed that nothing here needs.
#[unsafe(no_mangle)]
unsafe extern "C" fn memcpy(start: *mut c_void, from: *const c_void, length: usize) -> *mut c_void {
    let (to, from, mut at) = (start as *mut u8, from as *const u8, 0);
    unsafe {
        while at < length {
            if (to as usize | from as usize | length) & 3 == 0 {
                (to.add(at) as *mut u32).write_volatile((from.add(at) as *const u32).read_volatile());
                at += 4;
            } else {
                to.add(at).write_volatile(from.add(at).read_volatile());
                at += 1;
            }
        }
    }
    start
}

unsafe extern "C" {
    /// Exists nowhere: the kernel does not link if the compiler left a way to panic in it.
    fn the_kernel_must_not_panic() -> !;
}
#[panic_handler]
fn panic(_: &core::panic::PanicInfo) -> ! {
    unsafe { the_kernel_must_not_panic() }
}
