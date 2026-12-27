//! Off while a computer is on the cable: the camera looks off, and the computer keeps it (the debug link, and the card where the
//! program offered it as a [`crate::livedisk`]). POWER starts the camera again; with the computer gone, [`crate::power_off`] goes on
//! to cut the supply.
use crate::{console, println, Key, Keys};
use jt5295::gpio::{Bank, Pin};
use jt5295::time::{ticks, HZ};
use jt5295::{battery, end, service, spr, usb};

/// How long no computer is to be seen: the bus is left and joined again when the camera changes what it is on it.
const GONE: u32 = 3 * HZ;

/// Everything off but what the computer uses.
fn devices_off() {
    let _ = service::close(); // the card's files: nothing writes them any more
    service::stop_devices(); // screen, sound, microphone, sensor input, print head, converters
    Pin::new(Bank::B, 0).set(false); // the lamp
    Pin::new(Bank::D, 1).set(true); // the front sensor's power-down
    spr::set(0x8868, 1 << 12); // the selfie sensor's
    #[cfg(feature = "livedisk")]
    if crate::livedisk::running() {
        return;
    }
    // whatever else the camera was (a webcam, a disk of the program's own): nobody serves it any more
    if !usb::is(&usb::debug::LINK) {
        usb::start();
    }
}

/// Returns when there is no computer to keep the camera for, and the program then has nothing left to do but turn off: at once with no
/// power from the cable, else once no computer has been on it for [`GONE`]. POWER restarts the camera meanwhile.
pub(crate) fn while_connected() {
    jt5295::keys::start();
    let keys = Keys::new();
    let mut off = false;
    let mut up = false; // POWER has been up: one stuck down does not restart the camera over and over
    let mut seen = ticks();
    loop {
        service::main();
        if usb::connected() {
            seen = ticks();
            if !off {
                println!("apx: off, the computer keeps the camera");
                console::flush();
                devices_off();
                off = true;
            }
        } else if !battery::external_power() || ticks().wrapping_sub(seen) >= GONE {
            // on the battery alone there is no computer to wait for
            return;
        }
        #[cfg(feature = "livedisk")]
        crate::livedisk::serve(crate::livedisk::TURN, false, true);
        if !keys.held(Key::Power) {
            up = true;
        } else if up && off {
            // on the press, as from the battery: the starter's eye opens under the finger, and a POWER still down ends no program
            println!("apx: POWER: restarting");
            console::flush();
            end::reboot(); // returns if the card could not be closed
            up = false;
        }
    }
}
