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

/// The next raw reading of the ladder, when 6 ms have passed since `last` (the SDK starts one every 5 ms).
pub fn next_reading(last: &mut Instant, keys: &Keys) -> Option<u16> {
    if last.ticks_since() < 200 {
        return None;
    }
    *last = Instant::now();
    crate::keys::read_through();
    Some(keys.ladder()).filter(|&v| v <= 1023) // ffff after a conversion that did not end
}
