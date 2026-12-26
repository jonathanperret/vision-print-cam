//! A start with nothing before it but the BootROM and the flash's bootstrap: what the stock firmware sets up as it starts, in its order
//! (application 0x020000dc, then 0x02027a84..0x02027b18), and the pins that must not float. A program started from RAM finds it done and
//! writes nothing. The drivers set the rest themselves. How this was compared with the stock boot: re/cold-start.md.
use crate::{
    global::Global,
    gpio::{Bank, Pin},
    pmic, spr,
    time::{self, Deadline},
};

/// The print head's strobe and supply.
const STROBE: Pin = Pin::new(Bank::A, 9);
const HEAD: Pin = Pin::new(Bank::B, 6);
const BLUE_LED: Pin = Pin::new(Bank::A, 7);
const LAMP: Pin = Pin::new(Bank::B, 0);

/// The PMIC as the program found it.
#[derive(Clone, Copy)]
pub(crate) struct Power {
    /// The supplies on; `None` if it does not answer.
    pub supplies: Option<bool>,
    /// The clock's alarm has come and nobody has cleared it: SPR 0x88e0 bit 1, as the stock interrupt handler reads it (0x0202aa48).
    pub alarm: bool,
}
static ALARM: Global<bool> = Global::new(false);
static WERE_OFF: Global<bool> = Global::new(false);

/// Whether the clock's alarm was pending when the program started, before the supplies were switched on, which clears it (0x0202a9a8). Seen to
/// come up with the camera on (rust-sdk/waketimer, 2026-12-24); **whether it is still there after the alarm has switched the camera on is not
/// known**: compare the time with the alarm's too.
pub fn alarm_at_start() -> bool {
    ALARM.get()
}

/// Whether the program found the supplies off: the camera has just been switched on. After a reset they are on, the PMIC keeps its state.
pub fn switched_on() -> bool {
    WERE_OFF.get()
}

/// The supplies, before anything else: until then only the finger on POWER keeps the camera on, and after an alarm nothing does. Uses no variable
/// that matters: they are not cleared yet.
pub(crate) fn power() -> Power {
    // the flash's starter has switched the supplies on already, and says what it found
    #[cfg(feature = "rt")]
    let before = crate::rt::power_word_of_starter().unwrap_or(0);
    #[cfg(not(feature = "rt"))]
    let before = 0;
    let alarm = (spr::read(0x88e0) | before) & 2 != 0;
    let supplies = pmic::supplies_on();
    if supplies == Some(false) {
        let _ = pmic::enable_supplies();
    }
    Power { supplies, alarm }
}

/// From supply output 0 on to the first word to a sensor: 525 ms works on a camera started from the flash (Julien Dorra, 2026-12-24,
/// github.com/juliendorra/pocket-dimensional-1000/issues/1; the least is not known). The stock firmware takes two seconds, busy with other things.
const SETTLE_MS: u32 = 525;
static SETTLED: Global<Option<Deadline>> = Global::new(None);

/// Supply output 0, the image sensors' supply, on at code 16 (0x020275f0), unless it is on already.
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

/// The rest, when the time runs: true if the chip was set up already. The supplies do not tell: the watchdog resets the chip and leaves them on.
pub(crate) fn start(power: Power) -> bool {
    ALARM.set(power.alarm);
    WERE_OFF.set(power.supplies == Some(false));
    // the image sensors' supply; the strobe's pin the program's
    let done = spr::read(0x8868) & 0x20 != 0 && spr::read(0x8380) & 1 << 9 != 0;
    if !done {
        chip_set_up();
    }
    done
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
    // The clock gates it opens for good (0x02027af4..0x02027b18): capture, 26 (not known), the JPEG decoder, the PMIC's bus. The other
    // drivers open theirs.
    spr::clear(0x8840, 1 << 27 | 1 << 26 | 1 << 31 | 1 << 17);
    // The microphone's analog stage (0x0202c5d8), which it never switches off, playing included. Not bit 10, the screen's reset.
    spr::set(0x886c, 0x1000);
    spr::set(0x886c, 0x3c1f & !0x400);
}
