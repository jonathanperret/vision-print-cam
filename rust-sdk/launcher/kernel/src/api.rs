//! What the menu and the kernel exchange. Compiled into both.

/// Why something did not work.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u32)]
pub enum Error {
    /// No card, or it does not answer.
    NoCard = 1,
    /// The card stopped answering, or another one is in its place.
    Read = 2,
    /// No FAT16 or FAT32 file system.
    NoFilesystem = 3,
    NotFound = 4,
    /// The file system or the file contradicts itself, or a checksum is wrong.
    Damaged = 5,
    /// Not an ELF file for the camera.
    Format = 6,
    /// A program for another camera.
    OtherBoard = 7,
    /// Its data or variables would cover the kernel or its stack.
    KernelMemory = 8,
    /// An ELF file for the camera, but without the note `vpc` puts in (tools/vpc/src/program.rs).
    NotOurs = 9,
}

/// The longest name: 255 UTF-16 units, at most three bytes of UTF-8 each.
pub const NAME_MAX: usize = 765;

/// One file or folder. `cluster` and `size` are what opens it: a program is started from the entry that was listed.
#[derive(Clone)]
#[repr(C)]
pub struct Entry {
    pub cluster: u32,
    pub size: u32,
    pub folder: bool,
    pub short_len: u8,
    pub name_len: u16,
    /// The 8.3 name, as `NAME.EXT`.
    pub short: [u8; 12],
    /// The long name in UTF-8, or the 8.3 name if there is no valid long one.
    pub name: [u8; NAME_MAX],
}

impl Entry {
    pub const EMPTY: Entry = Entry { cluster: 0, size: 0, folder: false, short_len: 0, name_len: 0, short: [0; 12], name: [0; NAME_MAX] };
}

#[cfg(not(feature = "kernel"))]
use super::record::Message;

/// `kernel_check_more`: not finished.
pub const MORE: u32 = 100;

// The kernel's functions. Those that return a number return 0 or an [`Error`]. Only `kernel_start` never comes back.
#[cfg(not(feature = "kernel"))]
unsafe extern "C" {
    /// Starts the card and finds its file system. `idle` is called while waiting, in this function and all the others.
    pub fn kernel_mount(idle: extern "C" fn()) -> u32;
    /// Chooses the folder of the root folder that the two next functions look in.
    pub fn kernel_open_folder(name: *const u8, length: usize) -> u32;
    /// The next entry of that folder; `Error::NotFound` after the last one.
    pub fn kernel_next(entry: *mut Entry) -> u32;
    /// By its long or its short name.
    pub fn kernel_find(name: *const u8, length: usize, entry: *mut Entry) -> u32;
    /// The beginning of a file, `most` bytes at the most. `read` receives the number of bytes.
    pub fn kernel_read(cluster: u32, size: u32, to: *mut u8, most: usize, read: *mut usize) -> u32;
    /// Checks a program: its header here, then the whole file, `most` sectors at a time, until the answer is not `MORE`.
    pub fn kernel_check(cluster: u32, size: u32) -> u32;
    pub fn kernel_check_more(most: u32) -> u32;
    /// Stops the card's controller, until the next `kernel_mount`.
    pub fn kernel_card_off();
    /// After a return from a program: that program's file, once. `Error::NotFound` otherwise.
    pub fn kernel_returned(cluster: *mut u32, size: *mut u32) -> u32;
    /// Loads and starts the program last checked, which must have been found good. From the first instruction on, everything outside
    /// the kernel and the stack may be overwritten. `stack` is given to the program in r1. `home`: what comes after it (record.rs).
    /// `message`: on the stack; what the screen shows while that is loaded.
    pub fn kernel_start(stack: u32, home: u32, message: Option<&Message>) -> !;
    /// Whether that message is on the screen, for the program that `kernel_returned` has said yes to.
    pub fn kernel_shown() -> u32;
}
