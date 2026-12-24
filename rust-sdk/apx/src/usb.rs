//! What [`crate::usbdisk`] and [`crate::webcam`] share: the SDK's USB modes (appotech-sdk `usb.h`, TinyUSB), whether a computer
//! is there, and the mass-storage callbacks (in Rust instead of the SDK's `msc_disk.c`, so that an eject is seen and no RAM disk
//! appears).
//!
//! **The debug link** (`tools/apxd.py`, `tools/ramlaunch.py`) is a mode of its own. It is gone while the camera is a disk or a
//! webcam, and comes back when that ends (`stop`, or dropping the value). The log is a ring buffer: what was printed meanwhile can
//! be read then. A program that hangs in a USB mode can only be left by power.
//!
//! USB ids, the SDK's own (vendor 1908 is the one the stock firmware uses): debug 1908:3319, disk 1908:3318, webcam 1908:3317.
//!
//! Nothing is transferred unless the program polls (there is no USB DMA and no interrupt), and the printer's jobs do not poll: no
//! USB transfer runs while the print head's supply is on.
use crate::time::Instant;
use core::sync::atomic::{AtomicBool, AtomicU32, Ordering::Relaxed};

pub(crate) const MODE_DEBUG: u32 = 0;
#[cfg(feature = "usbdisk")]
pub(crate) const MODE_DISK: u32 = 1;
#[cfg(feature = "webcam")]
pub(crate) const MODE_WEBCAM: u32 = 2;

unsafe extern "C" {
    fn apx_usb_set_mode(mode: u32) -> i32;
    fn apx_usb_mode() -> u32;
    fn apx_usb_configured() -> i32;
    fn apx_usb_suspended() -> i32;
    fn tud_msc_set_sense(lun: u8, key: u8, code: u8, qualifier: u8) -> bool;
}

/// Changes what the camera is on USB (it leaves the bus for 0.4 s and comes back as another device).
pub(crate) fn set_mode(mode: u32) -> bool {
    unsafe { apx_usb_set_mode(mode) == 0 }
}
pub(crate) fn busy() -> bool {
    unsafe { apx_usb_mode() != MODE_DEBUG }
}

/// The cable, as far as the USB core tells: a computer that sleeps looks like one unplugged.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Link {
    Waiting,
    Up,
    Lost,
}

pub(crate) struct Watch {
    seen: bool,
    down_since: Option<Instant>,
}

impl Watch {
    pub(crate) const fn new() -> Watch {
        Watch { seen: false, down_since: None }
    }
    pub(crate) fn link(&mut self) -> Link {
        if unsafe { apx_usb_configured() != 0 && apx_usb_suspended() == 0 } {
            (self.seen, self.down_since) = (true, None);
            Link::Up
        } else if !self.seen {
            Link::Waiting
        } else if self.down_since.get_or_insert_with(Instant::now).ms_since() < 1000 {
            Link::Up
        } else {
            Link::Lost
        }
    }
}

/// The medium of the mass-storage function: 0 blocks means none (always so in webcam mode).
pub(crate) static BLOCKS: AtomicU32 = AtomicU32::new(0);
pub(crate) static EJECTED: AtomicBool = AtomicBool::new(false);
pub(crate) static WRITABLE: AtomicBool = AtomicBool::new(false);
pub(crate) static READ: AtomicU32 = AtomicU32::new(0);
pub(crate) static WRITTEN: AtomicU32 = AtomicU32::new(0);
pub(crate) static ERRORS: AtomicU32 = AtomicU32::new(0);
/// The disk is [`crate::livedisk`]'s: read only, its reads done by the main loop.
#[cfg(feature = "livedisk")]
pub(crate) static LIVE: AtomicBool = AtomicBool::new(false);
fn live() -> bool {
    #[cfg(feature = "livedisk")]
    return LIVE.load(Relaxed);
    #[cfg(not(feature = "livedisk"))]
    false
}

const NOT_READY: u8 = 2;
const MEDIUM_ERROR: u8 = 3;
const ILLEGAL_REQUEST: u8 = 5;
#[cfg(feature = "livedisk")]
const UNIT_ATTENTION: u8 = 6;
const DATA_PROTECT: u8 = 7;

fn sense(lun: u8, key: u8, code: u8) {
    unsafe { tud_msc_set_sense(lun, key, code, 0) };
}
#[cfg(feature = "livedisk")]
pub(crate) fn no_medium(lun: u8) {
    sense(lun, NOT_READY, 0x3a);
}
#[cfg(feature = "livedisk")]
pub(crate) fn read_failed(lun: u8) {
    sense(lun, MEDIUM_ERROR, 0x11);
}
#[cfg(feature = "livedisk")]
pub(crate) fn changed(lun: u8) {
    sense(lun, UNIT_ATTENTION, 0x28); // medium may have changed
}
fn medium(lun: u8) -> bool {
    let there = BLOCKS.load(Relaxed) != 0 && !EJECTED.load(Relaxed);
    if !there {
        sense(lun, NOT_READY, 0x3a); // medium not present
    }
    there
}

#[cfg(feature = "usbdisk")]
mod sd {
    unsafe extern "C" {
        pub fn apx_sd_read(sector: u32, buffer: *mut u8, count: u32) -> i32;
        pub fn apx_sd_write(sector: u32, buffer: *const u8, count: u32) -> i32;
        pub fn apx_sd_sync() -> i32;
    }
}
fn sync() {
    #[cfg(feature = "usbdisk")]
    if BLOCKS.load(Relaxed) != 0 && unsafe { sd::apx_sd_sync() } != 0 {
        ERRORS.store(ERRORS.load(Relaxed) + 1, Relaxed);
    }
}

#[unsafe(no_mangle)]
extern "C" fn apx_usb_msc_enter() {
    EJECTED.store(false, Relaxed);
}

#[unsafe(no_mangle)]
unsafe extern "C" fn tud_msc_inquiry_cb(_lun: u8, vendor: *mut [u8; 8], product: *mut [u8; 16], revision: *mut [u8; 4]) {
    unsafe {
        *vendor = *b"AppoTech";
        *product = *b"Camera card     ";
        *revision = *b"1.00";
    }
}

#[unsafe(no_mangle)]
extern "C" fn tud_msc_test_unit_ready_cb(lun: u8) -> bool {
    #[cfg(feature = "livedisk")]
    if live() {
        // (first: a card taken out answers for itself, and notes that the computer has heard)
        return if crate::livedisk::away() { crate::livedisk::unit_ready(lun) } else { medium(lun) && crate::livedisk::unit_ready(lun) };
    }
    medium(lun)
}

/// A read command is over: the next one waits for a recording by itself.
#[cfg(feature = "livedisk")]
#[unsafe(no_mangle)]
extern "C" fn tud_msc_read10_complete_cb(_lun: u8) {
    crate::livedisk::command_done();
}

/// The live disk refuses to be locked in. macOS then asks every second whether the medium is still the same, and only then does it
/// hear of a change (Apple's IOSCSIBlockCommandsDevice.cpp, PollForMediaRemoval).
#[cfg(feature = "livedisk")]
#[unsafe(no_mangle)]
extern "C" fn tud_msc_prevent_allow_medium_removal_cb(lun: u8, prevent: u8, _control: u8) -> bool {
    if live() && prevent & 1 != 0 {
        sense(lun, ILLEGAL_REQUEST, 0x24);
        return false;
    }
    true
}

#[unsafe(no_mangle)]
unsafe extern "C" fn tud_msc_capacity_cb(_lun: u8, blocks: *mut u32, size: *mut u16) {
    unsafe {
        *blocks = if EJECTED.load(Relaxed) { 0 } else { BLOCKS.load(Relaxed) };
        *size = 512;
    }
}

#[unsafe(no_mangle)]
extern "C" fn tud_msc_is_writable_cb(_lun: u8) -> bool {
    !live() && WRITABLE.load(Relaxed)
}

/// Eject (START STOP UNIT with the load/eject bit).
#[unsafe(no_mangle)]
extern "C" fn tud_msc_start_stop_cb(_lun: u8, _power: u8, start: bool, load_eject: bool) -> bool {
    if load_eject && !start {
        if !live() {
            sync();
        }
        EJECTED.store(true, Relaxed);
    }
    true
}

/// The blocks a command covers, if they are whole blocks on the card (TinyUSB hands them over one 512-byte block at a time).
fn range(lba: u32, offset: u32, bytes: u32) -> Option<u32> {
    let blocks = bytes / 512;
    (offset == 0 && bytes % 512 == 0 && lba.checked_add(blocks)? <= BLOCKS.load(Relaxed)).then_some(blocks)
}

#[unsafe(no_mangle)]
unsafe extern "C" fn tud_msc_read10_cb(lun: u8, lba: u32, offset: u32, buffer: *mut u8, bytes: u32) -> i32 {
    if !medium(lun) {
        return -1;
    }
    let Some(_blocks) = range(lba, offset, bytes) else {
        sense(lun, ILLEGAL_REQUEST, 0x21);
        return -1;
    };
    #[cfg(feature = "livedisk")]
    if live() {
        crate::livedisk::read(lba, buffer);
        return -2; // later (TUD_MSC_RET_ASYNC)
    }
    #[cfg(feature = "usbdisk")]
    if unsafe { sd::apx_sd_read(lba, buffer, _blocks) } == 0 {
        READ.store(READ.load(Relaxed).wrapping_add(_blocks), Relaxed);
        return bytes as i32;
    }
    let _ = buffer;
    ERRORS.store(ERRORS.load(Relaxed) + 1, Relaxed);
    sense(lun, MEDIUM_ERROR, 0x11);
    -1
}

#[unsafe(no_mangle)]
unsafe extern "C" fn tud_msc_write10_cb(lun: u8, lba: u32, offset: u32, buffer: *mut u8, bytes: u32) -> i32 {
    if !medium(lun) {
        return -1;
    }
    if live() || !WRITABLE.load(Relaxed) {
        sense(lun, DATA_PROTECT, 0x27);
        return -1;
    }
    let Some(_blocks) = range(lba, offset, bytes) else {
        sense(lun, ILLEGAL_REQUEST, 0x21);
        return -1;
    };
    #[cfg(feature = "usbdisk")]
    if unsafe { sd::apx_sd_write(lba, buffer, _blocks) } == 0 {
        WRITTEN.store(WRITTEN.load(Relaxed).wrapping_add(_blocks), Relaxed);
        return bytes as i32;
    }
    let _ = buffer;
    ERRORS.store(ERRORS.load(Relaxed) + 1, Relaxed);
    sense(lun, MEDIUM_ERROR, 0x0c);
    -1
}

/// A write command is over: have the card finish programming before the computer counts on it.
#[unsafe(no_mangle)]
extern "C" fn tud_msc_write10_complete_cb(_lun: u8) {
    if !live() {
        sync();
    }
}

#[unsafe(no_mangle)]
extern "C" fn tud_msc_scsi_cb(lun: u8, command: *const u8, _buffer: *mut u8, _size: u16) -> i32 {
    if unsafe { *command } == 0x35 {
        if !live() {
            sync(); // SYNCHRONIZE CACHE (10)
        }
        return 0;
    }
    #[cfg(feature = "usblink")]
    if unsafe { *command } == 0xda {
        crate::usblink::request_bootrom(); // the stock firmware's way to the loader
        return 0;
    }
    sense(lun, ILLEGAL_REQUEST, 0x20);
    -1
}
