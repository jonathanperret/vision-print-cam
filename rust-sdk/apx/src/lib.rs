//! Safe layer over the C SDK for the Vision Print Camera 211646 (AppoTech JT5295), board `vision-211646`.
//!
//! The C SDK does the hardware (start-up, clocks, USB debug link, UART, key ladder, screen DMA, speaker DMA); this crate gives it a
//! Rust shape. Everything is polled, as in the SDK: call [`service`] at least every few milliseconds (every wait in this crate does).
//!
//! What is deliberately not here: the flash, the SD card, the image sensors and the printer. Nothing in this crate drives a pin.
//!
//! ```ignore
//! let mut board = apx::Board::init();
//! loop {
//!     apx::service();
//!     while let Some(ev) = board.keys.next_event() { /* ... */ }
//!     board.frame.clear(apx::display::Idx(0));
//!     board.display.present(&board.frame);
//! }
//! ```
#![no_std]

extern crate alloc;

pub use apx_sys as sys;

mod global;
pub mod console;
pub mod display;
#[cfg(feature = "global-allocator")]
pub mod heap;
pub mod keys;
pub mod mem;
#[cfg(feature = "panic-handler")]
mod panic;
pub mod sound;
mod stubs;
pub mod time;

use core::sync::atomic::{AtomicBool, Ordering};

pub use display::{Display, Frame};
pub use keys::{Key, KeyEvent, Keys};

/// Everything a program owns. Made once, by [`Board::init`].
pub struct Board {
    pub keys: Keys,
    pub display: Display,
    /// The 320 x 240 indexed picture the program draws in; [`Display::present`] sends it.
    pub frame: Frame,
    /// Whether the speaker started ([`sound`] is silent otherwise).
    pub sound: bool,
}

static TAKEN: AtomicBool = AtomicBool::new(false);

impl Board {
    /// Starts the UART console, the USB debug link, the keys, the screen (about 0.5 s) and the speaker, in the order the C
    /// examples use. Panics if called twice.
    pub fn init() -> Board {
        // One core and no interrupts in this SDK: a load and a store are enough (the target has no compare-and-swap).
        if TAKEN.load(Ordering::Relaxed) {
            panic!("apx::Board::init called twice");
        }
        TAKEN.store(true, Ordering::Relaxed);
        unsafe {
            if sys::apx_uart_init(115_200, 6, -1) == 0 {
                sys::apx_uart_console_enable(1);
            }
            sys::apx_usb_init();
            sys::apx_buttons_init();
        }
        let display = Display::init();
        let frame = Frame::take();
        let sound = sound::init();
        Board { keys: Keys::new(), display, frame, sound }
    }
}

/// Serves the USB debug link, the keys, the screen DMA, the watchdog, the UART, and the speaker. Call it often: the key ladder
/// wants a poll every 5 ms, the tick counter one every 0.5 s.
pub fn service() {
    unsafe {
        sys::apx_debug_poll();
        sys::apx_buttons_poll();
        sys::apx_display_poll();
        sys::apx_maintenance(); // watchdog, UART, speaker DMA
    }
    sound::pump();
}

/// Turns the camera off the way the stock firmware does: waits for the POWER key to be released, stops the peripherals, cuts the
/// supply. Returns only if the SDK refuses, which is reported.
pub fn power_off() -> ! {
    println!("apx: power off");
    console::flush();
    let error = unsafe { sys::apx_power_off() };
    println!("apx: power off refused ({error:#x})");
    loop {
        service();
    }
}

/// The SDK's build identifier (`APX_BUILD_ID` at compile time of the program, when the Makefile passes it).
pub const BUILD_ID: &str = match option_env!("APX_BUILD_ID") {
    Some(id) => id,
    None => "unknown",
};
