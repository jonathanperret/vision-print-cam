//! What the flash's place for the program holds while an update is being written: a program of its own that does nothing but go to the
//! BootROM's USB loader. If the writing stops half-way, the starter starts it, and the update can be sent again.
//! The starter goes to the loader by itself when it finds no whole program, but with a stack that the loader does not work with on the camera
//! (re/cold-start.md); [`jt5295::end::to_loader`] has that corrected since the starter was installed.
#![no_std]
#![no_main]

/// `apx`'s would bring the screen and its text: this program is to be small.
#[panic_handler]
fn panic(_: &core::panic::PanicInfo) -> ! {
    jt5295::watchdog::reset()
}

#[unsafe(no_mangle)]
pub extern "C" fn main() -> i32 {
    jt5295::end::to_loader();
    // only a file that could not be closed, and there is none
    0
}
