//! The contours (firmware/engrave.h): edges of the smoothed panorama, walked as short chains and
//! drawn with a round nib, as long as no zone of the paper gets more ink than its share. A mask
//! has a bit for each pixel of the panorama, column after column.
use crate::Idle;
use crate::raster::{self, HEAD_DOTS, Raster};
use crate::stitch::{CANVAS, MAX_WIDTH, Panorama};

/// What the head is given for a dot of ink, and for none.
pub const INK: u8 = 24;
pub const PAPER: u8 = 255;
/// The most rows, and the side of a zone, in dots.
const EDGE_H: usize = 320;
const ZONE: usize = 64;
const ZACROSS: usize = HEAD_DOTS / ZONE;
/// Pixels of the longest chain.
const CHAIN: usize = 28;
/// Masks that can be made together.
pub const LAYERS: usize = 6;
const BUDGET_CELLS: usize = (raster::MAX_ROWS as usize / ZONE) * ZACROSS;
pub const MASK_BYTES: usize = CANVAS / 8;
/// Columns that the filter reads past the last.
pub const LATE: usize = 20;

pub type Mask = [u8; MASK_BYTES];

/// How a style engraves: the share of ink of a zone, in percent, the width of the smoothing (7 or
/// 11) and the shortest chain.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Cuts {
    pub cap: u32,
    pub filter: usize,
    pub minimum: usize,
}

/// The last columns of each stage of the filter.
pub struct Filter {
    smooth: [[u8; EDGE_H]; 11],
    blur: [[u8; EDGE_H]; 3],
    strength: [[u16; EDGE_H]; 3],
    axis: [[i8; EDGE_H]; 3],
    peak: [[u8; EDGE_H]; 7],
}

impl Filter {
    pub const fn new() -> Filter {
        Filter {
            smooth: [[0; EDGE_H]; 11],
            blur: [[0; EDGE_H]; 3],
            strength: [[0; EDGE_H]; 3],
            axis: [[0; EDGE_H]; 3],
            peak: [[0; EDGE_H]; 7],
        }
    }

    /// Finds the edges, for the columns `columns` of the filter's input: 0 to the length and
    /// [`LATE`] more, in as many calls as wanted.
    pub fn extract(
        &mut self,
        p: &Panorama,
        edges: &mut Mask,
        filter: usize,
        columns: core::ops::Range<usize>,
        idle: Idle,
    ) {
        let (h, w) = (p.span(), p.length);
        if columns.start == 0 {
            edges[..(w * h).div_ceil(8)].fill(0);
        }
        for i in columns {
            if i & 15 == 0 {
                idle();
            }
            // each stage is a few columns behind the one before
            let (source, gain) = p.column(i.saturating_sub(10).min(w - 1));
            let mut pad = [0u8; EDGE_H + 12];
            for (to, &v) in pad[5..].iter_mut().zip(source) {
                *to = (v as i32 + gain).clamp(0, 255) as u8;
            }
            let (first, last) = (pad[5], pad[h + 4]);
            pad[..5].fill(first);
            pad[h + 5..h + 10].fill(last);
            let smooth = &mut self.smooth[i % 11][..h];
            if filter == 7 {
                triangle::<4>(&pad[2..], smooth, by16);
            } else {
                triangle::<6>(&pad, smooth, by36);
            }
            if i < 10 {
                continue;
            }
            // whole arrays, so that the compiler sees that no row is outside
            let s: [&[u8; EDGE_H]; 11] = core::array::from_fn(|j| &self.smooth[(i - 10 + j) % 11]);
            let [a, b, c, d, e, f, g, k, l, m, n] = s;
            let blur = &mut self.blur[i % 3];
            let sum = |y: usize, of: [&[u8; EDGE_H]; 2]| of[0][y] as u32 + of[1][y] as u32;
            for y in 0..h.min(EDGE_H) {
                let middle = f[y] as u32;
                blur[y] = if filter == 7 {
                    by16(sum(y, [c, l]) + 2 * sum(y, [d, k]) + 3 * sum(y, [e, g]) + 4 * middle)
                } else {
                    by36(
                        sum(y, [a, n])
                            + 2 * sum(y, [b, m])
                            + 3 * sum(y, [c, l])
                            + 4 * sum(y, [d, k])
                            + 5 * sum(y, [e, g])
                            + 6 * middle,
                    )
                };
            }
            if i < 12 {
                continue;
            }
            self.gradient(i, h);
            if i < 14 {
                continue;
            }
            self.crests(i, h);
            if i >= 20 {
                self.support(i, h, (i - 20) * h, edges);
            }
        }
    }

    fn gradient(&mut self, i: usize, h: usize) {
        let (now, middle) = (&self.blur[i % 3][..h], &self.blur[(i - 1) % 3][..h]);
        let before = &self.blur[(i - 2) % 3][..h];
        let (strength, axis) = (&mut self.strength[i % 3][..h], &mut self.axis[i % 3][..h]);
        for y in 0..h {
            let gx = now[y] as i32 - before[y] as i32;
            let gy = middle[(y + 1).min(h - 1)] as i32 - middle[y.saturating_sub(1)] as i32;
            let (ax, ay) = (gx.abs(), gy.abs());
            strength[y] = (ax + ay - ((ax.min(ay) * 5) >> 3)) as u16;
            axis[y] = if ax * 5 < ay * 2 {
                2
            } else if ay * 5 < ax * 2 {
                0
            } else if gx * gy > 0 {
                1
            } else {
                -1
            };
        }
    }

    /// Keeps the crest across each edge: 2 if it is strong, 1 if it is weak.
    fn crests(&mut self, i: usize, h: usize) {
        let now = &self.strength[i % 3][..h];
        let middle = &self.strength[(i - 1) % 3][..h];
        let before = &self.strength[(i - 2) % 3][..h];
        let axis = &self.axis[(i - 1) % 3][..h];
        let peak = &mut self.peak[i % 7][..h];
        for y in 0..h {
            let m = middle[y];
            if m < 8 {
                peak[y] = 0;
                continue;
            }
            let (one, two, dy) = match axis[y] {
                2 => (middle, middle, 1),
                d => (before, now, d as isize),
            };
            let at = |d: isize| y.saturating_add_signed(d).min(h - 1);
            let (a, b) = (one[at(-dy)], two[at(dy)]);
            peak[y] = if m > a && m >= b {
                1 + (m >= 18) as u8
            } else {
                0
            };
        }
    }

    /// A weak crest needs a strong one near it, and enough of them.
    fn support(&self, i: usize, h: usize, column: usize, edges: &mut Mask) {
        let middle = &self.peak[(i - 3) % 7][..h];
        for y in 0..h {
            if middle[y] == 0 {
                continue;
            }
            let near = y.saturating_sub(3)..(y + 4).min(h);
            let (mut hits, mut strong) = (0, false);
            for j in 0..7 {
                for &v in &self.peak[(i - 6 + j) % 7][near.clone()] {
                    hits += (v != 0) as u32;
                    strong |= v == 2;
                }
                if hits >= 6 && strong {
                    let bit = column + y;
                    edges[bit >> 3] |= 1 << (bit & 7);
                    break;
                }
            }
        }
    }
}
impl Default for Filter {
    fn default() -> Self {
        Self::new()
    }
}

/// Averages of `2 * R - 1` values, the weights going up to R in the middle and down again: from one
/// to the next, the sum gains the R values ahead of the middle and loses the R up to it.
#[inline(always)]
fn triangle<const R: usize>(from: &[u8], to: &mut [u8], divide: impl Fn(u32) -> u8) {
    let mut sum = 0;
    for (j, &v) in from[..2 * R - 1].iter().enumerate() {
        sum += v as u32 * (j + 1).min(2 * R - 1 - j) as u32;
    }
    let add = |values: &[u8]| values.iter().map(|&v| v as u32).sum::<u32>();
    let (mut behind, mut ahead) = (add(&from[..R]), add(&from[R..2 * R]));
    let later = from[R..].iter().zip(&from[2 * R..]);
    for ((to, &first), (&middle, &last)) in to.iter_mut().zip(from).zip(later) {
        *to = divide(sum);
        sum = sum + ahead - behind;
        behind = behind + middle as u32 - first as u32;
        ahead = ahead + last as u32 - middle as u32;
    }
}
/// Rounded.
#[inline(always)]
fn by16(sum: u32) -> u8 {
    ((sum + 8) >> 4) as u8
}
/// The same: a table, as the CPU has no division and its multiplication is slow.
#[inline(always)]
fn by36(sum: u32) -> u8 {
    static NINTHS: [u8; (36 * 255 + 18) / 4 + 1] = {
        let mut ninths = [0; (36 * 255 + 18) / 4 + 1];
        let mut n = 0;
        while n < ninths.len() {
            ninths[n] = (n / 9) as u8;
            n += 1;
        }
        ninths
    };
    NINTHS[(sum as usize + 18) >> 2]
}

/// A mask being drawn: the shortest chain it takes, and the dots that each zone may still have.
#[derive(Clone, Copy)]
struct Layer {
    minimum: usize,
    budget: [i16; BUDGET_CELLS],
}

/// Draws up to [`LAYERS`] masks in one walk through the edges.
pub struct Pen {
    bands: usize,
    /// The first dot of each column and row of the panorama on the paper.
    xs: [u16; MAX_WIDTH + 1],
    ys: [u16; EDGE_H + 1],
    layers: [Layer; LAYERS],
}

/// A pixel of a stroke, and what it costs: the zone and its dots, or 0 if it is across several.
#[derive(Clone, Copy)]
struct Mark {
    bit: u32,
    zone: u16,
    cost: u16,
}

impl Pen {
    pub const fn new() -> Pen {
        Pen {
            bands: 0,
            xs: [0; MAX_WIDTH + 1],
            ys: [0; EDGE_H + 1],
            layers: [Layer {
                minimum: 0,
                budget: [0; BUDGET_CELLS],
            }; LAYERS],
        }
    }

    pub fn begin(&mut self, p: &Panorama) {
        let (h, w, rows) = (p.span(), p.length, raster::rows(p) as usize);
        self.bands = rows / ZONE;
        for (x, to) in self.xs[..=w].iter_mut().enumerate() {
            *to = ((2 * x * rows + w - 1) / (2 * w)) as u16;
        }
        for (y, to) in self.ys[..=h].iter_mut().enumerate() {
            *to = ((2 * y * HEAD_DOTS + h - 1) / (2 * h)) as u16;
        }
    }

    fn zone_budget(&self, band: usize, tail: usize, cap: u32) -> i16 {
        let width = ZONE + if band == self.bands - 1 { tail } else { 0 };
        (width * ZONE * cap as usize / 100) as i16
    }

    /// Starts the mask of layer `n`.
    pub fn layer(&mut self, p: &Panorama, n: usize, cuts: Cuts, mask: &mut Mask) {
        mask[..(p.length * p.span()).div_ceil(8)].fill(0);
        let tail = raster::rows(p) as usize % ZONE;
        self.layers[n].minimum = cuts.minimum;
        for i in 0..self.bands * ZACROSS {
            self.layers[n].budget[i] = self.zone_budget(i / ZACROSS, tail, cuts.cap);
        }
    }
    /// The dots of ink of the mask of layer `n` once it is finished.
    pub fn black(&self, p: &Panorama, n: usize, cap: u32) -> u32 {
        let tail = raster::rows(p) as usize % ZONE;
        let left = |i: usize| self.zone_budget(i / ZACROSS, tail, cap) - self.layers[n].budget[i];
        (0..self.bands * ZACROSS).map(|i| left(i) as u32).sum()
    }

    /// Takes a mark from the budget (`sign` 1), or gives it back (-1). Whether there was enough.
    fn charge(&mut self, n: usize, m: Mark, h: usize, sign: i16) -> bool {
        let budget = &mut self.layers[n].budget;
        if m.cost != 0 {
            let left = &mut budget[m.zone as usize];
            *left -= sign * m.cost as i16;
            return *left >= 0;
        }
        let (x, y) = (m.bit as usize / h, m.bit as usize % h);
        let mut fits = true;
        for u in self.xs[x]..self.xs[x + 1] {
            let zone = (u as usize / ZONE).min(self.bands - 1);
            for v in self.ys[y]..self.ys[y + 1] {
                let left = &mut budget[zone * ZACROSS + v as usize / ZONE];
                *left -= sign;
                fits &= *left >= 0;
            }
        }
        fits
    }

    /// Draws a chain in every mask that takes one so long and has the ink for the whole of it.
    fn stroke(
        &mut self,
        w: usize,
        h: usize,
        path: &[(i16, i16)],
        masks: &mut [Mask],
        which: &[usize],
    ) {
        const NIB: [(i32, i32); 5] = [(0, 0), (-1, 0), (1, 0), (0, -1), (0, 1)];
        const MOST: usize = NIB.len() * CHAIN;
        let mut marks = [Mark {
            bit: 0,
            zone: 0,
            cost: 0,
        }; MOST];
        let mut count = 0;
        // every point is less than CHAIN from the first, so the footprint fits in 64 x 64
        let mut seen = [0u64; 64];
        let (x0, y0) = (path[0].0 as i32 - 32, path[0].1 as i32 - 32);
        for &(px, py) in path {
            for (dx, dy) in NIB {
                let (x, y) = (px as i32 + dx, py as i32 + dy);
                if x as u32 >= w as u32 || y as u32 >= h as u32 {
                    continue;
                }
                let (row, flag) = (&mut seen[(x - x0) as usize & 63], 1u64 << ((y - y0) & 63));
                if *row & flag != 0 {
                    continue;
                }
                *row |= flag;
                let (x, y) = (x as usize, y as usize);
                let (u, r) = (self.xs[x] as usize, self.xs[x + 1] as usize);
                let (v, t) = (self.ys[y] as usize, self.ys[y + 1] as usize);
                let whole = (r - 1) / ZONE == u / ZONE && (t - 1) / ZONE == v / ZONE;
                let zone = (u / ZONE).min(self.bands - 1) * ZACROSS + v / ZONE;
                let cost = if whole { (r - u) * (t - v) } else { 0 };
                marks[count] = Mark {
                    bit: (x * h + y) as u32,
                    zone: zone as u16,
                    cost: cost as u16,
                };
                count += 1;
            }
        }
        for (n, &which) in which.iter().enumerate() {
            let mask = &mut masks[which];
            if path.len() < self.layers[n].minimum {
                continue;
            }
            let mut added = [0u16; MOST];
            let mut used = 0;
            for (i, &m) in marks[..count].iter().enumerate() {
                let (byte, flag) = (&mut mask[m.bit as usize >> 3], 1 << (m.bit & 7));
                if *byte & flag != 0 {
                    continue;
                }
                *byte |= flag;
                added[used] = i as u16;
                used += 1;
                if self.charge(n, m, h, 1) {
                    continue;
                }
                // too much for a zone: the whole of it goes
                for &i in &added[..used] {
                    let m = marks[i as usize];
                    mask[m.bit as usize >> 3] &= !(1 << (m.bit & 7));
                    self.charge(n, m, h, -1);
                }
                break;
            }
        }
    }

    /// Walks through the columns `steps` of the edges, using them up: 0 to the length for the
    /// chains that start where the contrast is high, then as many for the others. Layer n draws in
    /// `masks[which[n]]`.
    pub fn ink(
        &mut self,
        p: &Panorama,
        edges: &mut Mask,
        masks: &mut [Mask],
        which: &[usize],
        minimum: usize,
        steps: core::ops::Range<usize>,
        idle: Idle,
    ) {
        let (h, w) = (p.span(), p.length);
        for i in steps {
            let (high, x) = if i < w { (true, i) } else { (false, i - w) };
            if x & 15 == 0 {
                idle();
            }
            let mut y = 0;
            while y < h {
                let bit = x * h + y;
                let byte = edges[bit >> 3] >> (bit & 7);
                if byte == 0 {
                    y += 8 - (bit & 7);
                    continue;
                }
                let skip = byte.trailing_zeros() as usize;
                y += skip;
                if y >= h {
                    break;
                }
                if high && contrast(p, x, y) < 82 {
                    y += 1;
                    continue;
                }
                let mut path = [(0i16, 0i16); CHAIN];
                path[0] = (x as i16, y as i16);
                take(edges, bit + skip);
                let mut n = 1;
                let mut j = 0;
                while j < n && n < CHAIN {
                    let (a, b) = (path[j].0 as usize, path[j].1 as usize);
                    'around: for u in a.saturating_sub(1)..=(a + 1).min(w - 1) {
                        for v in b.saturating_sub(1)..=(b + 1).min(h - 1) {
                            if take(edges, u * h + v) {
                                path[n] = (u as i16, v as i16);
                                n += 1;
                                if n == CHAIN {
                                    break 'around;
                                }
                            }
                        }
                    }
                    j += 1;
                }
                if n >= minimum {
                    self.stroke(w, h, &path[..n], masks, which);
                }
                y += 1;
            }
        }
    }
}
impl Default for Pen {
    fn default() -> Self {
        Self::new()
    }
}

fn contrast(p: &Panorama, x: usize, y: usize) -> i32 {
    let (w, h) = (p.length, p.span());
    let dx = p.sample((x + 2).min(w - 1), y) - p.sample(x.saturating_sub(2), y);
    let dy = p.sample(x, (y + 2).min(h - 1)) - p.sample(x, y.saturating_sub(2));
    dx.abs() + dy.abs()
}

fn take(edges: &mut Mask, bit: usize) -> bool {
    let (byte, flag) = (&mut edges[bit >> 3], 1 << (bit & 7));
    let there = *byte & flag != 0;
    *byte &= !flag;
    there
}

/// A line of the contours.
pub fn render(r: &Raster, p: &Panorama, mask: &Mask, row: u32, dots: &mut [u8; HEAD_DOTS]) {
    let from = r.column(p, row) * p.span();
    for (dot, &v) in dots.iter_mut().zip(&r.across) {
        let bit = from + v as usize;
        *dot = if mask[bit >> 3] >> (bit & 7) & 1 != 0 {
            INK
        } else {
            PAPER
        };
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn division_by_36() {
        for sum in 0..=36 * 255u32 {
            assert_eq!(super::by36(sum) as u32, (sum + 18) / 36);
        }
    }
}
