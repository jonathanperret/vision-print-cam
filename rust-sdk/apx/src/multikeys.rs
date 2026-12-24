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

/// SHUTTER found at once, for what must follow the finger (a horn): three readings within a millisecond are enough. It answers for SHUTTER
/// alone, and not for its end: a contact that bounces would be let go and pressed again. For both, the decoder.
pub fn shutter_now() -> bool {
    // read on this camera: 236 to 262 (re/keys/README.md); with BACK 204 at most, with M 232
    let at = || crate::keys::read_now().filter(|v| (236..=262).contains(v));
    let Some(first) = at() else { return false };
    (0..2).all(|_| {
        let t = Instant::now();
        while t.ticks_since() < 13 {} // 0.4 ms: on its way to another key's value, the ladder does not stand still
        at().is_some_and(|v| v.abs_diff(first) <= 8)
    })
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
