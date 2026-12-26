//! Taking another program over the debug link, for the program in the flash: `cargo vpc launch` restarts the camera and sends it here, so that nothing
//! goes through the BootROM's loader, a disk that macOS gives to root only. A program that calls [`offer`] answers two more requests:
//! - MAKE_WAY (48): once the answer has gone, everything but the link is stopped; a disk or a camera becomes the link. Asked again after that, it answers
//!   with the start and the end of the memory that is free. The computer writes there (operation 2, raw);
//! - JUMP (49): ends this program as for the loader, and enters the code at the address, which was sent too and puts the new program in its place
//!   (tools/usb/src/mover.s): r3 is the stack for it, r4 its own address, the caches are on.
//!
//! How the program is laid out is the computer's business: nothing of that is here.
use super::{core, debug, start};
use crate::{end, global::Global, println, service, time, watchdog};

const MAKE_WAY: u8 = 48;
const JUMP: u8 = 49;

#[derive(Clone, Copy, PartialEq)]
enum Stage {
    Running,
    /// Asked at that moment.
    Asked(u32),
    /// Only the link is served.
    Alone,
    Leaving(u32, u32),
}
static STAGE: Global<Stage> = Global::new(Stage::Running);
/// Who answers the other requests.
static OTHER: Global<Option<debug::Other>> = Global::new(None);

/// Once, when the program has started.
pub fn offer() {
    OTHER.set(debug::other());
    debug::on_other(answer);
    service::on_main(serve);
}
fn answer(operation: u8, address: u32, length: u32, body: &mut [u8]) -> Option<usize> {
    unsafe extern "C" {
        static __heap_start: u8;
        static __heap_end: u8;
    }
    let alone = STAGE.get() == Stage::Alone;
    match operation {
        MAKE_WAY if alone => {
            let start = (&raw const __heap_start as u32).next_multiple_of(4);
            body[..4].copy_from_slice(&start.to_le_bytes());
            body[4..8].copy_from_slice(&(&raw const __heap_end as u32).to_le_bytes());
            Some(8)
        }
        MAKE_WAY => {
            STAGE.set(Stage::Asked(time::ticks()));
            Some(0)
        }
        JUMP if alone && address % 4 == 0 => {
            STAGE.set(Stage::Leaving(time::ticks(), address));
            Some(0)
        }
        _ => OTHER.get().and_then(|f| f(operation, address, length, body)),
    }
}
fn serve() {
    let Stage::Asked(when) = STAGE.get() else { return };
    if debug::held(when) {
        return;
    }
    println!("usb: making way for another program");
    if !end::stop_all_but(core::stop) {
        STAGE.set(Stage::Running);
        return println!("usb: the card could not be closed");
    }
    if !super::is(&debug::LINK) {
        start();
    }
    STAGE.set(Stage::Alone);
    loop {
        watchdog::poll();
        core::poll();
        debug::leave_if_asked();
        if let Stage::Leaving(when, address) = STAGE.get()
            && !debug::held(when)
        {
            end::to_code(address);
        }
    }
}
