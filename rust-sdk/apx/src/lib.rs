//! What programs for the Vision Print Camera 211646 are written with, on the drivers of `../jt5295`.
//!
//! Everything is polled: call [`service`] at least every few milliseconds (every wait in this crate does).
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
//! The seven keys share one ladder. [`Keys`] gives them one at a time, as the stock firmware does; [`multikeys`] tells several apart.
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
#![cfg_attr(feature = "printer", feature(asm_experimental_arch))]

extern crate alloc;

/// The drivers themselves.
pub use jt5295 as hw;
pub use jt5295::spr;

#[cfg(feature = "sound")]
use jt5295::global;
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
pub mod console;
pub mod display;
mod exit;
#[cfg(feature = "flash")]
pub mod flash;
#[cfg(feature = "hdr")]
pub mod hdr;
pub use jt5295::heap;
pub mod hold;
pub mod internal;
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
pub mod calibrator;
pub mod decoder;
mod remote;
mod standby;
pub mod usblink;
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
#[cfg(feature = "card")]
pub mod volume;
#[cfg(feature = "sensor")]
mod stock_tables;
/// The CPU's own clock. (`clock` is the date and time.)
pub mod cpu {
    /// `faster()`, before [`crate::Board::init`]: 192 MHz in place of 144 until the program ends, however it ends. `hz()`: what it is now.
    /// Not for a program that prints: the print head's and the motor's delays are loops counted for 144 MHz, a quarter shorter at 192.
    pub use jt5295::clock::{faster, hz};
}
pub mod time;
#[cfg(any(feature = "usbdisk", feature = "webcam"))]
pub mod usb;
#[cfg(feature = "usbdisk")]
pub mod usbdisk;
#[cfg(feature = "livedisk")]
pub mod livedisk;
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
    /// Starts the UART console, the USB debug link, the keys, the screen (about 0.5 s) and the speaker, in this
    /// order. Panics if called twice.
    pub fn init() -> Board {
        // One core and no interrupts: a load and a store are enough (the target has no compare-and-swap).
        if TAKEN.load(Ordering::Relaxed) {
            panic!("apx::Board::init called twice");
        }
        TAKEN.store(true, Ordering::Relaxed);
        jt5295::console::init();
        jt5295::usb::start();
        jt5295::keys::start();
        remote::start();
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

    /// Whether the user wants out: POWER held 1 s, or 0.74 s if the camera turns off next. Ask at every turn of the program's loop, and on `true` call [`exit`]. While
    /// POWER is held the picture closes into the eye of a face, also when the program sends no picture ([`hold`]).
    pub fn quit_asked(&mut self) -> bool {
        self.quit_asked_by(self.keys.held(Key::Power))
    }

    /// [`quit_asked`](Self::quit_asked) for a program that reads the ladder itself ([`multikeys::Reader`]), which leaves [`Keys`] blind:
    /// `power` is whether it finds POWER down.
    pub fn quit_asked_by(&mut self, power: bool) -> bool {
        let asked = hold::quit_asked(power);
        self.display.refresh_closing();
        asked
    }
}

/// Serves the USB debug link, the keys, the screen DMA, the watchdog, the UART, and the speaker. Call it often: the key ladder
/// wants a poll every 5 ms, the tick counter one every 0.5 s.
pub fn service() {
    jt5295::service::main(); // the watchdog, and all the drivers that were started
    #[cfg(feature = "sound")]
    sound::pump();
}

/// Whether a computer is on the USB cable: it has set the camera up and is not asleep. A charger alone does not count.
pub fn computer_connected() -> bool {
    jt5295::usb::connected()
}

/// Turns the screen's backlight off or on.
pub fn backlight(on: bool) {
    jt5295::lcd::backlight(on)
}

/// The end of the program: back to the camera application if that is what started it, or else [`power_off`]. For either, POWER must be let go
/// first; the screen is dark meanwhile. If the application cannot be loaded again (no `APPS/camera.elf` on the card), the camera restarts.
pub fn exit() -> ! {
    if exit::possible() {
        // whoever runs next starts USB afresh: the computer must see the disk go
        #[cfg(feature = "livedisk")]
        livedisk::stop();
        println!("apx: back to the camera application");
        console::flush();
        exit::to_camera_app();
    }
    // (a camera that turns off by itself, `power_off`, says nothing)
    #[cfg(feature = "sound")]
    sound::goodbye();
    turn_off(true)
}

/// Turns the camera off. While a computer is on the cable it only looks off ([`standby`]); otherwise, or once the computer is gone,
/// the supply is cut: the screen goes dark at once, so that whoever holds POWER sees it was understood; then, as the stock firmware
/// does, waits for the POWER key to be released (still held, it would start the camera again), stops the peripherals, cuts the supply.
/// If the card could not be closed, the screen comes back and that is reported.
pub fn power_off() -> ! {
    turn_off(false)
}
fn turn_off(_sound: bool) -> ! {
    println!("apx: power off");
    console::flush();
    backlight(false);
    jt5295::keys::wait_for_release();
    #[cfg(feature = "sound")]
    if _sound {
        sound::said_goodbye();
    }
    standby::while_connected();
    #[cfg(feature = "livedisk")]
    livedisk::stop();
    jt5295::end::power_off();
    backlight(true);
    println!("apx: power off refused");
    loop {
        service();
    }
}

/// The program's build identifier (`APX_BUILD_ID` when it is compiled, which `vpc` sets).
pub const BUILD_ID: &str = match option_env!("APX_BUILD_ID") {
    Some(id) => id,
    None => "unknown",
};
