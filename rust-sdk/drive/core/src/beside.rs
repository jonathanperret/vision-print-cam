//! What is down beside UP, from the raw readings of the key ladder. UP is the accelerator, and a second key moves its reading by little:
//! UP alone 131, +DOWN 129, +PRINT 126.5, +M 124, +BACK 116, +SHUTTER 94 (measured on the camera, re/keys/README.md; a held key's
//! readings span 3 to 7 counts). The bands lie around what this camera reads, apart from UP alone; in doubt, nothing is read: a phantom steer is worse
//! than a missed one.
use crate::game::Held;

/// What each of them reads on the first camera, in sixteenths of a count.
const UP: u16 = 2102;
const UP_BACK: u16 = 1861;
const UP_M: u16 = 1987;
const UP_SHUTTER: u16 = 1506;

pub struct BesideUp {
    last: [u16; 4],
    n: usize,
    found: u8,
    next: u8,
    missed: bool,
    /// UP alone has read what it should: only then are the 4 to 10 counts to M believed.
    nominal: bool,
    // The bands, for sums of four readings.
    /// Below.
    shutter: u16,
    back: (u16, u16),
    /// M comes up to the second, and once found stays up to the third: from there on it may be PRINT or DOWN, which are not read.
    m: (u16, u16, u16),
    /// DOWN, on a camera that tells it from UP alone: from the first to the second, or the third once found.
    down: Option<(u16, u16, u16)>,
    /// PRINT, on a camera that tells it from M: from the first, or the second once found, to the third.
    print: Option<(u16, u16, u16)>,
    /// UP alone.
    alone: u16,
    /// From here up, nothing else is down (DOWN aside).
    alone_still: u16,
    /// A single reading above this: UP is on its way up.
    leaving: u16,
}
impl BesideUp {
    pub const fn new() -> Self {
        Self::calibrated(UP, UP_BACK, UP_M, UP_SHUTTER, None, None)
    }
    /// For a camera on which UP alone, and UP with BACK, M and SHUTTER, read these, in sixteenths of a count; and with PRINT and
    /// with DOWN, if those are clear of M and of UP alone (else they are not looked for).
    pub const fn calibrated(up: u16, back: u16, m: u16, shutter: u16, print: Option<u16>, down: Option<u16>) -> Self {
        // sums of four
        let (up4, back4, m4, shutter4) = ((up + 2) / 4, (back + 2) / 4, (m + 2) / 4, (shutter + 2) / 4);
        const fn least(a: u16, b: u16) -> u16 {
            if a < b { a } else { b }
        }
        let (m_band, print_band) = match print {
            Some(print) => {
                let print4 = (print + 2) / 4;
                let middle = (m4 + print4) / 2;
                // DOWN reads 2 counts below UP alone
                let down4 = match down {
                    Some(down) => (down + 2) / 4,
                    None => up4 - 8,
                };
                ((m4 - 9, middle - 1, middle), Some((middle + 1, middle, (print4 + down4) / 2 - 1)))
            }
            None => ((m4 - 9, least(m4 + 3, up4 - 14), least(m4 + 7, up4 - 11)), None),
        };
        let down_band = match down {
            Some(down) => {
                let (down4, print4) = ((down + 2) / 4, match print {
                    Some(print) => (print + 2) / 4,
                    None => (down + 2) / 4 - 8,
                });
                let middle = (down4 + up4) / 2;
                Some(((print4 + down4) / 2, middle - 1, middle))
            }
            None => None,
        };
        BesideUp {
            last: [0; 4],
            n: 0,
            found: 0,
            next: 0,
            missed: false,
            nominal: false,
            shutter: shutter4 + 43,
            back: (back4 - 33, back4 + 19),
            m: m_band,
            print: print_band,
            down: down_band,
            alone: up4 - 6,
            alone_still: up4 - 10,
            leaving: up / 16 + 29,
        }
    }
    /// UP is not down.
    pub fn release(&mut self) {
        self.n = 0;
    }
    /// One reading while UP is down; `before`: the keys down until now. Returns the keys beside UP (`Held` bits).
    pub fn reading(&mut self, raw: u16, before: u8) -> u8 {
        if self.n == 0 {
            // a key that was down as UP came stays until there are four readings
            self.found = before & (Held::BACK | Held::M | Held::SHUTTER | if self.print.is_some() { Held::PRINT } else { 0 } | if self.down.is_some() { Held::DOWN } else { 0 });
            self.next = 0;
            self.missed = false;
        }
        if raw > self.leaving {
            return self.found; // UP is on its way up
        }
        self.last[self.n % 4] = raw;
        self.n += 1;
        if self.n < 4 {
            return self.found;
        }
        let sum: u16 = self.last.iter().sum();
        let steady = self.last.iter().max().unwrap_or(&0) - self.last.iter().min().unwrap_or(&0) <= 4;
        self.nominal |= steady && sum >= self.alone;
        let what = if sum < self.shutter {
            Held::SHUTTER
        } else if (self.back.0..=self.back.1).contains(&sum) {
            Held::BACK
        } else if self.nominal && sum >= self.m.0 && sum <= if self.found == Held::M { self.m.2 } else { self.m.1 } {
            Held::M
        } else if self.nominal && self.print.is_some_and(|p| sum >= if self.found == Held::PRINT { p.1 } else { p.0 } && sum <= p.2) {
            Held::PRINT
        } else if self.nominal && self.down.is_some_and(|d| sum >= d.0 && sum <= if self.found == Held::DOWN { d.2 } else { d.1 }) {
            Held::DOWN
        } else {
            0
        };
        // a key only comes when two steady windows in a row say so (a key on its way reads in between); it goes at once when the
        // reading is back at UP alone, else after two windows without it
        if what == 0 {
            if sum >= self.alone_still || self.missed {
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
