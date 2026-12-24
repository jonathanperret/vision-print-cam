//! What is down beside UP, from the raw readings of the key ladder. UP is the accelerator, and a second key moves its reading by little:
//! UP alone 131, +DOWN 129, +PRINT 126.5, +M 124, +BACK 116, +SHUTTER 94 (measured on the camera, re/keys/README.md; a held key's
//! readings span 3 to 7 counts). The bands are fixed and apart from UP alone; in doubt, nothing is read: a phantom steer is worse
//! than a missed one.
use crate::game::Held;

/// Sums of four readings.
const SHUTTER: u16 = 4 * 105; // below
const BACK: core::ops::RangeInclusive<u16> = 4 * 108..=4 * 121;
/// M comes up to 125, and once found stays up to 126: from there on it may be PRINT or DOWN, which are not read.
const M: core::ops::RangeInclusive<u16> = 4 * 122..=4 * 125;
const STILL_M: core::ops::RangeInclusive<u16> = 4 * 122..=4 * 126;
/// UP alone, as this camera reads it.
const ALONE: u16 = 4 * 130;
/// From here up, nothing else is down (DOWN aside).
const ALONE_STILL: u16 = 4 * 129;

pub struct BesideUp {
    last: [u16; 4],
    n: usize,
    found: u8,
    next: u8,
    missed: bool,
    /// UP alone has read 130 or more: only then are the 4 to 10 counts to M believed.
    nominal: bool,
}
impl BesideUp {
    pub const fn new() -> Self {
        BesideUp { last: [0; 4], n: 0, found: 0, next: 0, missed: false, nominal: false }
    }
    /// UP is not down.
    pub fn release(&mut self) {
        self.n = 0;
    }
    /// One reading while UP is down; `before`: the keys down until now. Returns the keys beside UP (`Held` bits).
    pub fn reading(&mut self, raw: u16, before: u8) -> u8 {
        if self.n == 0 {
            // a key that was down as UP came stays until there are four readings
            self.found = before & (Held::BACK | Held::M | Held::SHUTTER);
            self.next = 0;
            self.missed = false;
        }
        if raw > 160 {
            return self.found; // UP is on its way up
        }
        self.last[self.n % 4] = raw;
        self.n += 1;
        if self.n < 4 {
            return self.found;
        }
        let sum: u16 = self.last.iter().sum();
        let steady = self.last.iter().max().unwrap_or(&0) - self.last.iter().min().unwrap_or(&0) <= 4;
        self.nominal |= steady && sum >= ALONE;
        let what = if sum < SHUTTER {
            Held::SHUTTER
        } else if BACK.contains(&sum) {
            Held::BACK
        } else if self.nominal && (M.contains(&sum) || self.found == Held::M && STILL_M.contains(&sum)) {
            Held::M
        } else {
            0
        };
        // a key only comes when two steady windows in a row say so (a key on its way reads in between); it goes at once when the
        // reading is back at UP alone, else after two windows without it
        if what == 0 {
            if sum >= ALONE_STILL || self.missed {
                self.found = 0;
            }
        } else if steady && what == self.next {
            self.found = what;
        }
        self.missed = what == 0;
        self.next = if steady { what } else { 0 };
        self.found
    }
}
impl Default for BesideUp {
    fn default() -> Self {
        Self::new()
    }
}
