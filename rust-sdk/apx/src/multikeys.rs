//! [`ladder`](crate::ladder)'s decoder on the camera's key ladder. Beside [`Keys`], which goes on giving single-key events.
use crate::ladder::{Decoder, KeySet};
use crate::time::Instant;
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
    /// Whether `first`, just read, is SHUTTER, for what must follow the finger (a horn): two more readings within a millisecond have to
    /// agree. For SHUTTER alone, and not for its end: a contact that bounces would be let go and pressed again. For both, the decoder.
    #[inline(always)]
    pub fn is_shutter(&mut self, first: u16) -> bool {
        // read on this camera: 236 to 262 (re/keys/README.md); with BACK 204 at most, with M 232
        (236..=262).contains(&first) && self.stays(first)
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
