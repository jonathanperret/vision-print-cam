//! [`ladder`](crate::ladder)'s decoder on the camera's key ladder. Beside [`Keys`], which goes on giving single-key events.
use crate::ladder::{Calibration, Decoder, KeySet};
use crate::time::Instant;
use crate::together::{BURST, Together};
use crate::{Key, Keys};
use jt5295::adc;

impl KeySet {
    pub const fn of(key: Key) -> KeySet {
        KeySet(1 << key as u8)
    }
    pub const fn held(self, key: Key) -> bool {
        self.has(KeySet::of(key))
    }
}

/// This camera's calibration: what `keycal` left on the card, or else the first camera's values. Takes the card for a moment, so call it before
/// the program mounts it; or else [`calibration_on`].
#[cfg(feature = "card")]
pub fn calibration() -> Calibration {
    match crate::card::Card::mount() {
        Ok(card) => calibration_on(&card),
        Err(e) => {
            jt5295::println!("keys: no calibration ({e:?})");
            Calibration::FIRST_CAMERA
        }
    }
}
/// [`calibration`] from a card that is mounted.
#[cfg(feature = "card")]
pub fn calibration_on(card: &crate::card::Card) -> Calibration {
    use crate::ladder::PATH;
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

/// The keys held, for a program that asks once per picture: what [`Together`] tells apart. Asking takes half a millisecond, at most every 10 ms.
pub struct HeldKeys {
    together: Together,
    last: Instant,
    raw: u16,
}
impl HeldKeys {
    pub fn new(cal: &Calibration) -> Self {
        HeldKeys { together: Together::new(cal), last: Instant::now(), raw: 1023 }
    }
    pub fn calibrate(&mut self, cal: &Calibration) {
        self.together.calibrate(cal);
    }
    /// The keys down. A key counts once two calls agree.
    pub fn read(&mut self) -> KeySet {
        if self.last.ticks_since() < 328 {
            return self.together.keys();
        }
        self.last = Instant::now();
        let mut burst = [0; BURST];
        for v in &mut burst {
            let Some(raw) = reading() else { return self.together.keys() };
            *v = raw;
        }
        self.raw = burst[BURST - 1];
        self.together.feed(burst)
    }
    /// The last reading.
    pub fn raw(&self) -> u16 {
        self.raw
    }
}

/// Several keys at once. Call [`poll`](Self::poll) as often as possible: it takes a reading every 6 ms, about 0.1 ms each.
pub struct MultiKeys {
    decoder: Decoder,
    last: Instant,
}

impl MultiKeys {
    pub fn new(decoder: Decoder) -> Self {
        MultiKeys { decoder, last: Instant::now() }
    }
    /// Takes a reading when one is due. Returns the keys when they changed.
    pub fn poll(&mut self, keys: &Keys) -> Option<KeySet> {
        let raw = next_reading(&mut self.last, keys)?;
        self.decoder.feed(raw)
    }
    pub fn keys(&self) -> KeySet {
        self.decoder.keys()
    }
    pub fn decoder(&self) -> &Decoder {
        &self.decoder
    }
}

/// Readings of the ladder one after the other, without waiting for them: each [`poll`](Self::poll) takes the one that has ended (0.1 ms)
/// and starts the next. It is made of a few instructions, in the caller: in the middle of drawing, every function called costs the
/// instruction cache some microseconds. From the first poll until [`stop`](Self::stop) the keys' driver rests: it finds no more events.
pub struct Reader {
    begun: bool,
    /// What SHUTTER alone reads.
    shutter: u16,
}

impl Reader {
    pub const fn new() -> Self {
        Reader { begun: false, shutter: crate::ladder::MEASURED[4] }
    }
    pub fn calibrated(cal: &Calibration) -> Self {
        Reader { begun: false, shutter: (cal.value16(KeySet::SHUTTER) + 8) / 16 }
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
    /// Whether `first`, just read, is SHUTTER, for what must follow the finger (a horn): two more readings within a millisecond have to
    /// agree. For SHUTTER alone, and not for its end: a contact that bounces would be let go and pressed again. For both, the decoder.
    #[inline(always)]
    pub fn is_shutter(&mut self, first: u16) -> bool {
        // 254 read as 236 to 262 on the first camera (re/keys/README.md); with BACK 204 at most, with M 232
        (self.shutter - 18..=self.shutter + 8).contains(&first) && self.stays(first)
    }
    #[cold]
    fn stays(&mut self, first: u16) -> bool {
        (0..2).all(|_| {
            // 0.3 ms: on its way to another key's value, the ladder does not stand still
            self.pause(10);
            self.poll(); // started before the pause
            self.pause(4);
            self.poll().is_some_and(|v| v.abs_diff(first) <= 8)
        })
    }
    fn pause(&self, ticks: u32) {
        let t = Instant::now();
        while t.ticks_since() < ticks {}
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
pub fn next_reading(last: &mut Instant, _keys: &Keys) -> Option<u16> {
    if last.ticks_since() < 200 {
        return None;
    }
    *last = Instant::now();
    reading()
}

/// A raw reading of the ladder now, about 0.1 ms, the computer's presses included: for a program with its own rhythm or decoder.
pub fn reading() -> Option<u16> {
    jt5295::keys::read_ladder().map(crate::remote::ladder)
}
