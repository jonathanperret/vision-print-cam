//! Safe layer over the C SDK for the Vision Print Camera 211646 (AppoTech JT5295), board `vision-211646`.
//!
//! The C SDK does the hardware (start-up, clocks, USB debug link, UART, key ladder, screen DMA, speaker DMA); this crate gives it a
//! Rust shape. Everything is polled, as in the SDK: call [`service`] at least every few milliseconds (every wait in this crate does).
//!
//! The flash (read only), the memory card, the image sensors and the printer are in [`flash`], [`card`], [`camera`] and [`printer`],
//! each behind a feature of the same name, off by default: without them the image contains no code that touches those devices.
//! Nothing here can write the camera's flash or format a card. The rules that keep the devices out of each other's way (the sensors
//! and the print head share two pins) are enforced by the modules, not left to the program.
//!
//! Pictures from and to JPEG files are [`jpeg`] (feature `jpeg`).
//!
//! On screen and paper a key is shown by the symbol printed on it, not by its name: [`keyicon`].
//!
//! The seven keys share one ladder. [`Keys`] gives them one at a time, as the stock firmware does; [`multikeys`] tells several apart, by a
//! prediction that has not been checked on the camera.
//!
//! ```ignore
//! let mut board = apx::Board::init();
//! loop {
//!     apx::service();
//!     if board.quit_asked() {
//!         apx::exit();
//!     }
//!     while let Some(ev) = board.keys.next_event() { /* ... */ }
//!     board.frame.clear(apx::display::Idx(0));
//!     board.display.present(&board.frame);
//! }
//! ```
#![no_std]
#![feature(asm_experimental_arch)]

extern crate alloc;

pub use apx_sys as sys;

#[cfg(feature = "sound")]
mod global;
#[cfg(feature = "battery")]
pub mod battery;
#[cfg(feature = "camera")]
pub mod camera;
#[cfg(feature = "sensor")]
pub mod capture;
#[cfg(feature = "card")]
pub mod card;
#[cfg(feature = "alarm")]
pub mod alarm;
#[cfg(feature = "clock")]
pub mod clock;
pub mod code;
pub mod console;
pub mod display;
mod exit;
/// For a program that starts another one itself (with the launcher's kernel): [`put_away`] and [`card_off`] before it does.
#[cfg(feature = "card")]
pub use exit::{card_off, put_away};
#[cfg(feature = "flash")]
pub mod flash;
#[cfg(feature = "global-allocator")]
pub mod heap;
pub mod hold;
#[cfg(feature = "jpeg")]
pub mod jpeg;
pub mod keyicon;
pub mod keys;
pub mod ladder;
pub mod mem;
#[cfg(feature = "mic")]
pub mod mic;
#[cfg(feature = "avi")]
pub mod avi;
pub mod multikeys;
mod remote;
mod nv21;
#[cfg(feature = "panic-handler")]
mod panic;
#[cfg(all(feature = "printer", feature = "camera"))]
mod photo;
#[cfg(feature = "printer")]
pub mod printer;
#[cfg(feature = "printer")]
pub mod printhead;
#[cfg(feature = "sensor")]
pub mod sensor;
#[cfg(feature = "sound")]
pub mod sound;
#[cfg(feature = "sound")]
mod voice;
pub mod spr;
#[cfg(feature = "sensor")]
mod stock_tables;
mod stubs;
pub mod time;
#[cfg(any(feature = "usbdisk", feature = "webcam"))]
pub mod usb;
#[cfg(feature = "usbdisk")]
pub mod usbdisk;
#[cfg(feature = "livedisk")]
pub mod livedisk;
#[cfg(feature = "usblink")]
pub mod usblink;
#[cfg(feature = "webcam")]
pub mod webcam;
#[cfg(feature = "video")]
pub mod exposure;

use core::sync::atomic::{AtomicBool, Ordering};

pub use display::{Display, Frame};
pub use keys::{Key, KeyEvent, Keys, Repeat};

/// Everything a program owns. Made once, by [`Board::init`].
pub struct Board {
    pub keys: Keys,
    pub display: Display,
    /// The 320 x 240 indexed picture the program draws in; [`Display::present`] sends it.
    pub frame: Frame,
    #[cfg(feature = "sound")]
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
            if sys::apx_uart_init(115_200, sys::APX_UART_NO_PIN, -1) == 0 {
                sys::apx_uart_console_enable(1);
            }
            sys::apx_usb_init();
            sys::apx_buttons_init();
        }
        if let Some([vector, address, pc, lr]) = previous_exception() {
            println!("apx: the run before ended in an exception: vector {vector:x}, address {address:08x}, pc {pc:08x}, lr {lr:08x}");
        }
        let display = Display::init();
        let frame = Frame::take();
        Board {
            keys: Keys::new(),
            display,
            frame,
            #[cfg(feature = "sound")]
            sound: sound::init(),
        }
    }

    /// Whether the user wants out: POWER held three seconds. Ask at every turn of the program's loop, and on `true` call [`exit`]. While
    /// POWER is held a gauge fills up on the screen, also when the program sends no picture ([`hold`]).
    pub fn quit_asked(&mut self) -> bool {
        self.quit_asked_by(self.keys.held(Key::Power))
    }

    /// [`quit_asked`](Self::quit_asked) for a program that reads the ladder itself ([`multikeys::Reader`]), which leaves [`Keys`] blind:
    /// `power` is whether it finds POWER down.
    pub fn quit_asked_by(&mut self, power: bool) -> bool {
        let asked = hold::quit_asked(power);
        self.display.refresh_gauge();
        asked
    }
}

/// The exception that ended the run before this one, if the record lived through whatever ran since: vector, faulting address
/// (SPR 0x30), program counter (0x20) and link register. A hang that the watchdog ended leaves none.
pub(crate) fn previous_exception() -> Option<[u32; 4]> {
    unsafe extern "C" {
        fn apx_exception_previous(out: *mut [u32; 15]) -> i32;
    }
    let mut r = [0; 15];
    (unsafe { apx_exception_previous(&mut r) } != 0).then(|| [r[0], r[2], r[1], r[5]])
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
    #[cfg(feature = "battery")]
    battery::poll();
    #[cfg(feature = "sound")]
    sound::pump();
    #[cfg(feature = "usblink")]
    {
        remote::tick();
        usblink::poll();
    }
}

/// Whether a computer is on the USB cable: it has set the camera up and is not asleep. A charger alone does not count.
pub fn computer_connected() -> bool {
    unsafe { sys::apx_usb_configured() != 0 && sys::apx_usb_suspended() == 0 }
}

/// Turns the screen's backlight off or on.
pub fn backlight(on: bool) {
    unsafe { sys::apx_display_backlight(on as core::ffi::c_int) };
}

/// The end of the program: back to the card launcher if that is what started it, or else [`power_off`]. For either, POWER must be let go
/// first; the screen is dark meanwhile. If the launcher cannot be loaded again (no `APPS/launcher.elf` on the card), the camera turns off.
pub fn exit() -> ! {
    // whoever runs next starts USB afresh: the computer must see the disk go
    #[cfg(feature = "livedisk")]
    livedisk::stop();
    if exit::possible() {
        println!("apx: back to the launcher");
        console::flush();
        exit::to_launcher();
    }
    power_off()
}

/// Turns the camera off: the screen goes dark at once, so that whoever holds POWER sees it was understood; then, as the stock firmware
/// does, waits for the POWER key to be released (still held, it would start the camera again), stops the peripherals, cuts the supply.
/// If the SDK refuses, the screen comes back and the refusal is reported.
pub fn power_off() -> ! {
    #[cfg(feature = "livedisk")]
    livedisk::stop();
    println!("apx: power off");
    console::flush();
    backlight(false);
    let error = unsafe { sys::apx_power_off() };
    backlight(true);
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
