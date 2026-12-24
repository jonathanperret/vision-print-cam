//! [`ladder`](crate::ladder)'s decoder on the camera's key ladder. Beside [`Keys`], which goes on giving single-key events.
use crate::ladder::{Decoder, KeySet};
use crate::time::Instant;
use crate::{Key, Keys};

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
/// instruction cache some microseconds. From the first poll until [`stop`](Self::stop) the converter is held: the keys' driver finds no
/// more events, and the printer cannot read its temperature.
pub struct Reader {
    begun: bool,
}
const BUTTONS: u32 = 1; // adc.h, APX_ADC_BUTTONS
const LADDER: u32 = 3;
/// The converter, as in the SDK's adc.c: channel, start (bit 7), busy (bit 6); result.
const CONTROL: u32 = 0x9170;
const RESULT: u32 = 0x9178;

impl Reader {
    pub const fn new() -> Self {
        Reader { begun: false }
    }
    #[inline(always)]
    pub fn poll(&mut self) -> Option<u16> {
        use crate::spr::{read, write};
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
        // SAFETY: the SDK's own call. It fails while a reading of the driver's is under way.
        self.begun = unsafe { crate::sys::apx_adc_begin(BUTTONS, LADDER) } == 0;
        if self.begun {
            let t = Instant::now();
            while t.ticks_since() < 2 {} // for the channel to settle, as the SDK does
            crate::spr::set(CONTROL, 0x80);
        }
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
    /// Ends the reading under way and leaves the converter free.
    pub fn stop(&mut self) {
        let mut value = 0;
        // (the SDK has it end, or gives it up, within 5 ms of `begin`)
        while self.begun && unsafe { crate::sys::apx_adc_result(BUTTONS, &mut value) } == 0 {}
        self.begun = false;
    }
}

/// The next raw reading of the ladder, when 6 ms have passed since `last` (the SDK starts one every 5 ms).
pub fn next_reading(last: &mut Instant, keys: &Keys) -> Option<u16> {
    if last.ticks_since() < 200 {
        return None;
    }
    *last = Instant::now();
    crate::keys::read_through();
    Some(keys.ladder()).filter(|&v| v <= 1023) // ffff after a conversion that did not end
}
