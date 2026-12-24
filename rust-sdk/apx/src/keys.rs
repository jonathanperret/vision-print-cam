//! The seven keys, all on one resistor ladder (ADC channel 3). Names as printed on the camera; positions as you hold it:
//! UP, DOWN and POWER left of the screen, BACK, M and PRINT right of it, SHUTTER on top.
use crate::sys;
use alloc::collections::VecDeque;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Key {
    Up,
    Down,
    Back,
    M,
    Shutter,
    Print,
    Power,
}

impl Key {
    pub const ALL: [Key; 7] = [Key::Up, Key::Down, Key::Back, Key::M, Key::Shutter, Key::Print, Key::Power];

    /// The SDK's flag for this key on this board (`boards/vision-211646/board.h`: BACK is the SDK's EXIT, M its MODE).
    pub const fn mask(self) -> u32 {
        match self {
            Key::Up => sys::apx_button_APX_BUTTON_UP,
            Key::Down => sys::apx_button_APX_BUTTON_DOWN,
            Key::Back => sys::apx_button_APX_BUTTON_EXIT,
            Key::M => sys::apx_button_APX_BUTTON_MODE,
            Key::Shutter => sys::apx_button_APX_BUTTON_SHUTTER,
            Key::Print => sys::apx_button_APX_BUTTON_PRINT,
            Key::Power => sys::apx_button_APX_BUTTON_POWER,
        }
    }
    pub const fn name(self) -> &'static str {
        match self {
            Key::Up => "UP",
            Key::Down => "DOWN",
            Key::Back => "BACK",
            Key::M => "M",
            Key::Shutter => "SHUTTER",
            Key::Print => "PRINT",
            Key::Power => "POWER",
        }
    }
    /// The ladder value the stock firmware expects for this key (its key table; measured values are within 16 of these).
    pub const fn ladder_centre(self) -> u16 {
        match self {
            Key::Power => 15,
            Key::Up => 132,
            Key::Shutter => 255,
            Key::Back => 514,
            Key::M => 712,
            Key::Print => 791,
            Key::Down => 921,
        }
    }
}

/// A key going down or up, with the tick at which the SDK saw it (after its 20 ms debounce).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct KeyEvent {
    pub key: Key,
    pub pressed: bool,
    pub ticks: u32,
}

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

/// The key ladder. Events come from the SDK's queue of 16; read them every frame or so.
pub struct Keys {
    pending: VecDeque<KeyEvent>,
}

impl Keys {
    pub(crate) fn new() -> Self {
        Keys { pending: VecDeque::with_capacity(16) }
    }

    /// The next key event, if any.
    pub fn next_event(&mut self) -> Option<KeyEvent> {
        if self.pending.is_empty() {
            let mut ev = sys::apx_button_event { ticks: 0, state: 0, pressed: 0, released: 0 };
            while unsafe { sys::apx_buttons_next(&mut ev) } != 0 {
                for key in Key::ALL {
                    if ev.released & key.mask() != 0 {
                        self.pending.push_back(KeyEvent { key, pressed: false, ticks: ev.ticks });
                    }
                    if ev.pressed & key.mask() != 0 {
                        self.pending.push_back(KeyEvent { key, pressed: true, ticks: ev.ticks });
                    }
                }
            }
        }
        // the computer's presses (crate::remote) after the camera's own
        #[cfg(feature = "usblink")]
        if self.pending.is_empty() {
            return crate::remote::next_event();
        }
        self.pending.pop_front()
    }

    /// Whether a key is down now (debounced).
    pub fn held(&self, key: Key) -> bool {
        self.info().state & key.mask() != 0
    }

    /// The last value read from the ladder, 0..1023 (1023 = no key).
    pub fn ladder(&self) -> u16 {
        self.info().adc
    }

    pub fn info(&self) -> sys::apx_buttons_info {
        let mut info = sys::apx_buttons_info { state: 0, raw_state: 0, adc_timeouts: 0, events_dropped: 0, adc: 0, power: 0, led: 0 };
        unsafe { sys::apx_buttons_get_info(&mut info) };
        #[cfg(feature = "usblink")]
        {
            let held = crate::remote::held();
            if held != 0 {
                for (i, key) in Key::ALL.into_iter().enumerate() {
                    if held & 1 << i != 0 {
                        info.state |= key.mask();
                        info.raw_state |= key.mask();
                    }
                }
                // and the ladder as these keys would pull it, for those who read it, unless a real key is down
                if info.adc >= 990 {
                    let keys = crate::ladder::KeySet(held);
                    info.adc = crate::ladder::Calibration::this_camera(crate::ladder::Wiring::OwnResistors).value16(keys) / 16;
                }
            }
        }
        info
    }
}

/// Reads the ladder to the end of a conversion (at most about 120 us). One takes several polls and is given up 5 ms after it starts, so
/// around work that keeps the CPU longer than that, polling now and then can miss every one of them.
pub(crate) fn read_through() {
    let start = crate::time::Instant::now();
    while start.ticks_since() < 4 {
        unsafe { sys::apx_buttons_poll() };
    }
}
