//! The watchdog, SPR 0x880c. Stock 0x020237dc: 0x5500 stops it; key 5 in bits 16..18 reloads and enables it, bits 0..2 are the time.
//! Stock 0x02023858 resets the chip with 0x39.
//!
//! Written after `watchdog.c` of matu6968's [appotech-sdk](https://github.com/matu6968/appotech-sdk), and this camera's firmware: MIT licence, ../../LICENSE-appotech-sdk.
use crate::{exception, global::Global, spr::fixed::write};

#[derive(Clone, Copy, PartialEq, Eq)]
enum Mode {
    /// [`poll`] feeds it. Zero: the launcher's kernel has no variable that starts otherwise.
    Automatic = 0,
    Off,
    /// Only [`feed`] does.
    Manual,
}
/// The mode, and the time selected for `Manual`.
static MODE: Global<(Mode, u32)> = Global::new((Mode::Automatic, 0));

pub fn start() {
    MODE.set((Mode::Automatic, 0));
    feed();
}
/// For work that must be cut short if the program hangs: the time `time` (4 is about half a second), and nothing but [`feed`] feeds it.
/// [`start`] ends this.
pub fn manual(time: u32) {
    write::<0x880c>(0x5500);
    MODE.set((Mode::Manual, time & 7));
    feed();
}
pub fn feed() {
    match MODE.get() {
        (Mode::Automatic, _) => write::<0x880c>(0x0005_0005),
        (Mode::Manual, time) => write::<0x880c>(0x0005_0000 | time),
        (Mode::Off, _) => {}
    }
}
pub fn poll() {
    if MODE.get().0 == Mode::Automatic {
        feed();
    }
}
pub fn stop() {
    MODE.set((Mode::Off, 0));
    write::<0x880c>(0x5500);
}
/// Resets the chip.
pub fn reset() -> ! {
    exception::expect_reset();
    MODE.set((Mode::Off, 0));
    write::<0x880c>(0x39);
    loop {
        core::hint::spin_loop();
    }
}
