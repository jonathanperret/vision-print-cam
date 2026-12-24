//! The seven keys, all on one resistor ladder. The driver is [`jt5295::keys`].
use jt5295::keys;
pub use jt5295::keys::{Info, Key, KeyEvent};

/// UP and DOWN going on while held: the key again after 0.4 s, then at the program's pace. One short press is the event alone.
/// Fed from the events, not the driver's state: that can change before the event is read, and one press would then count twice.
#[derive(Default)]
pub struct Repeat {
    /// The key held, since when (its press or last repeat), and how many repeats so far.
    held: Option<(Key, crate::time::Instant, u32)>,
}

impl Repeat {
    pub const fn new() -> Repeat {
        Repeat { held: None }
    }
    /// Every event goes here. Any other key ends the repeating.
    pub fn event(&mut self, e: &KeyEvent) {
        if e.pressed {
            self.held = matches!(e.key, Key::Up | Key::Down).then(|| (e.key, crate::time::Instant::now(), 0));
        } else if self.held.is_some_and(|(key, ..)| key == e.key) {
            self.held = None;
        }
    }
    /// Whether UP or DOWN is down.
    pub fn held(&self) -> bool {
        self.held.is_some()
    }
    /// The held key when its next step is due: call it often. `period` gives the milliseconds after repeat `n` (1 is the first).
    pub fn poll(&mut self, period: impl Fn(u32) -> u32) -> Option<Key> {
        let (key, since, n) = self.held?;
        if since.ms_since() < if n == 0 { 400 } else { period(n) } {
            return None;
        }
        self.held = Some((key, crate::time::Instant::now(), n + 1));
        Some(key)
    }
}

/// The keys, one at a time. The driver keeps the last 32 events; read them every frame or so.
pub struct Keys(());

impl Keys {
    pub(crate) fn new() -> Self {
        Keys(())
    }

    /// The next key event, if any.
    pub fn next_event(&mut self) -> Option<KeyEvent> {
        // the computer's presses (crate::remote) after the camera's own
        keys::next_event().or_else(crate::remote::next_event)
    }

    /// Whether a key is down now (debounced).
    pub fn held(&self, key: Key) -> bool {
        keys::held() == Some(key) || crate::remote::held().has(crate::ladder::KeySet::of(key))
    }

    /// The last value read from the ladder, 0..1023 (1023 = no key).
    pub fn ladder(&self) -> u16 {
        self.info().adc
    }

    pub fn info(&self) -> Info {
        let mut info = keys::info();
        info.adc = crate::remote::ladder(info.adc);
        info
    }
}
