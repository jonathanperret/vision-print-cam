//! Which keys are down, several at once: the one place where it is decided, for every program. From bursts of readings.
//! Arithmetic only, tested in `../ladder-test`; [`crate::multikeys::HeldKeys`] takes the readings.
//!
//! Told apart: every pair (DOWN and PRINT beside UP only if the camera's calibration has them), and of three keys all those without UP,
//! UP and SHUTTER with BACK or M, and, if the calibration has both DOWN and PRINT beside UP, UP with any two of BACK, M, PRINT and DOWN but
//! PRINT and DOWN. Not told: those (they read what UP and M do), UP and SHUTTER with DOWN or PRINT, and anything beside POWER, which hides
//! all the others. DOWN, SHUTTER and PRINT read nearly what SHUTTER and M do: what was down before decides.
//!
//! With UP, the limits between two combinations were chosen on the first camera, where they worked for DOOM (2026-12-24). On another they are put at the same
//! place between what its calibration says those two read.
use crate::ladder::{Calibration, KeySet};

/// Readings in a burst.
pub const BURST: usize = 4;
/// Two bursts are added before they are looked at: values here are in eighths of a count.
const COUNT: u32 = 8;

const UP: KeySet = KeySet::UP;
const DOWN: KeySet = KeySet::DOWN;
const BACK: KeySet = KeySet::BACK;
const M: KeySet = KeySet::M;
const SHUTTER: KeySet = KeySet::SHUTTER;
const PRINT: KeySet = KeySet::PRINT;

/// Every combination of up to three keys without UP and POWER; the nearest is taken.
const WITHOUT_UP: [KeySet; 26] = [
    SHUTTER.with(BACK).with(M), SHUTTER.with(BACK).with(PRINT), SHUTTER.with(BACK).with(DOWN), SHUTTER.with(BACK), SHUTTER.with(M).with(PRINT),
    SHUTTER.with(M).with(DOWN), SHUTTER.with(M), SHUTTER.with(PRINT).with(DOWN), SHUTTER.with(PRINT), SHUTTER.with(DOWN), SHUTTER,
    BACK.with(M).with(PRINT), BACK.with(M).with(DOWN), BACK.with(M), BACK.with(PRINT).with(DOWN), BACK.with(PRINT), BACK.with(DOWN), BACK,
    M.with(PRINT).with(DOWN), M.with(PRINT), M.with(DOWN), M, PRINT.with(DOWN), PRINT, DOWN,
    KeySet::NONE,
];
/// UP with none, one or two of the others, 1.8 counts apart at least on the second camera; the nearest is taken, on a camera steady enough for it.
const WITH_UP: [KeySet; 10] = [
    UP, UP.with(DOWN), UP.with(PRINT), UP.with(M), UP.with(M).with(DOWN), UP.with(M).with(PRINT), UP.with(BACK), UP.with(BACK).with(DOWN),
    UP.with(BACK).with(PRINT), UP.with(BACK).with(M),
];
/// What one more key changing weighs against the distance: one count and a half.
const CHANGE: u32 = 12;

/// The limits, in eighths of a count.
#[derive(Clone, Copy)]
struct Limits {
    /// Below it UP and SHUTTER; from there to `up_end` UP; above it no UP.
    both_end: u32,
    up_end: u32,
    /// The turn beside UP and SHUTTER: below the first it is BACK, below the second M. Then the first while BACK is held, and while M is; the
    /// second while M is.
    both: [u32; 5],
    /// Beside UP: BACK, M, and M while it is held.
    up: [u32; 3],
    /// PRINT beside UP, if it can be told: from the first (then M is below it) to the second.
    up_print: Option<[u32; 2]>,
    /// DOWN beside UP, the same.
    up_down: Option<[u32; 2]>,
    /// What [`WITH_UP`] reads, if the calibration has PRINT and DOWN beside UP: it is used in place of the three above.
    with_up: Option<[u32; WITH_UP.len()]>,
    up_alone: u32,
    /// From here up SHUTTER is alone.
    shutter_alone: u32,
    without_up: [u32; WITHOUT_UP.len()],
}

impl Limits {
    fn new(cal: &Calibration) -> Limits {
        // `limit`, in hundredths of a count, lies between (or near) `a` and `b` on the first camera
        let place = |limit: i32, a: KeySet, b: KeySet| {
            let first = Calibration::FIRST_CAMERA;
            let (a1, b1) = (first.value16(a) as i32, first.value16(b) as i32);
            let (a2, b2) = (cal.value16(a) as i32, cal.value16(b) as i32);
            // in hundredths of a sixteenth; then eighths of a count
            ((a2 * 100 + (limit * 16 - a1 * 100) * (b2 - a2) / (b1 - a1) + 100) / 200) as u32
        };
        let both = UP.with(SHUTTER);
        let (up_back, up_m) = (UP.with(BACK), UP.with(M));
        let (both_back, both_m) = (both.with(BACK), both.with(M));
        Limits {
            both_end: place(105_00, both, up_back),
            up_end: place(158_00, UP, WITHOUT_UP[0]),
            both: [
                place(88_75, both_back, both_m), place(92_00, both_m, both), place(89_50, both_back, both_m), place(88_00, both_back, both_m),
                place(93_00, both_m, both),
            ],
            up: [place(120_50, up_back, up_m), place(125_25, up_m, UP), place(126_00, up_m, UP)],
            up_print: cal.up_print16().map(|print| {
                let (m, print, up) = (cal.value16(up_m) as u32 / 2, print as u32 / 2, cal.value16(UP) as u32 / 2);
                // DOWN beside UP reads 2 counts below UP alone
                [(m + print) / 2, (print + cal.up_down16().map_or(up - 2 * COUNT, |v| v as u32 / 2)) / 2]
            }),
            up_down: cal.up_down16().map(|down| {
                let (down, up) = (down as u32 / 2, cal.value16(UP) as u32 / 2);
                [cal.up_print16().map_or(down - COUNT, |print| (print as u32 / 2 + down) / 2), (down + up) / 2]
            }),
            with_up: (cal.up_print16().is_some() && cal.up_down16().is_some()).then(|| WITH_UP.map(|keys| cal.value16(keys) as u32 / 2)),
            up_alone: place(130_00, up_m, UP),
            shutter_alone: place(251_50, SHUTTER.with(DOWN), SHUTTER),
            without_up: WITHOUT_UP.map(|keys| cal.value16(keys) as u32 / 2),
        }
    }
}

/// How far past a limit a value has to be to count at once, in eighths of a count; nearer, the same keys have to be found [`AGAIN`] times in a row.
const CLEAR: u32 = 5;
const AGAIN: u8 = 4;

pub struct Decoder {
    cal: Calibration,
    limits: Limits,
    keys: KeySet,
    /// What `keys` read by the calibration, in eighths of a count.
    expected: u32,
    /// Found near a limit, and how many times in a row.
    maybe: (KeySet, u8),
    /// The sum of the burst before.
    last: Option<u32>,
    /// The last burst did not agree with itself or with the one before.
    moving: bool,
    /// How far apart the readings of that burst were.
    last_spread: u16,
    /// UP alone has read its usual value: only then are the 7 counts to UP and M believed.
    up_seen: bool,
    /// The same for SHUTTER alone, during this press: DOWN is 7 counts below.
    shutter_seen: bool,
}

impl Decoder {
    pub fn new(cal: &Calibration) -> Self {
        Decoder { cal: *cal, limits: Limits::new(cal), keys: KeySet::NONE, expected: 1023 * COUNT, maybe: (KeySet::NONE, 0), last: None, moving: false, last_spread: 0, up_seen: false, shutter_seen: false }
    }
    /// Other values from now on; the keys down stay.
    pub fn calibrate(&mut self, cal: &Calibration) {
        *self = Decoder { keys: self.keys, expected: cal.value16(self.keys) as u32 / 2, ..Self::new(cal) };
    }
    /// The keys down, by the last burst.
    pub fn keys(&self) -> KeySet {
        self.keys
    }
    /// Whether another burst is wanted soon, to confirm a change.
    pub fn moving(&self) -> bool {
        self.moving
    }
    /// One burst: two in a row have to agree, so that a contact on its way down or up is not taken for another key. That lasts 0.3 ms at most
    /// (108 presses and releases on the second camera, re/keys/settling.csv), so half a millisecond between two is enough. Returns the keys down.
    pub fn feed(&mut self, burst: [u16; BURST]) -> KeySet {
        let (low, high) = burst.iter().fold((u16::MAX, 0), |(l, h), &v| (l.min(v), h.max(v)));
        self.moving = true;
        if high - low > 8 {
            self.last = None;
            return self.keys;
        }
        let last_spread = core::mem::replace(&mut self.last_spread, high - low);
        let sum = burst.iter().map(|&v| v as u32).sum::<u32>();
        if let Some(before) = self.last.replace(sum)
            && sum.abs_diff(before) <= 5 * BURST as u32
        {
            self.moving = false;
            let steady = high - low <= 2 && last_spread <= 2 && sum.abs_diff(before) <= BURST as u32;
            self.settle(sum + before, steady);
        }
        self.keys
    }

    fn settle(&mut self, v: u32, steady: bool) {
        let found = self.decode(v, steady);
        if found == self.keys {
            self.maybe.1 = 0;
            return;
        }
        // would it still be found a little nearer to what is held now?
        let nearer = if v < self.expected { (v + CLEAR).min(self.expected) } else { v.saturating_sub(CLEAR).max(self.expected) };
        if self.decode(nearer, steady) == self.keys {
            self.maybe = (found, if self.maybe.0 == found { self.maybe.1 + 1 } else { 1 });
            if self.maybe.1 < AGAIN {
                return;
            }
        }
        self.maybe.1 = 0;
        self.keys = found;
        self.expected = self.cal.value16(found) as u32 / 2;
    }

    /// `steady`: the two bursts are within a count or two, so nothing is on its way.
    fn decode(&mut self, v: u32, steady: bool) -> KeySet {
        let l = &self.limits;
        let turn = |back: u32, m: u32| if v < back { BACK } else if v < m { M } else { KeySet::NONE };
        if v < 40 * COUNT {
            return KeySet::POWER;
        }
        if v < l.both_end {
            // a turn already found holds on a little
            let (back, m) = match self.keys.common(BACK.with(M)) {
                BACK => (l.both[2], l.both[1]),
                M => (l.both[3], l.both[4]),
                _ => (l.both[0], l.both[1]),
            };
            return UP.with(SHUTTER).with(turn(back, m));
        }
        if v < l.up_end {
            self.up_seen |= v >= l.up_alone;
            if let Some(values) = &l.with_up {
                let nearest = (0..WITH_UP.len()).min_by_key(|&i| values[i].abs_diff(v)).unwrap_or(0);
                let found = WITH_UP[nearest];
                return if found == UP || found == UP.with(BACK) || found == UP.with(M) && self.up_seen {
                    found
                } else if !steady && self.keys.has(UP) && !self.keys.has(SHUTTER) {
                    self.keys // on its way from one to another
                } else if steady && self.up_seen {
                    found
                } else {
                    UP
                };
            }
            // the key already found holds on a quarter of a count
            let from_print = l.up_print.map(|[from, _]| if self.keys.has(PRINT) { from - 2 } else if self.keys.has(M) { from + 2 } else { from });
            let print = from_print.is_some_and(|from| v >= from) && l.up_print.is_some_and(|[_, end]| v < end);
            let down = l.up_down.is_some_and(|[from, end]| v >= from && v < if self.keys.has(DOWN) { end + 2 } else { end });
            if print || down {
                // the value of UP and M passes here on its way back to UP
                return if !steady && self.keys.has(UP) && !self.keys.has(SHUTTER) {
                    self.keys
                } else if steady && self.up_seen {
                    UP.with(if print { PRINT } else { DOWN })
                } else {
                    UP
                };
            }
            if let Some(from) = from_print {
                let turn = if v < from { turn(l.up[0], from) } else { KeySet::NONE };
                return if turn == M && !self.up_seen { UP } else { UP.with(turn) };
            }
            let turn = turn(l.up[0], if self.keys.has(M) { l.up[2] } else { l.up[1] });
            return if turn == M && !self.up_seen { UP } else { UP.with(turn) };
        }
        if !self.keys.has(SHUTTER) {
            self.shutter_seen = false;
        }
        let far = |i: usize| l.without_up[i].abs_diff(v);
        // of two that fit, the one that needs fewer keys to change
        let cost = |&i: &usize| far(i) + CHANGE * WITHOUT_UP[i].without(self.keys).with(self.keys.without(WITHOUT_UP[i])).count();
        let nearest = (0..WITHOUT_UP.len()).min_by_key(cost).unwrap_or(0);
        if far(nearest) > 14 * COUNT {
            return self.keys; // fits nothing: no change
        }
        let found = WITHOUT_UP[nearest];
        self.shutter_seen |= found == SHUTTER && v >= l.shutter_alone;
        if found == SHUTTER.with(DOWN) && !self.shutter_seen && !self.keys.has(DOWN) { SHUTTER } else { found }
    }
}
