//! The memory card as a **read-only** disk of the computer all the time the cable is in, while the program goes on using the card: the
//! program stays the only writer, so neither side can spoil the other's picture of the file system.
//!
//! ```ignore
//! livedisk::start();
//! loop {
//!     apx::service();
//!     livedisk::serve(livedisk::TURN, busy, on_menu);   // moves the disk's data: call it all the time
//!     // ... anything, the card included
//! }
//! ```
//! - The USB callbacks never touch the card. A read is only noted; [`serve`] does it, from the program's main loop, so that it can never
//!   fall inside one of the program's card commands. While the program writes, the computer waits.
//! - A computer keeps what it has read, so new files show only when it reads the card afresh. When [`serve`] is told that this is a
//!   good moment (`menu`, and not `busy`) and files were written, removed or renamed since the computer last read
//!   the card ([`crate::card::unnoticed`] ones apart), the card is **taken out** for it, once: it is told that there is no medium, and
//!   [`ABSENT_MS`] after it has heard so (macOS asks every second) the card is back. That goes on wherever the program is by then.
//! - While the program records ([`hold_reads`]), the computer's reads wait: reading the card then would cost pictures. It gives up
//!   on a command after 30 s, so one that has waited [`HOLD_MS`] is served whole, recording or not, and the next one waits again.
//! - [`answer`] keeps the computer's questions answered where [`crate::service`] must not be called (between a print's lines).
//! - The debug link is not there: [`crate::usblink`] takes its place.
//! - [`stop`] before anything else takes USB (`apx::usbdisk`, `apx::exit`).
//!
//! The Makefile as for [`crate::usbdisk`], and TinyUSB's `usbd.c` without `-flto` too.
use crate::{println, sys, usb};
use core::cell::UnsafeCell;
use core::sync::atomic::{AtomicBool, AtomicU32, Ordering::Relaxed};

pub use crate::usblink::hold;

/// How long the card stays away from a computer that has heard it is gone, for it to put the volume away.
pub const ABSENT_MS: u32 = 3000;
/// And from one that does not ask, at the longest.
const UNHEARD_MS: u32 = 10_000;
/// The longest a command of the computer waits for a recording.
pub const HOLD_MS: u32 = 20_000;
/// A turn of [`serve`] that leaves a live picture alone: 5 ms.
pub const TURN: u32 = 32768 / 200;

/// The card's count of changes ([`crate::card::changes`]) when the computer began to read it.
static SEEN: AtomicU32 = AtomicU32::new(0);
/// The card as taken out: not, taken and the computer not told yet, or the computer told.
const THERE: u32 = 0;
const TAKEN: u32 = 1;
const HEARD: u32 = 2;
static AWAY: AtomicU32 = AtomicU32::new(THERE);
/// When it was taken, then when the computer heard of it.
static SINCE: AtomicU32 = AtomicU32::new(0);
/// The card has been given back, and the computer has not asked since.
static RETURNED: AtomicBool = AtomicBool::new(false);
/// Another card without a moment of none: told at the next question.
static CHANGED: AtomicBool = AtomicBool::new(false);
/// A read the computer waits for: its number (0: none), the block, and where TinyUSB wants it.
static PENDING: AtomicU32 = AtomicU32::new(0);
static NUMBER: AtomicU32 = AtomicU32::new(0);
static BLOCK: AtomicU32 = AtomicU32::new(0);
static INTO: AtomicU32 = AtomicU32::new(0);
static ASKED_AT: AtomicU32 = AtomicU32::new(0);
static REPORTED: AtomicU32 = AtomicU32::new(0);
/// The program records: reads wait.
static HOLDING: AtomicBool = AtomicBool::new(false);
/// A read command is under way (several blocks, one after the other), since when, and whether it has had to be served while recording.
static COMMAND: AtomicBool = AtomicBool::new(false);
static COMMAND_AT: AtomicU32 = AtomicU32::new(0);
static OVERDUE: AtomicBool = AtomicBool::new(false);
/// In this recording: commands served after [`HOLD_MS`].
static FORCED: AtomicU32 = AtomicU32::new(0);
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
    command_done();
    CHANGED.store(false, Relaxed);
    AWAY.store(THERE, Relaxed);
    RETURNED.store(false, Relaxed);
}

/// No more card from here on: a read that waits is refused.
pub(crate) fn abandon() {
    usb::BLOCKS.store(0, Relaxed);
    if running() && PENDING.load(Relaxed) != 0 {
        PENDING.store(0, Relaxed);
        command_done();
        usb::no_medium(0);
        unsafe { tud_msc_async_io_done(-1, false) };
    }
}

/// Says that a recording begins (`true`) or has ended: between the two the computer's reads wait, see above.
pub fn hold_reads(on: bool) {
    if HOLDING.load(Relaxed) == on {
        return;
    }
    HOLDING.store(on, Relaxed);
    if on {
        FORCED.store(0, Relaxed);
    } else if running() {
        let waited = if PENDING.load(Relaxed) != 0 { ms_since(COMMAND_AT.load(Relaxed)) } else { 0 };
        match waited {
            0 => println!("apx: live disk: recording over, no read waits ({} served during it)", FORCED.load(Relaxed)),
            ms => println!("apx: live disk: recording over, the computer's read waited {ms} ms ({} served during it)", FORCED.load(Relaxed)),
        }
    }
}

pub(crate) fn command_done() {
    COMMAND.store(false, Relaxed);
    OVERDUE.store(false, Relaxed);
}

/// Whether the read that waits must go on waiting. One that has waited long enough is let through, with the rest of its command.
fn held() -> bool {
    if !HOLDING.load(Relaxed) || OVERDUE.load(Relaxed) {
        return false;
    }
    let ms = ms_since(COMMAND_AT.load(Relaxed));
    if ms < HOLD_MS {
        return true;
    }
    OVERDUE.store(true, Relaxed);
    FORCED.store(FORCED.load(Relaxed) + 1, Relaxed);
    println!("apx: live disk: a read has waited {ms} ms for the recording: served now, before the computer gives up on it");
    false
}

/// What the computer remembers of the card is of no use any more (it has been formatted): as after a change of files.
pub fn stale() {
    SEEN.store(crate::card::changes().wrapping_sub(1), Relaxed);
}

fn ms_since(from: u32) -> u32 {
    (ticks().wrapping_sub(from) as u64 * 1000 / 32768) as u32
}

// ---- called by the USB callbacks (usb.rs): no card here

pub(crate) fn read(block: u32, into: *mut u8) {
    let number = NUMBER.load(Relaxed).wrapping_add(1).max(1);
    NUMBER.store(number, Relaxed);
    BLOCK.store(block, Relaxed);
    INTO.store(into as usize as u32, Relaxed);
    ASKED_AT.store(ticks(), Relaxed);
    if !COMMAND.load(Relaxed) {
        COMMAND.store(true, Relaxed);
        COMMAND_AT.store(ticks(), Relaxed);
    }
    PENDING.store(number, Relaxed);
}
pub(crate) fn away() -> bool {
    AWAY.load(Relaxed) != THERE
}
/// TEST UNIT READY: true, or refused with the sense set.
pub(crate) fn unit_ready(lun: u8) -> bool {
    match AWAY.load(Relaxed) {
        TAKEN => {
            println!("apx: live disk: the computer asks and hears that the card is gone, {} ms after it was taken", ms_since(SINCE.load(Relaxed)));
            SINCE.store(ticks(), Relaxed);
            AWAY.store(HEARD, Relaxed);
        }
        HEARD => {}
        _ => {
            if RETURNED.load(Relaxed) {
                RETURNED.store(false, Relaxed);
                println!("apx: live disk: the computer looks again, {} ms after the card came back", ms_since(SINCE.load(Relaxed)));
            }
            if CHANGED.load(Relaxed) {
                CHANGED.store(false, Relaxed);
                println!("apx: live disk: the computer is told the card changed");
                usb::changed(lun);
                return false;
            }
            return true;
        }
    }
    usb::no_medium(lun);
    false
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
        command_done();
        unsafe { tud_msc_async_io_done(-1, false) };
    }
}

/// Serves the disk: the computer's reads, for `most` ticks of 1/32768 s at the longest, and less if it stops asking. `busy` says that
/// the program still has files to write (a request to leave waits). `menu` says that the user is not in the middle of something: a good
/// moment, once nothing is being written, to take the card out for the computer if files have changed.
pub fn serve(most: u32, busy: bool, menu: bool) {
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
    match AWAY.load(Relaxed) {
        THERE => {
            if menu && !busy && before != 0 && blocks != 0 && !usb::EJECTED.load(Relaxed) && crate::card::changes() != SEEN.load(Relaxed) {
                println!("apx: live disk: files have changed: the card is taken from the computer");
                usb::BLOCKS.store(0, Relaxed);
                SINCE.store(ticks(), Relaxed);
                AWAY.store(TAKEN, Relaxed);
                RETURNED.store(false, Relaxed);
            } else if blocks != before {
                usb::BLOCKS.store(blocks, Relaxed);
                println!("apx: live disk: {blocks} blocks");
                if before != 0 && blocks != 0 {
                    CHANGED.store(true, Relaxed);
                }
            }
        }
        away => {
            usb::BLOCKS.store(0, Relaxed);
            if ms_since(SINCE.load(Relaxed)) >= if away == HEARD { ABSENT_MS } else { UNHEARD_MS } {
                println!("apx: live disk: the card is given back{}", if away == HEARD { "" } else { " (the computer never asked)" });
                AWAY.store(THERE, Relaxed);
                usb::BLOCKS.store(blocks, Relaxed);
                // what it reads from here on is as of now
                SEEN.store(crate::card::changes(), Relaxed);
                SINCE.store(ticks(), Relaxed);
                RETURNED.store(true, Relaxed);
            }
        }
    }

    let from = ticks();
    loop {
        unsafe { sys::apx_usb_poll() };
        let number = PENDING.load(Relaxed);
        if number != 0 {
            if held() {
                break;
            }
            give(number, BLOCK.load(Relaxed));
        }
        let elapsed = ticks().wrapping_sub(from);
        // a command served in the middle of a recording is served to its end, whatever the turn: it has few seconds left
        if HOLDING.load(Relaxed) && OVERDUE.load(Relaxed) && elapsed < 2 * 32768 {
            continue;
        }
        // go on while the computer is in the middle of reading: its next request is milliseconds away
        if elapsed >= most || (PENDING.load(Relaxed) == 0 && ticks().wrapping_sub(ASKED_AT.load(Relaxed)) > 32768 / 300) {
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
