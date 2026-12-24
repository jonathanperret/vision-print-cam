//! The watchdog, SPR 0x880c. Stock 0x020237dc: 0x5500 stops it; key 5 in bits 16..18 reloads and enables it, bits 0..2 are the time.
//! Stock 0x02023858 resets the chip with 0x39.
use crate::{exception, global::Global, spr::fixed::write};

static STOPPED: Global<bool> = Global::new(false);

pub fn start() {
    STOPPED.set(false);
    poll();
}
pub fn poll() {
    if !STOPPED.get() {
        write::<0x880c>(0x0005_0005);
    }
}
pub fn stop() {
    STOPPED.set(true);
    write::<0x880c>(0x5500);
}
/// Resets the chip.
pub fn reset() -> ! {
    exception::expect_reset();
    STOPPED.set(true);
    write::<0x880c>(0x39);
    loop {
        core::hint::spin_loop();
    }
}
