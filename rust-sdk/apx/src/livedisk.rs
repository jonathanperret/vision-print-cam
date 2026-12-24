//! The memory card as a **read-only** disk of the computer all the time the cable is in, while the program goes on using the card: the
//! program stays the only writer, so neither side can spoil the other's picture of the file system.
//!
//! ```ignore
//! livedisk::start();
//! loop {
//!     apx::service();
//!     livedisk::serve(livedisk::TURN, busy);   // moves the disk's data: call it all the time
//!     // ... anything, the card included
//! }
//! ```
//! - The USB callbacks never touch the card. A read is only noted; [`serve`] does it, from the program's main loop, so that it can never
//!   fall inside one of the program's card commands. While the program writes, the computer waits.
//! - [`Notice`] says when the computer is told that the medium has changed, which makes it mount the volume again and see new files.
//! - [`answer`] keeps the computer's questions answered where [`crate::service`] must not be called (between a print's lines).
//! - The debug link is not there: [`crate::usblink`] takes its place.
//! - [`stop`] before anything else takes USB (`apx::usbdisk`, `apx::exit`).
//!
//! The Makefile as for [`crate::usbdisk`], and TinyUSB's `usbd.c` without `-flto` too.
use crate::{println, sys, usb};
use core::cell::UnsafeCell;
use core::sync::atomic::{AtomicBool, AtomicU32, Ordering::Relaxed};

pub use crate::usblink::hold;

/// When the computer is told that the card has changed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Notice {
    /// Never: it sees new files when the cable is plugged in again.
    Never,
    /// After each file the program writes, renames or removes.
    EachFile,
    /// Once nothing has changed for [`QUIET_SECONDS`] and the program is not busy.
    WhenQuiet,
}
pub const QUIET_SECONDS: u32 = 5;
/// A turn of [`serve`] that leaves a live picture alone: 5 ms.
pub const TURN: u32 = 32768 / 200;

static NOTICE: AtomicU32 = AtomicU32::new(0);
/// The computer is to hear of a change at its next question.
static CHANGED: AtomicBool = AtomicBool::new(false);
static SEEN: AtomicU32 = AtomicU32::new(0);
static DIRTY: AtomicBool = AtomicBool::new(false);
static CHANGED_AT: AtomicU32 = AtomicU32::new(0);

/// A read the computer waits for: its number (0: none), the block, and where TinyUSB wants it.
static PENDING: AtomicU32 = AtomicU32::new(0);
static NUMBER: AtomicU32 = AtomicU32::new(0);
static BLOCK: AtomicU32 = AtomicU32::new(0);
static INTO: AtomicU32 = AtomicU32::new(0);
static ASKED_AT: AtomicU32 = AtomicU32::new(0);
static REPORTED: AtomicU32 = AtomicU32::new(0);
static REPORTED_AT: AtomicU32 = AtomicU32::new(0);

#[repr(C, align(32))]
struct Stage(UnsafeCell<[u8; 512]>);
// SAFETY: one core, no interrupts; only `serve` touches it.
unsafe impl Sync for Stage {}
static STAGE: Stage = Stage(UnsafeCell::new([0; 512]));

unsafe extern "C" {
    fn apx_sd_read(sector: u32, buffer: *mut u8, count: u32) -> i32;
    fn tud_msc_async_io_done(bytes: i32, in_interrupt: bool) -> bool;
    fn dcd_int_handler(rhport: u8);
    fn tud_task_event_ready() -> bool;
    fn tud_task_ext(timeout_ms: u32, in_interrupt: bool) -> bool;
}

fn ticks() -> u32 {
    unsafe { sys::apx_ticks() }
}

pub fn running() -> bool {
    usb::LIVE.load(Relaxed)
}

/// Makes the camera a disk, empty until [`serve`] finds the card ready. False if it could not.
pub fn start() -> bool {
    usb::BLOCKS.store(0, Relaxed);
    usb::WRITABLE.store(false, Relaxed);
    for counter in [&usb::READ, &usb::WRITTEN, &usb::ERRORS] {
        counter.store(0, Relaxed);
    }
    forget();
    SEEN.store(crate::card::changes(), Relaxed);
    REPORTED.store(0, Relaxed);
    usb::LIVE.store(true, Relaxed);
    if usb::busy() || !usb::set_mode(usb::MODE_DISK) {
        usb::LIVE.store(false, Relaxed);
        return false;
    }
    println!("apx: live disk: on, read only");
    true
}

/// Takes the disk away: the computer sees the camera leave, and the bulk debug link is back.
pub fn stop() {
    if !running() {
        return;
    }
    abandon();
    usb::set_mode(usb::MODE_DEBUG);
    usb::LIVE.store(false, Relaxed);
    println!("apx: live disk: off, {} blocks read, {} errors", usb::READ.load(Relaxed), usb::ERRORS.load(Relaxed));
}

fn forget() {
    PENDING.store(0, Relaxed);
    CHANGED.store(false, Relaxed);
    DIRTY.store(false, Relaxed);
}

/// No more card from here on: a read that waits is refused.
pub(crate) fn abandon() {
    usb::BLOCKS.store(0, Relaxed);
    if running() && PENDING.load(Relaxed) != 0 {
        PENDING.store(0, Relaxed);
        usb::no_medium(0);
        unsafe { tud_msc_async_io_done(-1, false) };
    }
}

/// The computer is to read everything afresh, whatever the [`Notice`]: the card has been formatted.
pub fn reload() {
    if running() {
        CHANGED.store(true, Relaxed);
    }
}

pub fn set_notice(n: Notice) {
    NOTICE.store(n as u32, Relaxed);
    println!("apx: live disk: notice {n:?}");
}
pub fn notice() -> Notice {
    match NOTICE.load(Relaxed) {
        1 => Notice::EachFile,
        2 => Notice::WhenQuiet,
        _ => Notice::Never,
    }
}

// ---- called by the USB callbacks (usb.rs): no card here

pub(crate) fn read(block: u32, into: *mut u8) {
    let number = NUMBER.load(Relaxed).wrapping_add(1).max(1);
    NUMBER.store(number, Relaxed);
    BLOCK.store(block, Relaxed);
    INTO.store(into as usize as u32, Relaxed);
    ASKED_AT.store(ticks(), Relaxed);
    PENDING.store(number, Relaxed);
}
/// TEST UNIT READY with a card there: true, or the one refusal that says the medium changed.
pub(crate) fn unit_ready(lun: u8) -> bool {
    if CHANGED.load(Relaxed) {
        CHANGED.store(false, Relaxed);
        println!("apx: live disk: the computer is told the card changed");
        usb::changed(lun);
        return false;
    }
    true
}

// ---- the main loop

/// Whether the card is ready, and its size.
fn card_blocks() -> u32 {
    // SAFETY: the SDK returns the address of its own static structure.
    let info = unsafe { &*sys::card::apx_sd_get_info() };
    if info.initialized == 0 { 0 } else { u32::try_from(info.sectors).unwrap_or(0) }
}

fn give(number: u32, block: u32) {
    let stage = STAGE.0.get();
    let ok = card_blocks() != 0 && unsafe { apx_sd_read(block, stage.cast(), 1) } == 0;
    // the card driver serves USB while it works: the computer may have given this read up meanwhile
    if PENDING.load(Relaxed) != number {
        return;
    }
    PENDING.store(0, Relaxed);
    if ok {
        // SAFETY: TinyUSB's 512-byte buffer, which it leaves alone until told that the read is done.
        unsafe { core::ptr::copy_nonoverlapping(stage.cast::<u8>(), INTO.load(Relaxed) as usize as *mut u8, 512) };
        usb::READ.store(usb::READ.load(Relaxed).wrapping_add(1), Relaxed);
        unsafe { tud_msc_async_io_done(512, false) };
    } else {
        usb::ERRORS.store(usb::ERRORS.load(Relaxed) + 1, Relaxed);
        usb::read_failed(0);
        unsafe { tud_msc_async_io_done(-1, false) };
    }
}

/// Serves the disk: the computer's reads, for `most` ticks of 1/32768 s at the longest, and less if it stops asking. `busy` says that the
/// program still has files to write (a [`Notice::WhenQuiet`] waits, and so does a request to leave).
pub fn serve(most: u32, busy: bool) {
    if !running() {
        return;
    }
    hold(busy);
    if unsafe { sys::apx_usb_configured() == 0 || sys::apx_usb_suspended() != 0 } {
        forget();
        usb::EJECTED.store(false, Relaxed); // an eject lasts until the cable is out
        SEEN.store(crate::card::changes(), Relaxed);
    }
    let blocks = card_blocks();
    let before = usb::BLOCKS.load(Relaxed);
    if blocks != before {
        usb::BLOCKS.store(blocks, Relaxed);
        println!("apx: live disk: {blocks} blocks");
        // another card without a moment of none
        if before != 0 && blocks != 0 {
            CHANGED.store(true, Relaxed);
        }
    }

    let changes = crate::card::changes();
    if changes != SEEN.load(Relaxed) {
        SEEN.store(changes, Relaxed);
        CHANGED_AT.store(ticks(), Relaxed);
        DIRTY.store(true, Relaxed);
    }
    if DIRTY.load(Relaxed) {
        let due = match notice() {
            Notice::Never => false,
            Notice::EachFile => true,
            Notice::WhenQuiet => !busy && ticks().wrapping_sub(CHANGED_AT.load(Relaxed)) >= QUIET_SECONDS * 32768,
        };
        if due {
            CHANGED.store(true, Relaxed);
        }
        if due || notice() == Notice::Never {
            DIRTY.store(false, Relaxed);
        }
    }

    let from = ticks();
    loop {
        unsafe { sys::apx_usb_poll() };
        let number = PENDING.load(Relaxed);
        if number != 0 {
            give(number, BLOCK.load(Relaxed));
        }
        let now = ticks();
        // go on while the computer is in the middle of reading: its next request is milliseconds away
        if now.wrapping_sub(from) >= most || (PENDING.load(Relaxed) == 0 && now.wrapping_sub(ASKED_AT.load(Relaxed)) > 32768 / 300) {
            break;
        }
    }

    let read = usb::READ.load(Relaxed);
    let since = ticks().wrapping_sub(REPORTED_AT.load(Relaxed));
    if read != REPORTED.load(Relaxed) && since >= 5 * 32768 {
        println!("apx: live disk: {} blocks read in all, {} since the last line", read, read.wrapping_sub(REPORTED.load(Relaxed)));
        REPORTED.store(read, Relaxed);
        REPORTED_AT.store(ticks(), Relaxed);
    }
}

/// Only USB, no card: answers what the computer asks while [`crate::service`] must not be called. A read that is asked for waits for
/// [`serve`]. Takes some tens of microseconds.
pub fn answer() {
    if !running() {
        return;
    }
    for _ in 0..4 {
        unsafe {
            dcd_int_handler(0);
            if tud_task_event_ready() {
                tud_task_ext(0, false);
            }
        }
    }
}
