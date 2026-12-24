//! The alarm of the power chip's clock ([`crate::clock`]), as this camera's stock firmware carries it (0x02036228), which only ever
//! switches it off. Feature `alarm`.
//!
//! On the camera (`waketimer`, 2026-12-24): the pending bit came at the alarm's second, and a camera that was off turned on by itself,
//! into the firmware of its flash. The sequence: bytes 4..8 of the chip's memory read `RTCA`, the time goes in with command 0x51
//! (seconds since 2000, high byte first), the pending bit is cleared, and bits 0x21 of the chip's register 0x58 are set.
//!
//! The writes to the chip: those four bytes, the alarm's time, and those two bits of register 0x58. The clock's count is not written.
use jt5295::{pm, spr};

const CONTROL: u32 = 0x88e0;
const ACK: u32 = 0x88e4;
const PENDING: u32 = 2;
const INTERRUPT: u32 = 0x400;
/// The CPU's status register (0x18 on this chip); its bits 1 and 2 let the timer's and the outside interrupts in.
const STATUS: u32 = 0x18;
const SET_ALARM: u8 = 0x51;
const READ_MEMORY: u8 = 0x52;
const WRITE_MEMORY: u8 = 0x53;
const MARKER_AT: u8 = 4;
const REGISTER: u32 = 0x58;
const BITS: u8 = 0x21;

fn marker() -> Option<[u8; 4]> {
    let mut marker = [0; 4];
    pm::command(&[READ_MEMORY, MARKER_AT], &mut marker)?;
    Some(marker)
}

fn set_marker(last: u8) -> Option<()> {
    pm::command(&[WRITE_MEMORY, MARKER_AT, b'R', b'T', b'C', last], &mut [])
}

/// Sets or clears the two bits of register 0x58 and leaves its others.
fn register(on: bool) -> Option<()> {
    pm::update(REGISTER, BITS, if on { BITS } else { 0 })
}

/// The alarm at `at`, seconds since 2000. False if the clock does not run (see [`crate::clock::now`]) or the chip did not answer.
pub fn arm(at: u32) -> bool {
    let done = (|| {
        (marker()?[..3] == *b"RTC").then_some(())?;
        set_marker(b'A')?;
        let [a, b, c, d] = at.to_be_bytes();
        pm::command(&[SET_ALARM, a, b, c, d], &mut [])?;
        spr::set(ACK, PENDING);
        // the alarm's interrupt, as the stock firmware enables it, only while the CPU takes none
        if spr::read(STATUS) & 6 == 0 {
            spr::set(CONTROL, INTERRUPT);
        }
        register(true)
    })();
    done.is_some()
}

/// Whether an alarm is set, or was set and has not been switched off.
pub fn armed() -> bool {
    marker().is_some_and(|m| m == *b"RTCA")
}

/// Switches the alarm off.
pub fn disarm() {
    if marker().is_some_and(|m| m[..3] == *b"RTC") {
        set_marker(0);
    }
    register(false);
    spr::clear(CONTROL, INTERRUPT);
    spr::set(ACK, PENDING);
}

/// The alarm's time has come since it was set.
pub fn pending() -> bool {
    spr::read(CONTROL) & PENDING != 0
}
