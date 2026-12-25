//! Measures the keys of the camera at hand: asks for each, then for the pairs beside UP that a few counts tell apart, and gives the
//! [`Calibration`]. No drawing, no card and no clock: a program ([`../keycal`](../../keycal), the camera application's settings) gives it a reading of
//! the ladder every 6 ms or so and shows what it asks for. Tested in `../ladder-test`.
use crate::ladder::{Calibration, KeySet, MEASURED, PLAUSIBLE, PLAUSIBLE_TOGETHER16, Wiring};

/// Above this no key is down (DOWN, the highest, reads 914).
pub const IDLE: u16 = 980;
/// Readings looked at to say that the finger is steady (about 0.1 s), and how far apart they may be.
const WINDOW: usize = 16;
const STEADY: u16 = 8;
const SETTLE_MS: u32 = 300;
const RECORD_MS: u32 = 1000;
/// A pair not found this long after it is first pressed (some key down) is computed from the single keys.
const PAIR_MS: u32 = 30_000;
/// UP with PRINT is kept only if it stays this far above UP with M, and UP with DOWN if it does above those and below UP alone, in sums of
/// four readings, which is what the decoder looks at: one count. Else a game would turn when PRINT is pressed, or brake for nothing. On the
/// first camera the two overlap; on the second, 126 and 128, with a 127 now and then.
const CLEAR: u16 = 4;

const UP: KeySet = KeySet::UP;
pub const SINGLE: [KeySet; 6] = [KeySet::UP, KeySet::DOWN, KeySet::BACK, KeySet::M, KeySet::PRINT, KeySet::SHUTTER];
/// Each with UP.
pub const PAIRS: [KeySet; 4] = [KeySet::M, KeySet::BACK, KeySet::PRINT, KeySet::DOWN];
pub const STEPS: usize = SINGLE.len() + PAIRS.len();

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Pair {
    Measured,
    /// Not found in time.
    Computed,
    /// Measured, and too near another: not in the calibration.
    Unclear,
}

/// What a step came to, in sixteenths.
#[derive(Clone, Copy, Debug)]
pub enum Step {
    Measured { mean: u16, expected: u16, low: u16, high: u16, readings: u32, unclear: bool },
    NotFound { last: u16, expected: u16 },
}

pub struct Calibrator {
    step: usize,
    single: [u16; 7],
    cal: Calibration,
    pairs: [Pair; PAIRS.len()],
    /// The lowest sum of four of UP alone, and the highest of the pairs measured below it.
    up_low: u16,
    highest: Option<u16>,
    /// What the key of the step before read, in whole counts: it may still be down, and nothing is said of it.
    before: u16,
    left: bool,
    pressed: Option<u32>,
    window: [u16; WINDOW],
    n: usize,
    /// Since when the reading is steady and likely; then sum, count, lowest and highest of what is recorded, and those of the sums of four.
    steady: Option<u32>,
    sum: u32,
    count: u32,
    range: (u16, u16),
    range4: (u16, u16),
    done: u32,
    odd: bool,
}

impl Calibrator {
    #[allow(clippy::new_without_default)]
    pub fn new() -> Self {
        let single = MEASURED.map(|v| v * 16);
        Calibrator {
            step: 0, single, cal: Calibration::new16(single, Wiring::OwnResistors), pairs: [Pair::Computed; PAIRS.len()], up_low: 0, highest: None,
            before: 1023, left: false, pressed: None, window: [0; WINDOW], n: 0, steady: None, sum: 0, count: 0, range: (u16::MAX, 0), range4: (u16::MAX, 0),
            done: 0, odd: false,
        }
    }
    /// 0 to [`STEPS`]: then it is finished.
    pub fn step(&self) -> usize {
        self.step
    }
    pub fn finished(&self) -> bool {
        self.step == STEPS
    }
    /// The keys to hold now.
    pub fn keys(&self) -> KeySet {
        match self.step {
            i if i < SINGLE.len() => SINGLE[i],
            i if i < STEPS => UP.with(PAIRS[i - SINGLE.len()]),
            _ => KeySet::NONE,
        }
    }
    /// How far this step is, in thousandths.
    pub fn done(&self) -> u32 {
        self.done
    }
    /// Something else than what is asked for is held.
    pub fn odd(&self) -> bool {
        self.odd
    }
    pub fn calibration(&self) -> Calibration {
        self.cal
    }
    /// What became of [`PAIRS`].
    pub fn pairs(&self) -> [Pair; PAIRS.len()] {
        self.pairs
    }

    fn expected(&self) -> (u16, u16) {
        let keys = self.keys();
        if self.step < SINGLE.len() {
            (MEASURED[keys.0.trailing_zeros() as usize] * 16, PLAUSIBLE * 16)
        } else {
            // UP alone is 2 counts above UP with DOWN, and UP with PRINT 3 below: neither may be taken for it. From the single keys, not from pairs.
            let computed = Calibration::new16(self.single, Wiring::OwnResistors);
            (computed.value16(keys), if keys.has(KeySet::DOWN) { 19 } else { PLAUSIBLE_TOGETHER16 })
        }
    }

    /// One reading, and the time in ms. What the step came to when it ends.
    pub fn feed(&mut self, raw: u16, ms: u32) -> Option<Step> {
        if self.finished() {
            return None;
        }
        let (expected, tolerance) = self.expected();
        self.window[self.n % WINDOW] = raw;
        self.n += 1;
        let full = self.n >= WINDOW;
        self.left |= full && raw.abs_diff(self.before) > 4;
        if self.left && raw <= IDLE {
            self.pressed.get_or_insert(ms);
        }
        let (low, high) = self.window.iter().fold((u16::MAX, 0), |(l, h), &v| (l.min(v), h.max(v)));
        let still = full && high <= IDLE && high - low <= STEADY;
        let mean = (self.window.iter().map(|&v| v as u32).sum::<u32>() * 16 / WINDOW as u32) as u16;
        let likely = mean.abs_diff(expected) <= tolerance;
        self.odd = self.left && still && !likely;
        let since = if still && likely { ms.wrapping_sub(*self.steady.get_or_insert(ms)) } else { 0 };
        if !(still && likely) {
            self.steady = None;
            (self.sum, self.count, self.range, self.range4) = (0, 0, (u16::MAX, 0), (u16::MAX, 0));
        } else if since >= SETTLE_MS {
            self.sum += raw as u32;
            self.count += 1;
            let four = (1..=4).map(|i| self.window[(self.n - i) % WINDOW]).sum::<u16>();
            self.range = (self.range.0.min(raw), self.range.1.max(raw));
            self.range4 = (self.range4.0.min(four), self.range4.1.max(four));
        }
        self.done = (since * 1000 / (SETTLE_MS + RECORD_MS)).min(1000);
        let step = if since >= SETTLE_MS + RECORD_MS && self.count > 0 {
            let mean = ((self.sum * 16 + self.count / 2) / self.count) as u16;
            let unclear = self.keep(mean);
            Step::Measured { mean, expected, low: self.range.0, high: self.range.1, readings: self.count, unclear }
        } else if self.step >= SINGLE.len() && self.steady.is_none() && self.pressed.is_some_and(|t| ms.wrapping_sub(t) > PAIR_MS) {
            Step::NotFound { last: mean, expected }
        } else {
            return None;
        };
        if let Step::Measured { mean, .. } = step {
            self.before = (mean + 8) / 16;
        }
        self.step += 1;
        (self.left, self.pressed, self.n, self.steady, self.done, self.odd) = (false, None, 0, None, 0, false);
        (self.sum, self.count, self.range, self.range4) = (0, 0, (u16::MAX, 0), (u16::MAX, 0));
        Some(step)
    }

    /// Whether it was too near another to be kept.
    fn keep(&mut self, mean: u16) -> bool {
        let keys = self.keys();
        if self.step < SINGLE.len() {
            self.single[keys.0.trailing_zeros() as usize] = mean;
            self.cal = Calibration::new16(self.single, Wiring::OwnResistors);
            if keys == UP {
                self.up_low = self.range4.0;
            }
            return false;
        }
        let i = self.step - SINGLE.len();
        let (low, high) = self.range4;
        // PRINT and DOWN are close to what was measured below them, and DOWN to UP alone
        if matches!(PAIRS[i], KeySet::PRINT | KeySet::DOWN) {
            let Some(below) = self.highest else { return false }; // nothing to compare it with: as if not measured
            if low < below + CLEAR || high + CLEAR > self.up_low {
                self.pairs[i] = Pair::Unclear;
                self.highest = Some(below.max(high));
                return true;
            }
        }
        if PAIRS[i] != KeySet::BACK {
            self.highest = Some(high);
        }
        self.cal = self.cal.with_measured16(keys, mean);
        self.pairs[i] = Pair::Measured;
        false
    }
}
