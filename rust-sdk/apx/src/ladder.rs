//! Several keys at once from the one ladder value. Arithmetic only (no hardware, no `alloc`), so it is tested on the host: `../ladder-test`.
//!
//! What several keys together read is computed from the single values and the [`Wiring`]. **Measured on the camera on 2026-12-23** with
//! `../keymeasure` (`re/keys/README.md`): own resistors, all 15 pairs and 3 triples within 1.5 counts of the computed values. POWER was not
//! part of it. [`Calibration::with_measured`] can still replace a computed value.
//!
//! Which keys a reading means is decided in one place, for every program: [`crate::decoder`].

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
    /// The first camera, to the tenth, with the two pairs that [`crate::calibrator`] measures too (keymeasure, 2026-12-23): what a camera without a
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
    /// which they are clear of UP with M and of UP alone ([`crate::calibrator`]): [`crate::decoder`] looks for it only then.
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

/// Where a camera's own calibration is kept on its card. The camera application's settings write it; [`crate::multikeys::calibration`] reads it.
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
