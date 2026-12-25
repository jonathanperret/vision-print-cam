//! Several keys at once for a program that looks at the keys once per picture: a burst of readings each time, instead of one every 6 ms as
//! [`Decoder`](crate::ladder::Decoder) wants. Arithmetic only, tested in `../ladder-test`; [`crate::multikeys::HeldKeys`] takes the readings.
//!
//! Told apart: UP, SHUTTER, or both, each with BACK or M; SHUTTER with DOWN; DOWN, BACK, M, PRINT up to two at once, and BACK, M and PRINT. Not told:
//! DOWN and PRINT beside UP unless the camera's calibration has them, PRINT beside SHUTTER (the first key counts), and anything beside POWER, which hides all the others.
//!
//! The limits between two combinations were chosen on the first camera, where they worked for DOOM (2026-12-24). On another they are put at the same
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

/// Combinations far enough apart to take the nearest, from the lowest value up.
const FAR_APART: [KeySet; 12] = [
    BACK.with(M).with(PRINT), BACK.with(M), BACK.with(PRINT), BACK.with(DOWN), BACK, M.with(PRINT), M.with(DOWN), M, PRINT.with(DOWN), PRINT, DOWN,
    KeySet::NONE,
];

/// The limits, in eighths of a count.
#[derive(Clone, Copy)]
struct Limits {
    /// Below it UP and SHUTTER; from there to `up_end` UP; from `shutter_from` to `shutter_end` SHUTTER.
    both_end: u32,
    up_end: u32,
    shutter_from: u32,
    shutter_end: u32,
    /// The turn beside UP and SHUTTER: below the first it is BACK, below the second M. Then the first while BACK is held, and while M is; the
    /// second while M is.
    both: [u32; 5],
    /// Beside UP: BACK, M, and M while it is held.
    up: [u32; 3],
    /// PRINT beside UP, if it can be told: from the first (then M is below it) to the second.
    up_print: Option<[u32; 2]>,
    /// DOWN beside UP, the same.
    up_down: Option<[u32; 2]>,
    up_alone: u32,
    /// Beside SHUTTER: BACK, M.
    shutter: [u32; 2],
    shutter_alone: u32,
    /// DOWN beside SHUTTER comes between these two; it goes at the next three: with BACK, with M, with neither.
    down: [u32; 2],
    down_gone: [u32; 3],
    far_apart: [u32; 12],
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
        let (back, m, down) = (SHUTTER.with(BACK), SHUTTER.with(M), SHUTTER.with(DOWN));
        let (both_back, both_m) = (both.with(BACK), both.with(M));
        Limits {
            both_end: place(105_00, both, up_back),
            up_end: place(140_00, UP, back),
            shutter_from: place(175_00, UP, back),
            shutter_end: place(280_00, SHUTTER, FAR_APART[0]),
            both: [
                place(88_75, both_back, both_m), place(91_75, both_m, both), place(89_50, both_back, both_m), place(88_00, both_back, both_m),
                place(92_25, both_m, both),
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
            up_alone: place(130_00, up_m, UP),
            shutter: [place(210_00, back, m), place(233_00, m, SHUTTER.with(PRINT))],
            shutter_alone: place(251_50, down, SHUTTER),
            down: [place(243_00, SHUTTER.with(PRINT), down), place(249_50, down, SHUTTER)],
            down_gone: [place(201_00, back.with(DOWN), back), place(225_25, m.with(DOWN), m), place(250_50, down, SHUTTER)],
            far_apart: FAR_APART.map(|keys| cal.value16(keys) as u32 / 2),
        }
    }
}

pub struct Together {
    limits: Limits,
    keys: KeySet,
    /// The sum of the burst before.
    last: Option<u32>,
    /// How far apart the readings of that burst were.
    last_spread: u16,
    /// UP alone has read its usual value: only then are the 7 counts to UP and M believed.
    up_seen: bool,
    /// The same for SHUTTER alone, during this press: DOWN is 7 counts below.
    shutter_seen: bool,
}

impl Together {
    pub fn new(cal: &Calibration) -> Self {
        Together { limits: Limits::new(cal), keys: KeySet::NONE, last: None, last_spread: 0, up_seen: false, shutter_seen: false }
    }
    /// Other values from now on; the keys down stay.
    pub fn calibrate(&mut self, cal: &Calibration) {
        *self = Together { keys: self.keys, ..Self::new(cal) };
    }
    /// The keys down, by the last burst.
    pub fn keys(&self) -> KeySet {
        self.keys
    }
    /// One burst, at least 10 ms after the one before: two in a row have to agree, so that a contact on its way down or up is not taken for
    /// another key. Returns the keys down.
    pub fn feed(&mut self, burst: [u16; BURST]) -> KeySet {
        let (low, high) = burst.iter().fold((u16::MAX, 0), |(l, h), &v| (l.min(v), h.max(v)));
        if high - low > 8 {
            self.last = None;
            return self.keys;
        }
        let last_spread = core::mem::replace(&mut self.last_spread, high - low);
        let sum = burst.iter().map(|&v| v as u32).sum::<u32>();
        if let Some(before) = self.last.replace(sum)
            && sum.abs_diff(before) <= 5 * BURST as u32
        {
            let steady = high - low <= 2 && last_spread <= 2 && sum.abs_diff(before) <= BURST as u32;
            self.keys = self.decode(sum + before, steady);
        }
        self.keys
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
        if v >= l.shutter_from && v < l.shutter_end {
            let turn = turn(l.shutter[0], l.shutter[1]);
            if !self.keys.has(SHUTTER) {
                self.shutter_seen = false;
            }
            self.shutter_seen |= turn.is_empty() && v >= l.shutter_alone;
            let down = if self.keys.has(DOWN) {
                // it was down already: until the reading is back at the one without it
                v < match turn {
                    BACK => l.down_gone[0],
                    M => l.down_gone[1],
                    _ => l.down_gone[2],
                }
            } else {
                turn.is_empty() && self.shutter_seen && v >= l.down[0] && v < l.down[1]
            };
            return SHUTTER.with(turn).with(if down { DOWN } else { KeySet::NONE });
        }
        let nearest = (0..FAR_APART.len()).min_by_key(|&i| l.far_apart[i].abs_diff(v)).unwrap_or(0);
        if l.far_apart[nearest].abs_diff(v) <= 14 * COUNT { FAR_APART[nearest] } else { self.keys } // fits nothing: no change
    }
}
