//! Finding how far the camera has moved, and joining the shot to the panorama (firmware/stitch.h).
use crate::Idle;

/// Shots of a panorama.
pub const LIMIT: usize = 20;
/// Pixels of a shot.
pub const PIX: usize = 320 * 240;
/// Columns of the longest panorama. Room for steps of 60 % of a shot.
pub const MAX_WIDTH: usize = 320 + (LIMIT - 1) * 192;
/// Pixels of the largest.
pub const CANVAS: usize = PIX + (LIMIT - 1) * (PIX * 3 / 5);
/// Columns that a join may change, at the end of the shot before; the seam's places in them.
pub const STRIP: usize = 44;
const PATHS: usize = STRIP - 12;
/// Those columns of every join, as they were, to undo it.
pub const HISTORY: usize = STRIP * 320 * (LIMIT - 1);

/// The direction of the sweep.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Dir {
    Right,
    Down,
    Left,
    Up,
}

impl Dir {
    pub const ALL: [Dir; 4] = [Dir::Right, Dir::Down, Dir::Left, Dir::Up];
    pub fn vertical(self) -> bool {
        matches!(self, Dir::Down | Dir::Up)
    }
    /// Against the way the paper is read.
    pub fn backwards(self) -> bool {
        matches!(self, Dir::Left | Dir::Up)
    }
    /// `quarters` turns clockwise.
    pub fn turned(self, quarters: usize) -> Dir {
        Dir::ALL[(self as usize + quarters) % 4]
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Status {
    /// Nothing recognised.
    #[default]
    Search,
    /// Not far enough yet.
    Advance,
    /// Too far.
    Reverse,
    /// Too much drift across the sweep.
    Level,
    /// It can be joined.
    Lock,
    /// Joined without looking.
    Manual,
}

/// Where a picture lies from the last shot.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Match {
    pub u: i32,
    pub v: i32,
    pub gain: i32,
    pub quality: i32,
    pub status: Status,
}

/// Where a shot lies from the first.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Tile {
    pub u: i32,
    pub v: i32,
    pub gain: i32,
}

/// The shots joined so far. All zeros is a valid one, empty.
pub struct Panorama {
    pub tiles: [Tile; LIMIT],
    pub n: usize,
    /// A shot's size along and across the sweep.
    pub w: usize,
    pub h: usize,
    /// The rows that every shot has, from the first one's.
    pub top: i32,
    pub bottom: i32,
    pub length: usize,
    pub dir: Dir,
    /// Of each column: the row of the first shot where it starts, and what to add to its pixels.
    origin: [i8; MAX_WIDTH],
    gain: [i8; MAX_WIDTH],
    pixels: [u8; CANVAS],
    history: [u8; HISTORY],
}

/// What the registration works with.
pub struct Work {
    /// The last shot and the picture, a quarter of the size.
    a: [u8; PIX / 16],
    b: [u8; PIX / 16],
    /// The last shot. Made again from the panorama when one is undone.
    pub previous: [u8; PIX],
    path: [[i8; PATHS]; 320],
    seam: [i32; 320],
    cost: [[i32; PATHS]; 2],
}

/// The least and the most a shot may add: 40 to 50 % of it over the one before.
pub fn min_advance(width: usize) -> i32 {
    (width / 2) as i32
}
pub fn max_advance(width: usize) -> i32 {
    (width * 3 / 5) as i32
}

impl Work {
    pub const fn new() -> Work {
        Work {
            a: [0; PIX / 16],
            b: [0; PIX / 16],
            previous: [0; PIX],
            path: [[0; PATHS]; 320],
            seam: [0; 320],
            cost: [[0; PATHS]; 2],
        }
    }
}
impl Default for Work {
    fn default() -> Self {
        Self::new()
    }
}

/// Averages of 4 x 4 pixels.
fn quarter(s: &[u8; PIX], d: &mut [u8; PIX / 16], w: usize) {
    let sum = |four: &[u8; 4]| four.iter().map(|&v| v as u32).sum::<u32>();
    for (d, rows) in d.chunks_exact_mut(w / 4).zip(s.chunks_exact(4 * w)) {
        let (one, rest) = rows.split_at(w);
        let (two, rest) = rest.split_at(w);
        let (three, four) = rest.split_at(w);
        let [one, two, three, four] = [one, two, three, four].map(|r| r.as_chunks::<4>().0);
        for ((((d, a), b), c), e) in d.iter_mut().zip(one).zip(two).zip(three).zip(four) {
            *d = ((sum(a) + sum(b) + sum(c) + sum(e) + 8) >> 4) as u8;
        }
    }
}

/// Squares of 0 to 255: the CPU's multiplication is slow.
static SQUARES: [u16; 256] = {
    let mut squares = [0; 256];
    let mut n = 0;
    while n < 256 {
        squares[n] = (n * n) as u16;
        n += 1;
    }
    squares
};
fn square(v: i32) -> i32 {
    SQUARES[v.unsigned_abs() as usize & 255] as i32
}

/// Rows and columns of a quarter picture whose gradients are compared.
fn rows(h: usize) -> impl Iterator<Item = usize> {
    (10..h - 12).step_by(4)
}
/// At most: 15 rows of 4 points for a vertical sweep, 10 of 5 for the other.
const POINTS: usize = 60;

/// The gradients of the picture at the points that are compared, and the sum of their squares.
struct Gradients {
    at: [(i16, i16); POINTS],
    sum: i32,
}
impl Gradients {
    fn new(b: &[u8], w: usize, h: usize) -> Gradients {
        let mut g = Gradients {
            at: [(0, 0); POINTS],
            sum: 0,
        };
        let mut at = g.at.iter_mut();
        for y in rows(h) {
            for (point, to) in points(b, y * w, w).zip(&mut at) {
                *to = (point.0 as i16, point.1 as i16);
                g.sum += square(point.0) + square(point.1);
            }
        }
        g
    }
}
/// The gradients of a row that starts at `from`: along it, and to the one two below.
fn points(a: &[u8], from: usize, w: usize) -> impl Iterator<Item = (i32, i32)> {
    let columns = w / 5;
    let (row, below) = (&a[from..][..columns + 1], &a[from + 2 * w..][..columns + 1]);
    (1..columns - 1).step_by(3).map(|x| {
        let here = row[x] as i32;
        (row[x + 2] as i32 - here, below[x] as i32 - here)
    })
}

/// How unlike the gradients of the two quarter pictures are at this offset, 0 to 1024: the angle
/// between the two fields, which neither brightness nor contrast changes.
fn distance_at(a: &[u8], b: &Gradients, w: usize, h: usize, u: usize, v: i32) -> i32 {
    let (mut dot, mut aa, mut bb) = (0i32, 0i32, b.sum);
    let mut theirs = b.at.iter();
    for y in rows(h) {
        let from = ((y as i32 + v) as usize) * w + u;
        for ((ax, ay), &(bx, by)) in points(a, from, w).zip(&mut theirs) {
            aa += square(ax) + square(ay);
            dot += ax * bx as i32 + ay * by as i32;
        }
    }
    if dot <= 0 || aa.min(bb) < 3000 || aa > 9 * bb || bb > 9 * aa {
        return 1024;
    }
    while dot >= 1 << 20 {
        (dot, aa, bb) = (dot >> 1, aa >> 1, bb >> 1);
    }
    1024 - (((dot * 1024 / aa) * (dot * 1024 / bb)) >> 10)
}

/// The points of the full pictures that are compared at this offset, staggered so that no regular
/// pattern hides between them: (in the last shot, in the picture).
#[inline(always)]
fn samples(w: usize, h: usize, u: usize, v: i32, mut each: impl FnMut(usize, usize)) {
    let margin = (v.unsigned_abs() as usize + 11).max(33);
    let across = (v * w as i32) as usize; // may wrap
    let down: [usize; 13] = core::array::from_fn(|n| n * w);
    for y in (margin..h - margin).step_by(11) {
        // row y + (x + 3 y) % 13 - 6, column x + (2 x + y) % 13 - 5
        let (mut row, mut column) = ((5 + 3 * y) % 13, (10 + y) % 13);
        let from = (y - 6) * w;
        for x in (5..w - u - 11).step_by(9) {
            let i = from + down[row] + x + column - 5;
            each(i.wrapping_add(across) + u, i);
            row = if row >= 4 { row - 4 } else { row + 9 };
            column = if column >= 8 { column - 8 } else { column + 5 };
        }
    }
}

/// How far the picture `b` is from the last shot `a` at this offset, once its contrast and its
/// brightness are fitted; and that difference of brightness.
fn residual(a: &[u8; PIX], b: &[u8; PIX], w: usize, h: usize, u: usize, v: i32) -> (i32, i32) {
    let (mut sa, mut sb, mut ab, mut bb, mut n) = (0i32, 0i32, 0i32, 0i32, 0i32);
    samples(w, h, u, v, |i, j| {
        let (av, bv) = (a[i] as i32, b[j] as i32);
        sa += av;
        sb += bv;
        ab += av * bv;
        bb += square(bv);
        n += 1;
    });
    let gain = (sa - sb) / n;
    let (base, rem) = (sb / n, sb % n);
    let var = bb - base * sb - rem * base;
    let cov = ab - base * sa - rem * (sa / n);
    if var < n * 9 || cov <= 0 {
        return (2000, gain);
    }
    let slope = ((32 * cov + var / 2) / var).clamp(16, 64);
    let (mut err, mut texture) = (0i32, 0i32);
    samples(w, h, u, v, |i, j| {
        let (av, bv) = (a[i] as i32, b[j] as i32);
        let delta = av - gain - bv - (slope - 32) * (bv - base) / 32;
        err += delta.abs().min(56);
        texture += (av - a[i + 4] as i32).abs() + (av - a[i + 4 * w] as i32).abs();
    });
    (err * 100 / (n * 9 + texture / 2), gain)
}

impl Panorama {
    pub const fn new() -> Panorama {
        Panorama {
            tiles: [Tile {
                u: 0,
                v: 0,
                gain: 0,
            }; LIMIT],
            n: 0,
            w: 0,
            h: 0,
            top: 0,
            bottom: 0,
            length: 0,
            dir: Dir::Right,
            origin: [0; MAX_WIDTH],
            gain: [0; MAX_WIDTH],
            pixels: [0; CANVAS],
            history: [0; HISTORY],
        }
    }

    /// An empty one, swept this way.
    pub fn begin(&mut self, dir: Dir) {
        self.dir = dir;
        self.n = 0;
        (self.w, self.h) = if dir.vertical() {
            (240, 320)
        } else {
            (320, 240)
        };
        (self.length, self.top, self.bottom) = (0, 0, self.h as i32);
    }

    /// The rows that are shown and printed.
    pub fn span(&self) -> usize {
        (self.bottom - self.top) as usize
    }

    /// Turns a picture of the camera along the sweep.
    pub fn orient(&self, src: &[u8; PIX], dst: &mut [u8; PIX]) {
        let rows = src.as_chunks::<320>().0;
        match self.dir {
            Dir::Right => dst.copy_from_slice(src),
            Dir::Left => {
                for (to, from) in dst.as_chunks_mut::<320>().0.iter_mut().zip(rows) {
                    to.iter_mut()
                        .zip(from.iter().rev())
                        .for_each(|(to, from)| *to = *from);
                }
            }
            Dir::Down | Dir::Up => {
                for (y, from) in rows.iter().enumerate() {
                    let u = if self.dir == Dir::Down { y } else { 239 - y };
                    for (to, from) in dst.as_chunks_mut::<240>().0.iter_mut().zip(from) {
                        to[u] = *from;
                    }
                }
            }
        }
    }

    /// How far this drift is over what may be joined: 28 rows a step, 40 in all.
    pub fn level_error(&self, v: i32) -> i32 {
        let last = self.n.checked_sub(1).map_or(0, |n| self.tiles[n].v);
        let cross = last + v;
        let (lo, hi) = (self.top - 40, self.bottom - self.h as i32 + 40);
        if cross < lo || cross > hi {
            return cross - cross.clamp(lo, hi);
        }
        v - v.clamp(-28, 28)
    }

    /// Looks for the last shot in a picture.
    pub fn align(&self, q: &mut Work, live: &[u8; PIX], idle: Idle) -> Match {
        let (w, h) = (self.w / 4, self.h / 4);
        quarter(live, &mut q.b, self.w);
        let gradients = Gradients::new(&q.b, w, h);
        let (mut best, mut bx, mut by) = (2000, 0i32, 0i32);
        let mut scores = [2000; 81];
        let columns = w / 3..=w * 3 / 4;
        for x in columns.clone() {
            for y in -10..=10 {
                let e = distance_at(&q.a, &gradients, w, h, x, y);
                scores[x] = e.min(scores[x]);
                if e < best {
                    (best, bx, by) = (e, x as i32, y);
                }
            }
            if x & 7 == 0 {
                idle();
            }
        }
        if best > 690 {
            return Match::default();
        }
        // another place as good: a pattern that repeats
        let others = columns.filter(|&x| (x as i32 - bx).abs() > 3);
        let second = others.map(|x| scores[x]).min().unwrap_or(2000);
        if second - best < 70 {
            return Match::default();
        }
        let (mut m, mut min) = (Match::default(), 2000);
        for v in by * 4 - 3..=by * 4 + 3 {
            for u in bx * 4 - 3..=bx * 4 + 3 {
                let (err, gain) = residual(&q.previous, live, self.w, self.h, u as usize, v);
                if err < min {
                    min = err;
                    (m.u, m.v, m.gain) = (u, v, gain);
                }
            }
            idle();
        }
        if min > 65 || m.gain.abs() > 112 {
            return Match::default();
        }
        m.quality = 100 - min;
        m.status = if self.level_error(m.v) != 0 {
            Status::Level
        } else if m.u < min_advance(self.w) {
            Status::Advance
        } else if m.u > max_advance(self.w) {
            Status::Reverse
        } else {
            Status::Lock
        };
        m
    }

    /// The seam through the last [`STRIP`] columns of the shot before, where the two are most
    /// alike. Gives the rows, from the first shot's, that both have.
    fn find_seam(&self, q: &mut Work, live: &[u8; PIX], b: &Tile, idle: Idle) -> (i32, i32) {
        let a = &self.tiles[self.n - 1];
        let w = self.w;
        let (lo, end) = (a.v.max(b.v), a.v.min(b.v) + self.h as i32);
        let Work {
            previous,
            path,
            seam,
            cost,
            ..
        } = q;
        let rows = (end - lo) as usize;
        for (r, path) in path[..rows].iter_mut().enumerate() {
            let y = lo + r as i32;
            let [even, odd] = cost;
            let (prev, now) = if r & 1 == 0 { (odd, even) } else { (even, odd) };
            let left = w - STRIP + 6;
            let old = &previous[(y - a.v) as usize * w + left..][..PATHS];
            let from = (y - b.v) as usize * w + left - (b.u - a.u) as usize;
            let new = &live[from..from + PATHS];
            for j in 0..PATHS {
                let diff = old[j] as i32 + a.gain - new[j] as i32 - b.gain;
                let (mut turn, mut score) = (0, if r > 0 { prev[j] } else { 0 });
                if r > 0 && j > 0 && prev[j - 1] + 3 < score {
                    (score, turn) = (prev[j - 1] + 3, -1);
                }
                if r > 0 && j + 1 < PATHS && prev[j + 1] + 3 < score {
                    (score, turn) = (prev[j + 1] + 3, 1);
                }
                now[j] = score + diff.abs() + (j as i32 - PATHS as i32 / 2).abs() / 10;
                path[j] = turn;
            }
            if r & 31 == 0 {
                idle();
            }
        }
        let last = &cost[(rows - 1) & 1];
        let mut j = 0;
        for i in 1..PATHS {
            if last[i] < last[j] {
                j = i;
            }
        }
        for r in (0..rows).rev() {
            seam[r] = 6 + j as i32;
            j = j.wrapping_add_signed(path[r][j] as isize);
        }
        (lo, end)
    }

    /// Keeps the columns the next join may change.
    fn remember(&mut self) {
        let size = STRIP * self.h;
        let from = (self.length - STRIP) * self.h;
        self.history[(self.n - 1) * size..][..size].copy_from_slice(&self.pixels[from..][..size]);
    }

    fn blend(&mut self, q: &mut Work, live: &[u8; PIX], b: &Tile, idle: Idle) {
        let (lo, end) = self.find_seam(q, live, b, idle);
        self.remember();
        let a = self.tiles[self.n - 1];
        let (w, left) = (self.w, self.length - STRIP);
        for j in 0..STRIP {
            let u = left + j;
            let x = u - b.u as usize;
            let col = &mut self.pixels[u * self.h + (lo - a.v) as usize..][..(end - lo) as usize];
            let fresh = live[(lo - b.v) as usize * w + x..].iter().step_by(w);
            for ((old, &fresh), seam) in col.iter_mut().zip(fresh).zip(&q.seam) {
                let f = (j as i32 - seam + 6).clamp(0, 12);
                let (before, after) = (*old as i32 + a.gain, fresh as i32 + b.gain);
                *old = ((before * (12 - f) + after * f + 6) / 12).clamp(0, 255) as u8;
            }
            self.gain[u] = 0;
        }
    }

    fn boundaries(&mut self) {
        (self.top, self.bottom, self.length) = (0, self.h as i32, 0);
        for t in &self.tiles[..self.n] {
            self.top = self.top.max(t.v);
            self.bottom = self.bottom.min(t.v + self.h as i32);
            self.length = t.u as usize + self.w;
        }
    }

    /// Joins a shot. False if it cannot be.
    pub fn append(&mut self, q: &mut Work, live: &[u8; PIX], m: Match, idle: Idle) -> bool {
        let k = self.n;
        let manual = m.status == Status::Manual;
        if k >= LIMIT || (k > 0 && m.status != Status::Lock && !manual) {
            return false;
        }
        let mut t = Tile::default();
        if k > 0 {
            // by hand: the cut that the screen shows, nothing corrected
            let m = if manual {
                Match {
                    u: max_advance(self.w),
                    ..Match::default()
                }
            } else {
                m
            };
            if !(min_advance(self.w)..=max_advance(self.w)).contains(&m.u)
                || self.level_error(m.v) != 0
            {
                return false;
            }
            let last = self.tiles[k - 1];
            t = Tile {
                u: last.u + m.u,
                v: last.v + m.v,
                gain: (last.gain + m.gain).clamp(-88, 88),
            };
            if manual {
                t.gain = 0;
                self.remember();
            } else {
                self.blend(q, live, &t, idle);
            }
        }
        self.tiles[k] = t;
        for u in self.length..t.u as usize + self.w {
            (self.origin[u], self.gain[u]) = (t.v as i8, t.gain as i8);
            let from = live[u - t.u as usize..].iter().step_by(self.w);
            let col = &mut self.pixels[u * self.h..][..self.h];
            col.iter_mut().zip(from).for_each(|(to, from)| *to = *from);
            if u & 31 == 0 {
                idle();
            }
        }
        self.n += 1;
        self.boundaries();
        q.previous.copy_from_slice(live);
        quarter(live, &mut q.a, self.w);
        true
    }

    /// Takes the last shot away.
    pub fn undo(&mut self, q: &mut Work, idle: Idle) {
        if self.n == 0 {
            return;
        }
        self.n -= 1;
        self.boundaries();
        if self.n == 0 {
            return;
        }
        let t = self.tiles[self.n - 1];
        let (h, left) = (self.h, self.length - STRIP);
        let size = STRIP * h;
        self.pixels[left * h..][..size]
            .copy_from_slice(&self.history[(self.n - 1) * size..][..size]);
        self.gain[left..self.length].fill(t.gain as i8);
        // the start of the shot may be the one before's; the half that is compared is its own
        for x in 0..self.w {
            let u = t.u as usize + x;
            let col = &self.pixels[u * h..][..h];
            let shift = t.v - self.origin[u] as i32;
            for y in 0..h {
                let v = (y as i32 + shift).clamp(0, h as i32 - 1);
                q.previous[y * self.w + x] = col[v as usize];
            }
            if x & 31 == 0 {
                idle();
            }
        }
        quarter(&q.previous, &mut q.a, self.w);
    }

    /// The column `u` as it is read, whatever the direction of the sweep: its rows that are shown,
    /// and what to add to them.
    pub fn column(&self, u: usize) -> (&[u8], i32) {
        let u = if self.dir.backwards() {
            self.length - 1 - u
        } else {
            u
        };
        let from = u * self.h + (self.top - self.origin[u] as i32) as usize;
        (&self.pixels[from..][..self.span()], self.gain[u] as i32)
    }
    pub fn sample(&self, u: usize, v: usize) -> i32 {
        let (rows, gain) = self.column(u);
        (rows[v] as i32 + gain).clamp(0, 255)
    }
}
impl Default for Panorama {
    fn default() -> Self {
        Self::new()
    }
}
