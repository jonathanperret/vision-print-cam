//! A start with nothing before it but the BootROM and the flash's bootstrap: what the stock firmware sets up as it starts, in its order
//! (application 0x020000dc, then 0x02027a84..0x02027b18), and the pins that must not float. A program started from RAM finds it done and
//! writes nothing. The drivers set the rest themselves. How this was compared with the stock boot: re/cold-start.md.
use crate::{
    global::Global,
    gpio::{Bank, Pin},
    pm, spr,
    time::{self, Deadline},
};

/// The print head's strobe and supply.
const STROBE: Pin = Pin::new(Bank::A, 9);
const HEAD: Pin = Pin::new(Bank::B, 6);
const BLUE_LED: Pin = Pin::new(Bank::A, 7);
const LAMP: Pin = Pin::new(Bank::B, 0);

/// What was found at the start.
pub(crate) struct Found {
    /// The power chip's supplies on; `None` if it does not answer.
    pub supplies: Option<bool>,
    /// The chip's own analog supplies and pins set up.
    pub chip: bool,
}

/// From selector 0 on to the first word to a sensor: 525 ms works on a camera started from the flash (Julien Dorra, 2026-12-24,
/// github.com/juliendorra/pocket-dimensional-1000/issues/1; the least is not known). The stock firmware takes two seconds, busy with other things.
const SETTLE_MS: u32 = 525;
static SETTLED: Global<Option<Deadline>> = Global::new(None);

/// Selector 0, the image sensors' supply, on at code 16 (0x020275f0), unless it is on already.
fn sensors_on() {
    if spr::read(0x8868) & 0x20 == 0 {
        spr::update(0x8868, 0x1f, 16);
        spr::set(0x8868, 0x20);
        SETTLED.set(Some(Deadline::after_ms(SETTLE_MS)));
    }
}
/// The image sensors' supply on, and what is left of the time it needs waited for: nothing in a program started from RAM.
pub fn sensors_ready() {
    sensors_on();
    if let Some(settled) = SETTLED.get() {
        while !settled.passed() {
            time::delay_ms(1);
        }
        SETTLED.set(None);
    }
}

/// Called once, by the start of every program, when the time runs. The two are looked at apart: the watchdog resets the chip and leaves the
/// supplies on.
pub(crate) fn start() -> Found {
    // First the supplies: until then only the finger on POWER keeps the camera on.
    let supplies = pm::supplies_on();
    if supplies == Some(false) {
        let _ = pm::enable_supplies();
    }
    // the image sensors' supply; the strobe's pin the program's
    let chip = spr::read(0x8868) & 0x20 != 0 && spr::read(0x8380) & 1 << 9 != 0;
    if !chip {
        chip_set_up();
    }
    Found { supplies, chip }
}

fn chip_set_up() {
    // The strobe before the head's supply, both low.
    STROBE.output(false);
    HEAD.output(false);
    BLUE_LED.output(false);
    LAMP.output(false);
    // The analog supplies: the reference (0x02027aa8), a field of two bits at 2 (0x02027abc), 40 ms, then the
    // sensors' supply.
    spr::set(0x8868, 0x8000);
    spr::update(0x8868, 0x6000, 0x4000);
    time::delay_ms(40);
    sensors_on();
    // The clock gates it opens for good (0x02027af4..0x02027b18): capture, 26 (not known), the JPEG decoder, the power chip's bus. The other
    // drivers open theirs.
    spr::clear(0x8840, 1 << 27 | 1 << 26 | 1 << 31 | 1 << 17);
    // The microphone's analog stage (0x0202c5d8), which it never switches off, playing included. Not bit 10, the screen's reset.
    spr::set(0x886c, 0x1000);
    spr::set(0x886c, 0x3c1f & !0x400);
}
