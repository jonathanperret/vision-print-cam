//! Which keys are held, several at once: [`HeldKeys`], the one way for every program ([`Decoder`] decides). Beside [`Keys`](crate::Keys), which
//! goes on giving single-key events.
use crate::ladder::{Calibration, KeySet};
use crate::time::Instant;
use crate::decoder::{BURST, Decoder};
use crate::Key;
use jt5295::adc;

impl KeySet {
    pub const fn of(key: Key) -> KeySet {
        KeySet(1 << key as u8)
    }
    pub const fn held(self, key: Key) -> bool {
        self.has(KeySet::of(key))
    }
}

/// This camera's calibration: what the camera application's settings left in the flash, or on the card, or else the first camera's values. May take the card for a
/// moment, so call it before the program mounts it; or else [`calibration_on`].
#[cfg(feature = "card")]
pub fn calibration() -> Calibration {
    if let Some(cal) = in_flash() {
        return cal;
    }
    match crate::card::Card::mount() {
        Ok(card) => calibration_on(&card),
        Err(e) => {
            jt5295::println!("keys: no calibration ({e:?})");
            Calibration::FIRST_CAMERA
        }
    }
}
#[cfg(feature = "card")]
fn in_flash() -> Option<Calibration> {
    let cal = Calibration::parse(jt5295::saved::Record::read()?.keys())?;
    jt5295::println!("keys: calibration read from the flash");
    crate::remote::calibrate(&cal);
    Some(cal)
}
/// [`calibration`] with a card that is mounted.
#[cfg(feature = "card")]
pub fn calibration_on(card: &crate::card::Card) -> Calibration {
    use crate::ladder::PATH;
    if let Some(cal) = in_flash() {
        return cal;
    }
    let read = card.read(PATH);
    let found = read.as_ref().ok().and_then(|d| Calibration::parse(core::str::from_utf8(d).ok()?));
    match (&read, &found) {
        (_, Some(_)) => jt5295::println!("keys: calibration read from the card"),
        (Ok(_), None) => jt5295::println!("keys: {PATH} makes no sense: not used"),
        (Err(e), _) => jt5295::println!("keys: no calibration ({e:?})"),
    }
    let cal = found.unwrap_or(Calibration::FIRST_CAMERA);
    crate::remote::calibrate(&cal);
    cal
}

/// Between two bursts, in ticks: 10 ms while nothing changes, so that slow noise is averaged; half a millisecond to confirm a change.
const APART: u32 = 328;
const CONFIRM: u32 = 16;
/// Between two looks for a change by [`HeldKeys::read`]: 2 ms.
const LOOK: u32 = 66;
/// A reading this far from the last burst is a change.
const CHANGE: u16 = 3;

/// The keys held: what [`Decoder`] tells apart, a key once two bursts of readings agree. A program that looks once per picture calls
/// [`read`](Self::read); one that must not wait for its picture's end gives [`reading`](Self::reading) what a [`Reader`] finds while it draws.
/// Polled: no timer and no interrupt, only the clock compared with the time of the last burst.
pub struct HeldKeys {
    decoder: Decoder,
    /// When the last burst began.
    last: Instant,
    looked: Instant,
    raw: u16,
    /// The mean of the last burst.
    rest: u16,
    burst: [u16; BURST],
    n: usize,
    calls: u32,
}
impl HeldKeys {
    pub fn new(cal: &Calibration) -> Self {
        let now = Instant::now();
        HeldKeys { decoder: Decoder::new(cal), last: now, looked: now, raw: 1023, rest: 1023, burst: [0; BURST], n: 0, calls: 0 }
    }
    pub fn calibrate(&mut self, cal: &Calibration) {
        self.decoder.calibrate(cal);
    }
    /// The keys down, as last found.
    pub fn keys(&self) -> KeySet {
        self.decoder.keys()
    }
    /// The keys down now. Mostly one reading, or none if the last is less than 2 ms old; when it differs from the ones before, or 10 ms have passed, a
    /// burst (0.1 ms), and for a change the one that confirms it, half a millisecond later.
    pub fn read(&mut self) -> KeySet {
        if self.looked.ticks_since() < LOOK {
            return self.keys();
        }
        self.looked = Instant::now();
        let Some(raw) = reading() else { return self.keys() };
        self.raw = raw;
        if raw.abs_diff(self.rest) > CHANGE || self.last.ticks_since() >= APART {
            self.n = 0;
            // a contact that still moves after these is looked at again by the next call
            for _ in 0..3 {
                self.last = Instant::now();
                for _ in 0..BURST {
                    let Some(raw) = reading() else { return self.keys() };
                    self.add(raw);
                }
                if !self.decoder.moving() {
                    break;
                }
                while self.last.ticks_since() < CONFIRM {}
            }
        }
        self.keys()
    }
    /// One reading, as often as there are any: a burst is made of those that follow each other.
    #[inline(always)]
    pub fn reading(&mut self, raw: u16) {
        if self.n == 0 {
            // (the clock is a call, so not every time)
            self.calls = self.calls.wrapping_add(1);
            let changed = raw.abs_diff(self.rest) > CHANGE || self.decoder.moving();
            if !changed && self.calls % 4 != 0 || self.last.ticks_since() < if changed { CONFIRM } else { APART } {
                return;
            }
            self.last = Instant::now();
        }
        self.add(raw);
    }
    #[inline(never)]
    fn add(&mut self, raw: u16) {
        self.raw = raw;
        self.burst[self.n] = raw;
        self.n += 1;
        if self.n == BURST {
            self.n = 0;
            self.rest = (self.burst.iter().sum::<u16>() + BURST as u16 / 2) / BURST as u16;
            self.decoder.feed(self.burst);
        }
    }
    /// The last reading.
    pub fn raw(&self) -> u16 {
        self.raw
    }
}

/// Readings of the ladder one after the other, without waiting for them: each [`poll`](Self::poll) takes the one that has ended (11.5 us)
/// and starts the next. It is made of a few instructions, in the caller: in the middle of drawing, every function called costs the
/// instruction cache some microseconds. From the first poll until [`stop`](Self::stop) the keys' driver rests: it finds no more events.
pub struct Reader {
    begun: bool,
}

impl Reader {
    pub const fn new() -> Self {
        Reader { begun: false }
    }
    #[inline(always)]
    pub fn poll(&mut self) -> Option<u16> {
        use jt5295::adc::{CONTROL, RESULT};
        use jt5295::spr::{read, write};
        if !self.begun {
            self.begin();
            return None;
        }
        let control = read(CONTROL);
        if control & 0x40 != 0 {
            return None;
        }
        let value = read(RESULT) & 1023;
        write(CONTROL, control & !0x80);
        write(CONTROL, control | 0x80);
        Some(value as u16)
    }
    #[cold]
    fn begin(&mut self) {
        adc::hold(jt5295::keys::CHANNEL);
        self.begun = true;
    }
    /// Gives the converter back to the keys' driver.
    pub fn stop(&mut self) {
        if self.begun {
            adc::release();
        }
        self.begun = false;
    }
}

/// The next raw reading of the ladder, when 6 ms have passed since `last`.
pub fn next_reading(last: &mut Instant) -> Option<u16> {
    if last.ticks_since() < 200 {
        return None;
    }
    *last = Instant::now();
    reading()
}

/// A raw reading of the ladder now, 25 us spent waiting, the computer's presses included: for a program with its own rhythm or decoder.
pub fn reading() -> Option<u16> {
    jt5295::keys::read_ladder().map(crate::remote::ladder)
}
