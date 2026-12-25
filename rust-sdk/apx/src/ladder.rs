//! Several keys at once from the one ladder value. Arithmetic only (no hardware, no `alloc`), so it is tested on the host: `../ladder-test`.
//!
//! What several keys together read is computed from the single values and the [`Wiring`]. **Measured on the camera on 2026-12-23** with
//! `../keymeasure` (`re/keys/README.md`): own resistors, all 15 pairs and 3 triples within 1.5 counts of the computed values. POWER was not
//! part of it. [`Calibration::with_measured`] can still replace a computed value.
//!
//! Many combinations look alike, so a program names the keys it wants ([`Decoder::new`]): the fewer, the farther apart their values. What
//! still looks alike is settled by history (the state that needs the fewest keys to change), and [`Decoder::sure`] says which keys
//! are down in every reading that fits.

/// A set of keys, bit n = key n of `Key::ALL`: UP, DOWN, BACK, M, SHUTTER, PRINT, POWER.
#[derive(Clone, Copy, PartialEq, Eq, Default, Debug)]
pub struct KeySet(pub u8);

impl KeySet {
    pub const NONE: KeySet = KeySet(0);
    pub const UP: KeySet = KeySet(1);
    pub const DOWN: KeySet = KeySet(2);
    pub const BACK: KeySet = KeySet(4);
    pub const M: KeySet = KeySet(8);
    pub const SHUTTER: KeySet = KeySet(16);
    pub const PRINT: KeySet = KeySet(32);
    pub const POWER: KeySet = KeySet(64);
    pub const ALL: KeySet = KeySet(127);
    /// Four keys whose pairs are at least 18 counts from every other state of the four (own resistors).
    pub const CLEAR_FOUR: KeySet = KeySet(2 | 4 | 8 | 32);

    pub const fn with(self, other: KeySet) -> KeySet {
        KeySet(self.0 | other.0)
    }
    pub const fn common(self, other: KeySet) -> KeySet {
        KeySet(self.0 & other.0)
    }
    pub const fn without(self, other: KeySet) -> KeySet {
        KeySet(self.0 & !other.0)
    }
    /// Whether every key of `other` is in it.
    pub const fn has(self, other: KeySet) -> bool {
        self.0 & other.0 == other.0
    }
    pub const fn count(self) -> u32 {
        self.0.count_ones()
    }
    pub const fn is_empty(self) -> bool {
        self.0 == 0
    }
}

/// How the keys are wired. **This camera: own resistors** (measured, 2026-12-23).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Wiring {
    /// Each key has its own resistor to ground: two keys read lower than either.
    OwnResistors,
    /// The keys tap one chain of resistors: the lowest key hides the others.
    Chain,
}

const FULL: u32 = 1023;
/// The seven single values read on this camera, in the order of [`KeySet`]'s bits: means of one second each (keymeasure, 2026-12-23), except
/// POWER (one reading of 2026-12-20).
pub const MEASURED: [u16; 7] = [131, 914, 514, 705, 254, 787, 6];

/// Values of the ladder, in sixteenths of a count.
#[derive(Clone, Copy, Debug)]
pub struct Calibration {
    /// In sixteenths too.
    single: [u16; 7],
    wiring: Wiring,
    measured: [(KeySet, u16); 32],
    n: usize,
}

impl Calibration {
    /// From the seven keys' values in whole counts, in the order of [`KeySet`]'s bits.
    pub const fn new(single: [u16; 7], wiring: Wiring) -> Self {
        let mut single16 = single;
        let mut i = 0;
        while i < 7 {
            single16[i] = single[i] * 16;
            i += 1;
        }
        Self::new16(single16, wiring)
    }
    /// The same in sixteenths of a count.
    pub const fn new16(single: [u16; 7], wiring: Wiring) -> Self {
        Calibration { single, wiring, measured: [(KeySet::NONE, 0); 32], n: 0 }
    }
    /// The first camera, to the tenth, with the two pairs that `../keycal` measures too (keymeasure, 2026-12-23): what a camera without a
    /// calibration of its own is taken for.
    pub const FIRST_CAMERA: Calibration = Self::new16([2102, 14621, 8221, 11280, 4069, 12592, 96], Wiring::OwnResistors)
        .with_measured16(KeySet(1 | 8), 1987)
        .with_measured16(KeySet(1 | 4), 1861);
    /// This camera's single keys.
    pub const fn this_camera(wiring: Wiring) -> Self {
        Self::new(MEASURED, wiring)
    }
    /// Uses a measured value for a combination instead of the prediction (at most 32; more are ignored).
    pub fn with_measured(self, keys: KeySet, value: u16) -> Self {
        self.with_measured16(keys, value * 16)
    }
    /// The same in sixteenths of a count.
    pub const fn with_measured16(mut self, keys: KeySet, value: u16) -> Self {
        if self.n < self.measured.len() {
            self.measured[self.n] = (keys, value);
            self.n += 1;
        }
        self
    }
    /// Whether these keys together were measured, not computed. The calibration file has UP with PRINT, and UP with DOWN, only for a camera on
    /// which they are clear of UP with M and of UP alone (`../keycal`): the decoders look for it only then.
    pub fn is_measured(&self, keys: KeySet) -> bool {
        self.measured[..self.n].iter().any(|m| m.0 == keys)
    }
    /// UP with DOWN, if it can be told from UP alone.
    pub fn up_down16(&self) -> Option<u16> {
        let keys = KeySet::UP.with(KeySet::DOWN);
        self.is_measured(keys).then(|| self.value16(keys))
    }
    /// UP with PRINT, if it can be told.
    pub fn up_print16(&self) -> Option<u16> {
        let keys = KeySet::UP.with(KeySet::PRINT);
        self.is_measured(keys).then(|| self.value16(keys))
    }
    /// What these keys together read, in sixteenths of a count.
    pub fn value16(&self, keys: KeySet) -> u16 {
        if let Some(&(_, v)) = self.measured[..self.n].iter().find(|m| m.0 == keys) {
            return v;
        }
        let mut lowest = FULL * 16;
        // conductances relative to the pull-up, 16.16
        let mut g = 1 << 16;
        for (i, &v) in self.single.iter().enumerate() {
            if keys.0 >> i & 1 != 0 {
                let v = (v as u32).clamp(16, FULL * 16);
                lowest = lowest.min(v);
                g += (FULL << 20) / v - (1 << 16);
            }
        }
        match self.wiring {
            Wiring::Chain => lowest as u16,
            Wiring::OwnResistors => (((FULL << 20) + g / 2) / g) as u16,
        }
    }
}

/// Where a camera's own calibration is kept on its card. `../keycal` writes it; [`crate::multikeys::calibration`] reads it.
pub const PATH: &str = "/KEYS.CFG";
/// The names in the file, in the order of [`KeySet`]'s bits.
const NAMES: [&str; 7] = ["UP", "DOWN", "BACK", "M", "SHUTTER", "PRINT", "POWER"];
/// A key farther than this from [`MEASURED`] is not believed: the nearest two keys are 82 counts apart.
pub const PLAUSIBLE: u16 = 40;
/// The same for keys held together, from the value computed from the single ones (1.5 at most on the first camera).
pub const PLAUSIBLE_TOGETHER16: u16 = 56;

impl Calibration {
    /// The text of [`PATH`]: a line `KEY=counts` or `KEY+KEY=counts` for each value, own resistors. `None` unless the six keys other than POWER
    /// are there with values that can be true; a combination that cannot is left out, and so computed.
    pub fn parse(text: &str) -> Option<Calibration> {
        let lines = || {
            text.lines().filter_map(|l| {
                let (names, value) = l.split_once('=')?;
                let mut keys = KeySet::NONE;
                for name in names.split('+') {
                    let i = NAMES.iter().position(|n| n.eq_ignore_ascii_case(name.trim()))?;
                    keys = keys.with(KeySet(1 << i));
                }
                Some((keys, counts16(value.trim())?))
            })
        };
        let mut single = MEASURED.map(|v| v * 16);
        let mut found = KeySet::POWER;
        for (keys, v) in lines().filter(|l| l.0.count() == 1) {
            let i = keys.0.trailing_zeros() as usize;
            if v.abs_diff(MEASURED[i] * 16) > PLAUSIBLE * 16 {
                return None;
            }
            single[i] = v;
            found = found.with(keys);
        }
        if found != KeySet::ALL {
            return None;
        }
        let computed = Calibration::new16(single, Wiring::OwnResistors);
        let mut c = computed;
        for (keys, v) in lines().filter(|l| l.0.count() > 1 && computed.value16(l.0).abs_diff(l.1) <= PLAUSIBLE_TOGETHER16) {
            c = c.with_measured16(keys, v);
        }
        Some(c)
    }
}
/// `131` or `131.4`, up to 1023, in sixteenths.
fn counts16(s: &str) -> Option<u16> {
    let (whole, tenths) = s.split_once('.').unwrap_or((s, "0"));
    let whole = whole.parse::<u16>().ok().filter(|&n| n <= FULL as u16)?;
    let tenths = tenths.parse::<u16>().ok().filter(|&n| n < 10)?;
    Some(whole * 16 + (tenths * 16 + 5) / 10)
}
/// What [`Calibration::parse`] reads.
impl core::fmt::Display for Calibration {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        let mut line = |keys: KeySet, v: u16| {
            let mut plus = "";
            for (_, name) in NAMES.iter().enumerate().filter(|(i, _)| keys.0 >> i & 1 != 0) {
                write!(f, "{plus}{name}")?;
                plus = "+";
            }
            let t = (v as u32 * 10 + 8) / 16;
            writeln!(f, "={}.{}", t / 10, t % 10)
        };
        for (i, &v) in self.single.iter().enumerate() {
            line(KeySet(1 << i), v)?;
        }
        self.measured[..self.n].iter().try_for_each(|&(keys, v)| line(keys, v))
    }
}

/// Numbers of the decoder, in counts unless said. Measured noise: a held key's readings span 3 to 7 counts
/// in one second.
#[derive(Clone, Copy, Debug)]
pub struct Rules {
    /// Readings that must agree before they count (one every 6 ms or so).
    pub settle: u8,
    /// How far apart they may be.
    pub spread: u16,
    /// Farther than this from every state: nothing changes.
    pub tolerance: u16,
    /// What one more key changing weighs, in sixteenths of a count.
    pub toggle16: u16,
    /// How much better another state must be than the present one, in sixteenths.
    pub stay16: u16,
    /// States this close to the best one are held possible ([`Decoder::sure`]).
    pub doubt: u16,
}
impl Rules {
    pub const DEFAULT: Rules = Rules { settle: 3, spread: 8, tolerance: 14, toggle16: 24, stay16: 32, doubt: 4 };
}

const STATES: usize = 64; // up to three of seven keys
const WINDOW: usize = 8;

/// Turns ladder readings into sets of keys.
pub struct Decoder {
    states: [(u16, KeySet); STATES],
    n: usize,
    rules: Rules,
    window: [u16; WINDOW],
    seen: usize,
    now: KeySet,
    sure: KeySet,
    unknown: bool,
}

impl Decoder {
    /// `keys`: the ones the program uses (others pressed are read as the nearest thing among these, or as nothing). `most`: how many at
    /// once, 1 to 3.
    pub fn new(cal: &Calibration, keys: KeySet, most: u32, rules: Rules) -> Self {
        let mut d = Decoder {
            states: [(0, KeySet::NONE); STATES],
            n: 0,
            rules,
            window: [0; WINDOW],
            seen: 0,
            now: KeySet::NONE,
            sure: KeySet::NONE,
            unknown: false,
        };
        d.rules.settle = rules.settle.clamp(1, WINDOW as u8);
        for bits in 0..=KeySet::ALL.0 {
            let set = KeySet(bits);
            if keys.has(set) && set.count() <= most.min(3) {
                d.states[d.n] = (cal.value16(set), set);
                d.n += 1;
            }
        }
        d
    }

    /// One reading, 0..1023. Returns the keys when they changed.
    pub fn feed(&mut self, raw: u16) -> Option<KeySet> {
        let settle = self.rules.settle as usize;
        self.window.copy_within(1..settle, 0);
        self.window[settle - 1] = raw;
        self.seen += 1;
        if self.seen < settle {
            return None;
        }
        let w = &self.window[..settle];
        let (lo, hi) = w.iter().fold((u16::MAX, 0), |(l, h), &v| (l.min(v), h.max(v)));
        if hi - lo > self.rules.spread {
            return None; // a key is on its way down or up
        }
        let value = w.iter().map(|&v| v as u32).sum::<u32>() * 16 / settle as u32;
        self.decide(value as u16)
    }

    fn decide(&mut self, value: u16) -> Option<KeySet> {
        let states = &self.states[..self.n];
        let distance = |s: &(u16, KeySet)| s.0.abs_diff(value) as u32;
        let nearest = states.iter().map(distance).min().unwrap_or(u32::MAX);
        self.unknown = nearest > self.rules.tolerance as u32 * 16;
        if self.unknown {
            return None;
        }
        let cost = |s: &(u16, KeySet)| {
            let changes = (s.1.0 ^ self.now.0).count_ones();
            distance(s) + if changes == 0 { 0 } else { self.rules.stay16 as u32 + changes * self.rules.toggle16 as u32 }
        };
        let mut best = states[0];
        for s in states {
            if cost(s) < cost(&best) {
                best = *s;
            }
        }
        let doubt = nearest + self.rules.doubt as u32 * 16;
        self.sure = states.iter().filter(|s| distance(s) <= doubt).fold(best.1, |a, s| a.common(s.1));
        if best.1 == self.now {
            return None;
        }
        self.now = best.1;
        Some(best.1)
    }

    /// The keys down now, best guess.
    pub fn keys(&self) -> KeySet {
        self.now
    }
    /// The keys that are down in every combination that fits the reading.
    pub fn sure(&self) -> KeySet {
        self.sure
    }
    /// The last settled reading fits no combination of the keys asked for.
    pub fn unknown(&self) -> bool {
        self.unknown
    }
    /// The distance in sixteenths of a count between the two closest states with different values, and those states: how good a choice of
    /// keys is.
    pub fn closest(&self) -> (u16, KeySet, KeySet) {
        let mut best = (u16::MAX, KeySet::NONE, KeySet::NONE);
        for (i, a) in self.states[..self.n].iter().enumerate() {
            for b in &self.states[..i] {
                let d = a.0.abs_diff(b.0);
                if d < best.0 {
                    best = (d, a.1, b.1);
                }
            }
        }
        best
    }
}
