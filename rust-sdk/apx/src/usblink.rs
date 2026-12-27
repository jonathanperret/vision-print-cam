//! The computer asks a running program for its card, to put files on it (`tools/camput.py`): request HANDOVER of the debug link (35; address 1
//! asks for it, 2 gives it back, 0 only asks how things stand). The answer is two bytes, a [`Handover`] and how many times the card has been given (a hand-over can
//! be over before it is asked about again). The program does the handing over ([`handover_asked`], [`card_given`]), and says when it must not
//! ([`busy_with`]).
use crate::println;
use core::sync::atomic::{AtomicBool, AtomicU32, Ordering::Relaxed};

/// What HANDOVER answers.
#[repr(u8)]
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Handover {
    /// The program has the card.
    Program = 0,
    /// The computer has asked for it.
    Asked = 1,
    /// The computer has it, read and write.
    Computer = 2,
    /// Not while filming, printing, being a webcam.
    Filming = 10,
    Printing = 11,
    Webcam = 12,
    /// This program does not hand its card over.
    Never = 13,
}
/// Bit 0: the program hands over; the rest: [`Handover`] as it stands.
static OFFERED: AtomicBool = AtomicBool::new(false);
static CARD: AtomicU32 = AtomicU32::new(0);
static GIVEN: AtomicU32 = AtomicU32::new(0);
static BUSY: AtomicU32 = AtomicU32::new(0);
static BACK: AtomicBool = AtomicBool::new(false);

/// Says that this program hands its card to a computer that asks: it then watches [`handover_asked`].
pub fn offer_handover() {
    OFFERED.store(true, Relaxed);
}
/// Whether a computer waits for the card. Answered by [`card_given`].
pub fn handover_asked() -> bool {
    CARD.load(Relaxed) == Handover::Asked as u32
}
/// The computer has said that it is done with the card it was given (until [`card_given`] is called). An eject says so too, but macOS sends none to a disk that once refused to be
/// locked in, which [`crate::livedisk`] does (Apple's IOSCSIBlockCommandsDevice.cpp, `fKnownManualEject`).
pub fn handed_back() -> bool {
    BACK.load(Relaxed)
}
/// The computer has the card (`true`), or the program has it (again, or still).
pub fn card_given(given: bool) {
    BACK.store(false, Relaxed);
    if given {
        GIVEN.store(GIVEN.load(Relaxed).wrapping_add(1), Relaxed);
    }
    CARD.store(if given { Handover::Computer as u32 } else { Handover::Program as u32 }, Relaxed);
}
/// What the program is in the middle of, during which the card is not handed over; `None` when that is over.
pub fn busy_with(what: Option<Handover>) {
    BUSY.store(what.map_or(0, |w| w as u32), Relaxed);
}
fn handover(ask: bool) -> u8 {
    let (card, busy) = (CARD.load(Relaxed), BUSY.load(Relaxed));
    if !ask || card != Handover::Program as u32 {
        card as u8
    } else if !OFFERED.load(Relaxed) {
        Handover::Never as u8
    } else if busy != 0 {
        println!("apx: usb: the computer asks for the card: refused, {}", match busy { 10 => "filming", 11 => "printing", _ => "being a webcam" });
        busy as u8
    } else {
        println!("apx: usb: the computer asks for the card");
        CARD.store(Handover::Asked as u32, Relaxed);
        Handover::Asked as u8
    }
}

/// Whether a request to leave waits to be done: a program in the middle of a film finishes it now.
pub fn leaving() -> bool {
    jt5295::usb::debug::leaving()
}

/// Request HANDOVER.
pub(crate) fn answer(address: u32) -> [u8; 2] {
    if address == 2 {
        BACK.store(CARD.load(Relaxed) == Handover::Computer as u32, Relaxed);
    }
    [handover(address == 1), GIVEN.load(Relaxed) as u8]
}
