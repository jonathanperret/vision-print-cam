//! The kernel's first bytes: what a program needs to go back to the launcher. The kernel fills them in when it starts a program, and that
//! program finds them there if it was not started otherwise. Compiled into the kernel and into the programs (../../../apx/src/exit.rs); the
//! C version is in the DOOM fork (firmware/port/launcher.c).

/// Where the kernel is (../kernel.ld). It is what stays in RAM while a program runs: this, its code and its constants, up to `end`.
pub const AT: u32 = 0x023f_9000;
/// The stack, just below: the program's while it runs, the kernel's before and after. No piece of a program may be there.
#[allow(dead_code)]
pub const STACK: u32 = 0x1_0000;
const MAGIC: u32 = u32::from_le_bytes(*b"BACK");
/// The kernel's memory with its variables.
const SIZE: u32 = 0x7000;

/// In launcher.elf it is all zero.
#[derive(Clone, Copy)]
#[repr(C)]
pub struct Record {
    pub magic: u32,
    /// Of everything from the next word to `end`.
    pub checksum: u32,
    pub end: u32,
    /// Where to go. The camera must be as a running program has it (144 MHz, caches on), with nothing else of its hardware in use.
    pub back: u32,
    /// For the kernel: the stack pointer given to the program, and the program's file.
    pub stack: u32,
    pub cluster: u32,
    pub size: u32,
    /// Where the camera goes when the program ends: 0, the launcher; [`HOME_CAMERA`] or [`HOME_FLASH`], the camera application.
    pub home: u32,
}

/// `APPS/camera.elf`, or the launcher if the card does not have it, or else a restart.
#[allow(dead_code)]
pub const HOME_CAMERA: u32 = 1;
/// The application in the flash: a restart, whatever the card holds. The kernel leaves the record as it is, which tells the application
/// where it comes from, if the RAM keeps it through the restart (not seen on the camera).
#[allow(dead_code)]
pub const HOME_FLASH: u32 = 2;

/// Any single word that changes changes it.
fn checksum(end: u32) -> u32 {
    let (mut sum, mut at) = (0u32, AT + 8);
    while at < end {
        sum = (sum.rotate_left(5) ^ unsafe { (at as *const u32).read_volatile() }).wrapping_mul(0x9e37_79b1);
        at += 4;
    }
    sum
}

#[allow(dead_code)]
impl Record {
    pub const EMPTY: Record = Record { magic: 0, checksum: 0, end: 0, back: 0, stack: 0, cluster: 0, size: 0, home: 0 };

    /// The kernel's side: `self` goes to its place. Nothing it covers may change afterwards.
    pub fn put(self) {
        let there = AT as *mut Record;
        unsafe {
            there.write_volatile(Record { magic: MAGIC, ..self });
            (&raw mut (*there).checksum).write_volatile(checksum(self.end));
        }
    }

    /// The program's side: whether the kernel started it and is still whole.
    pub fn find() -> Option<Record> {
        let r = unsafe { (AT as *const Record).read_volatile() };
        let whole = r.magic == MAGIC && r.end > AT && r.end <= AT + SIZE && r.end & 3 == 0 && r.checksum == checksum(r.end);
        whole.then_some(r)
    }
}
