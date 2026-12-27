//! The end of a program that the camera application started: back to it. The kernel is still in RAM (../../kernel/README.md); it loads
//! the rest again from the card.
//!
//! Only `jt5295` is needed here: ../../example uses this file without the rest of the library.
#[path = "../../kernel/src/record.rs"]
mod record;
use jt5295::{end, keys, lcd};
use record::Record;

/// Whether [`to_camera_app`] can work: the camera application started this program, and the kernel is undamaged.
pub fn possible() -> bool {
    Record::find().is_some()
}

/// Puts the hardware away, but for the clock and the USB pull-up, which are the kernel's business, and goes. If the kernel then cannot load the application, it
/// restarts the camera. Returns only if nothing was done: see [`possible`]; or a file could not be closed.
pub fn to_camera_app() {
    let Some(record) = Record::find() else { return };
    if record.says() {
        // Our last picture stays until the kernel puts its message over it. What comes back does not mind a POWER that is still down.
        lcd::stay_lit();
    } else {
        // Dark at once, so that whoever holds POWER lets go: held for longer, the key would reach the application.
        lcd::backlight(false);
        keys::wait_for_release();
    }
    if !end::stop() {
        return;
    }
    // SAFETY: the kernel put this address there, and is whole.
    let back: extern "C" fn() -> ! = unsafe { core::mem::transmute(record.back as usize) };
    back()
}
