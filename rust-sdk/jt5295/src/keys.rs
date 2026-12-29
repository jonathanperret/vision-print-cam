//! The seven keys, all on one resistor ladder (ADC channel 3), one at a time as the stock firmware reads them (0x02002cc4): a table of
//! values, each good to 29 counts. For several keys at once, a program takes the readings themselves ([`read_ladder`]).
//!
//! Written after `buttons.c` of matu6968's [appotech-sdk](https://github.com/matu6968/appotech-sdk), and this camera's firmware: MIT licence, ../../LICENSE-appotech-sdk.
use crate::{
    adc,
    global::Global,
    gpio::{Bank, Pin, Pull},
    service, time,
};

pub const CHANNEL: u32 = 3;
/// Ticks between two readings (5 ms), and for which a key must stay the same before it counts (20 ms).
const PERIOD: u32 = 164;
const SETTLE: u32 = 656;
const TOLERANCE: u16 = 29;

/// Names as printed on the camera. As you hold it, UP, DOWN and POWER are left of the screen, BACK, M and PRINT right of it, SHUTTER on top.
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
    /// The value the stock firmware expects for this key (its table at 0x02078894; measured values are within 16 of these).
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
    /// The key that gives this value.
    pub fn from_ladder(value: u16) -> Option<Key> {
        Key::ALL.into_iter().find(|k| k.ladder_centre().abs_diff(value) <= TOLERANCE)
    }
}

/// A key going down or up, and when it had been so for 20 ms.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct KeyEvent {
    pub key: Key,
    pub pressed: bool,
    pub ticks: u32,
}

#[derive(Clone, Copy, Debug)]
pub struct Info {
    /// The last value read, 0 to 1023 (1023: no key).
    pub adc: u16,
    /// Conversions that did not end.
    pub adc_timeouts: u32,
    /// Events lost because the program did not take them.
    pub events_dropped: u32,
}

const QUEUE: usize = 32;
struct State {
    on: bool,
    next: u32,
    /// What the last reading said, and since when.
    seen: Option<Key>,
    since: u32,
    held: Option<Key>,
    queue: [Option<KeyEvent>; QUEUE],
    head: usize,
    count: usize,
    info: Info,
}
impl State {
    fn push(&mut self, event: KeyEvent) {
        if self.count == QUEUE {
            self.pop();
            self.info.events_dropped += 1;
        }
        self.queue[(self.head + self.count) % QUEUE] = Some(event);
        self.count += 1;
    }
    fn pop(&mut self) -> Option<KeyEvent> {
        if self.count == 0 {
            return None;
        }
        let event = self.queue[self.head];
        self.head = (self.head + 1) % QUEUE;
        self.count -= 1;
        event
    }
}
static STATE: Global<State> = Global::new(State {
    on: false,
    next: 0,
    seen: None,
    since: 0,
    held: None,
    queue: [None; QUEUE],
    head: 0,
    count: 0,
    info: Info { adc: 1023, adc_timeouts: 0, events_dropped: 0 },
});

/// From here on [`service::poll`] reads the keys.
pub fn start() {
    if STATE.with(|s| core::mem::replace(&mut s.on, true)) {
        return;
    }
    // The stock driver does this too (0x020024dc). It also makes PE15 an input, which is left alone here.
    Pin::new(Bank::B, 1).input(Pull::None);
    let now = time::ticks();
    STATE.with(|s| (s.next, s.since) = (now, now));
    service::on_poll(poll);
}

/// Reads the ladder if 5 ms have passed. [`service::poll`] calls it; for a program that cannot call that, as between the printer's lines.
pub fn poll() {
    let now = time::ticks();
    if !STATE.with(|s| s.on && now.wrapping_sub(s.next) as i32 >= 0) || adc::held() {
        return;
    }
    let value = read_ladder();
    STATE.with(|s| {
        s.next = now.wrapping_add(PERIOD);
        let Some(value) = value else {
            s.info.adc_timeouts += 1;
            return;
        };
        s.info.adc = value;
        let key = Key::from_ladder(value);
        if key != s.seen {
            (s.seen, s.since) = (key, now);
        }
        if key != s.held && now.wrapping_sub(s.since) >= SETTLE {
            let before = core::mem::replace(&mut s.held, key);
            for (key, pressed) in [(before, false), (key, true)] {
                if let Some(key) = key {
                    s.push(KeyEvent { key, pressed, ticks: now });
                }
            }
        }
    })
}

/// The next event, the oldest first.
pub fn next_event() -> Option<KeyEvent> {
    STATE.with(State::pop)
}
/// The key that is down.
pub fn held() -> Option<Key> {
    STATE.with(|s| s.held)
}
pub fn info() -> Info {
    STATE.with(|s| s.info)
}

/// A reading of its own, now. Also without [`start`].
pub fn read_ladder() -> Option<u16> {
    adc::read(CHANNEL)
}
/// Whether POWER is down now. Also without [`start`].
pub fn power_held() -> bool {
    read_ladder().and_then(Key::from_ladder) == Some(Key::Power)
}
/// Waits until POWER has been up for 20 ms, 10 s at the most, with everything served. False if it is still down.
pub fn wait_for_release() -> bool {
    let start = time::ticks();
    let mut up_since = None;
    loop {
        let now = time::ticks();
        if power_held() {
            up_since = None;
        } else if now.wrapping_sub(*up_since.get_or_insert(now)) >= SETTLE {
            return true;
        }
        if now.wrapping_sub(start) >= 10 * time::HZ {
            return false;
        }
        time::delay_ms(2);
    }
}
