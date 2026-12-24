//! The land of a circuit: heights on a grid of 64 x 64 cells of 10 m, two flat triangles to the cell, and the road cut along their
//! edges so that it lies on them exactly. All of it is worked out when the circuit is loaded.
use crate::palette::{BLACK_LINE, GROUND, KERB, ROAD, WATER, WHITE_LINE};
use crate::tracks::Track;
use alloc::vec::Vec;
use drive_core::fixed::{Rng, cos, heading, hypot, sin, sqrt, wrap};

pub const N: usize = 64;
/// 1/256 m.
pub const CELL: i32 = 2560;
const V: usize = N + 1;
/// Length between two points of the road, about; 1/256 m.
const STRIDE: i32 = 2560;

pub mod obj {
    pub const NONE: u8 = 0;
    pub const TREE: u8 = 1;
    pub const FIR: u8 = 2;
    pub const PALM: u8 = 3;
    pub const CACTUS: u8 = 4;
    pub const ROCK: u8 = 5;
    pub const SPIRE: u8 = 6;
    pub const CRYSTAL: u8 = 7;
    pub const HOUSE: u8 = 8;
    /// From here on, things that fly off when run into.
    pub const COW: u8 = 9;
    pub const SNOWMAN: u8 = 10;
    pub const ALIEN: u8 = 11;
    pub const CRATE: u8 = 12;
    pub const BUOY: u8 = 13;
    /// The board with arrows outside a sharp bend: 14 to the left, 15 to the right.
    pub const LEFT: u8 = 14;
    pub const RIGHT: u8 = 15;
}

#[derive(Clone, Copy, Default)]
pub struct Obj {
    pub kind: u8,
    /// Metres * 16 from the cell's corner.
    pub x: u8,
    pub z: u8,
    /// 0..256: size and other differences.
    pub vary: u8,
}
impl Obj {
    /// Radius of what stands in the way, 1/256 m.
    pub fn radius(&self) -> i32 {
        match self.kind {
            obj::HOUSE => 1150,
            obj::ROCK => 420,
            obj::SPIRE => 480,
            obj::CRYSTAL => 330,
            _ => 230,
        }
    }
    /// How high one must be to pass over it, 1/256 m.
    pub fn height(&self) -> i32 {
        match self.kind {
            obj::ROCK => 500,
            obj::TREE | obj::FIR | obj::PALM | obj::HOUSE | obj::SPIRE => 1500,
            _ => 450,
        }
    }
    pub fn soft(&self) -> bool {
        self.kind >= obj::COW
    }
}

/// A point of the middle of the road.
#[derive(Clone, Copy, Default)]
pub struct Sample {
    /// 1/256 m.
    pub x: i32,
    pub z: i32,
    pub h: i32,
    /// Towards the next one.
    pub heading: i32,
    /// How fast to be here, m/s.
    pub speed: i32,
    pub wet: bool,
}

/// A convex piece of the road's surface, in one triangle.
#[derive(Clone, Copy, Default)]
pub struct Piece {
    pub first: u32,
    pub n: u8,
    /// 0: the triangle with x <= z, 1: the other.
    pub half: u8,
    pub colour: u8,
    /// Not worth drawing from afar.
    pub fine: bool,
}

pub struct World {
    pub track: &'static Track,
    /// 1/256 m.
    h: Vec<i16>,
    pub colour: Vec<[u8; 2]>,
    pub objs: Vec<Obj>,
    /// Pieces of cell c: pieces[start[c]..start[c + 1]].
    pub start: Vec<u32>,
    pub pieces: Vec<Piece>,
    pub points: Vec<[i32; 3]>,
    pub road: Vec<Sample>,
}

fn hash(x: i32, z: i32, k: i32) -> u32 {
    let h = (x as u32).wrapping_mul(0x9E37_79B1) ^ (z as u32).wrapping_mul(0x85EB_CA6B) ^ (k as u32).wrapping_mul(0xC2B2_AE35);
    (h ^ h >> 15).wrapping_mul(0x2C1B_3C6D) >> 12
}
/// Smooth noise, -256..256, with bumps `size` cells wide.
fn noise(x: i32, z: i32, size: i32, seed: i32) -> i32 {
    let (ix, iz) = (x.div_euclid(size), z.div_euclid(size));
    let smooth = |t: i32| {
        let t = t * 256 / size;
        (t * t * (768 - 2 * t)) >> 16
    };
    let (fx, fz) = (smooth(x.rem_euclid(size)), smooth(z.rem_euclid(size)));
    let at = |a: i32, b: i32| (hash(ix + a, iz + b, seed) & 511) as i32 - 256;
    let (a, b) = (at(0, 0) + (((at(1, 0) - at(0, 0)) * fx) >> 8), at(0, 1) + (((at(1, 1) - at(0, 1)) * fx) >> 8));
    a + (((b - a) * fz) >> 8)
}

impl World {
    pub fn empty() -> Self {
        World { track: &crate::tracks::TRACKS[0], h: Vec::new(), colour: Vec::new(), objs: Vec::new(), start: Vec::new(), pieces: Vec::new(), points: Vec::new(), road: Vec::new() }
    }

    /// Builds the land. `tick` is called now and then: this takes a moment.
    pub fn load(&mut self, t: &'static Track, seed: i32, tick: &mut dyn FnMut()) {
        self.track = t;
        self.trace(t);
        tick();
        self.raise(t, seed, tick);
        self.paint(t, seed);
        tick();
        self.pave(t, tick);
        self.furnish(t, seed);
        tick();
    }

    /// The middle of the road: a smooth closed curve through the track's points, cut in equal lengths.
    fn trace(&mut self, t: &Track) {
        const FINE: i32 = 32;
        let n = t.points.len();
        let p = |i: usize| (t.points[i % n].0 as i32 * 256, t.points[i % n].1 as i32 * 256);
        let mut fine: Vec<(i32, i32, i32)> = Vec::with_capacity(n * FINE as usize + 1);
        let mut length = 0;
        for i in 0..n {
            let (a, b, c, d) = (p(i + n - 1), p(i), p(i + 1), p(i + 2));
            for k in 0..FINE {
                let u = |a: i32, b: i32, c: i32, d: i32| {
                    let (a, b, c, d, k) = (a as i64, b as i64, c as i64, d as i64, k as i64);
                    let f = FINE as i64;
                    ((2 * b * f * f * f + (c - a) * k * f * f + (2 * a - 5 * b + 4 * c - d) * k * k * f + (3 * b - a - 3 * c + d) * k * k * k) / (2 * f * f * f)) as i32
                };
                let q = (u(a.0, b.0, c.0, d.0), u(a.1, b.1, c.1, d.1));
                if let Some(l) = fine.last() {
                    length += hypot(q.0 - l.0, q.1 - l.1);
                }
                fine.push((q.0, q.1, length));
            }
        }
        length += hypot(fine[0].0 - fine[fine.len() - 1].0, fine[0].1 - fine[fine.len() - 1].1);
        fine.push((fine[0].0, fine[0].1, length));
        let count = length / STRIDE;
        self.road.clear();
        let mut j = 0;
        for i in 0..count {
            let at = (length as i64 * i as i64 / count as i64) as i32;
            while fine[j + 1].2 <= at {
                j += 1;
            }
            let (a, b) = (fine[j], fine[j + 1]);
            let f = ((at - a.2) * 256) / (b.2 - a.2).max(1);
            self.road.push(Sample { x: a.0 + (((b.0 - a.0) * f) >> 8), z: a.1 + (((b.1 - a.1) * f) >> 8), ..Sample::default() });
        }
        let n = self.road.len();
        for i in 0..n {
            let b = self.road[(i + 1) % n];
            let a = &mut self.road[i];
            a.heading = heading(b.x - a.x, b.z - a.z);
        }
        // how fast the bends can be taken: radius from the change of heading over 20 m, then braking backwards from each
        for i in 0..n {
            let turn = wrap(self.road[(i + 1) % n].heading - self.road[(i + n - 1) % n].heading).abs().max(64);
            let radius = 20 * 10430 / turn; // m
            self.road[i].speed = (sqrt((13 * t.grip.max(60) / 100 * radius) as u64) as i32).min(radius * 13 / 10).clamp(9, 60);
        }
        for i in (0..2 * n).rev() {
            let next = self.road[(i + 1) % n].speed;
            let most = sqrt((next * next + 170) as u64) as i32;
            let s = &mut self.road[i % n];
            s.speed = s.speed.min(most);
        }
    }

    /// Hills, the road smoothed into them, and its ramps.
    fn raise(&mut self, t: &Track, seed: i32, tick: &mut dyn FnMut()) {
        let (high, wide) = t.rough;
        self.h.clear();
        for z in 0..V as i32 {
            for x in 0..V as i32 {
                let n = noise(x, z, wide, seed) + noise(x, z, (wide / 2).max(2), seed + 1) * 2 / 5 + noise(x, z, 2, seed + 2) / 14;
                let mut h = n * high * 5 / 8;
                if let Some((mx, mz, r, up)) = t.mountain {
                    let d = hypot(x * 10 - mx, z * 10 - mz);
                    if d < r {
                        // a cone with a hollow at the top
                        let k = (r - d) * 256 / r;
                        h += if k > 205 { up * 205 - (k - 205) * up * 3 / 2 } else { up * k };
                    }
                }
                self.h.push(h.clamp(-32_000, 32_000) as i16);
            }
        }
        tick();
        let n = self.road.len();
        let mut level: Vec<i32> = self.road.iter().map(|s| self.height(s.x, s.z)).collect();
        for _ in 0..2 {
            let old = level.clone();
            for i in 0..n {
                level[i] = (0..9).map(|k| old[(i + n + k - 4) % n]).sum::<i32>() / 9;
            }
        }
        if t.afloat {
            level.fill(t.sea - 400);
        }
        for &(at, dm) in t.jumps {
            let j = at as usize * n / 100;
            let up = dm as i32 * 256 / 10;
            // the drop leads down to what the road was, over a short way
            for (k, part) in [(0, 1), (1, 2), (2, 3), (3, 4)] {
                level[(j + k) % n] += up * part / 4;
            }
        }
        if t.sea != i32::MIN && t.allowed & 1 == 1 {
            // wheels need a dry road
            for l in &mut level {
                *l = (*l).max(t.sea + 500);
            }
        }
        for (s, l) in self.road.iter_mut().zip(&level) {
            s.h = (*l).max(t.sea);
            s.wet = *l <= t.sea;
        }
        // the land goes to the road's height beside it
        let mut near: Vec<(i32, i32)> = Vec::new();
        near.resize(V * V, (i32::MAX, 0));
        for i in 0..n {
            let (a, b) = (self.road[i], self.road[(i + 1) % n]);
            let (la, lb) = (level[i], level[(i + 1) % n]);
            let (dx, dz) = (b.x - a.x, b.z - a.z);
            let square = (dx * dx + dz * dz).max(1);
            for vz in (a.z / CELL - 4).max(0)..=(a.z / CELL + 5).min(N as i32) {
                for vx in (a.x / CELL - 4).max(0)..=(a.x / CELL + 5).min(N as i32) {
                    let (px, pz) = (vx * CELL - a.x, vz * CELL - a.z);
                    let f = ((px as i64 * dx as i64 + pz as i64 * dz as i64) * 256 / square as i64).clamp(0, 256) as i32;
                    let d = hypot(px - ((dx * f) >> 8), pz - ((dz * f) >> 8));
                    let e = &mut near[vz as usize * V + vx as usize];
                    if d < e.0 {
                        *e = (d, la + (((lb - la) * f) >> 8));
                    }
                }
            }
            if i % 32 == 0 {
                tick();
            }
        }
        let flat = t.half + 1500;
        let far = flat + 6500;
        for (h, &(d, l)) in self.h.iter_mut().zip(&near) {
            if d < far {
                let k = if d <= flat { 0 } else { (d - flat) * 256 / (far - flat) };
                *h = (l + (((*h as i32 - l) * k) >> 8)) as i16;
            }
            if (*h as i32) < t.sea {
                *h = t.sea as i16;
            }
        }
        // where the road is, for the furniture
        self.objs.clear();
        self.objs.resize(N * N, Obj::default());
        for z in 0..N {
            for x in 0..N {
                let d = [0, 1, V, V + 1].map(|k| near[z * V + x + k].0).into_iter().min().unwrap_or(0);
                // for now: how many metres from it
                self.objs[z * N + x].vary = (d / 256).min(255) as u8;
            }
        }
    }

    fn corners(&self, x: usize, z: usize) -> [i32; 4] {
        let k = z * V + x;
        [self.h[k] as i32, self.h[k + V] as i32, self.h[k + V + 1] as i32, self.h[k + 1] as i32]
    }
    /// Shade 0 (bright) to 4 of a slope: how much it rises over a cell to the east and to the north. The sun is in the south-west.
    fn shade(dx: i32, dz: i32) -> i32 {
        (2 * 512 + 256 - dx - dz * 2 / 3).div_euclid(512).clamp(0, 4)
    }

    fn paint(&mut self, t: &Track, seed: i32) {
        self.colour.clear();
        for z in 0..N {
            for x in 0..N {
                let [a, b, c, d] = self.corners(x, z);
                let patch = noise(x as i32, z as i32, 5, seed + 9) + (hash(x as i32, z as i32, 3) & 127) as i32 - 64 > 40;
                let one = |p: i32, q: i32, r: i32, dx: i32, dz: i32| {
                    if p <= t.sea && q <= t.sea && r <= t.sea {
                        return WATER + (hash(x as i32, z as i32, 5) & 1) as u8 * 4;
                    }
                    let m = if dx.abs() + dz.abs() > 1700 { 2 } else { patch as i32 };
                    let s = (Self::shade(dx, dz) + (hash(x as i32, z as i32, 4) & 3 == 0) as i32).min(4);
                    GROUND + (m * 20 + s * 4) as u8
                };
                self.colour.push([one(a, b, c, c - b, b - a), one(a, c, d, d - a, c - d)]);
            }
        }
    }

    /// Cuts the road's surface, its edges and the starting line along the triangles.
    fn pave(&mut self, t: &Track, tick: &mut dyn FnMut()) {
        self.points.clear();
        let mut found: Vec<(u16, Piece)> = Vec::new();
        let n = self.road.len();
        // each side of the road at a point, square to the way through it
        let side = |s: &Self, i: usize, r: i32| {
            let (a, b) = (s.road[(i + n - 1) % n], s.road[i % n]);
            let h = a.heading + wrap(b.heading - a.heading) / 2;
            (b.x + ((cos(h) * r) >> 14), b.z - ((sin(h) * r) >> 14))
        };
        for i in 0..n {
            let half = t.half;
            let wet = self.road[i].wet && self.road[(i + 1) % n].wet;
            let mut strip = |s: &mut Self, l: i32, r: i32, from: i32, to: i32, colour: u8, shaded: bool, fine: bool| {
                let (a, b, c, d) = (side(s, i, l), side(s, i + 1, l), side(s, i + 1, r), side(s, i, r));
                let m = |p: (i32, i32), q: (i32, i32), f: i32| (p.0 + (((q.0 - p.0) * f) >> 8), p.1 + (((q.1 - p.1) * f) >> 8));
                s.cut(&[m(a, b, from), m(a, b, to), m(d, c, to), m(d, c, from)], colour, shaded, fine, &mut found);
            };
            if !wet {
                strip(self, -half, half, -1, 257, ROAD + (i / 2 % 2) as u8 * 12, true, false);
            } else if i % 3 == 0 {
                // on the water: a dash of foam in the middle
                strip(self, -90, 90, 0, 150, WHITE_LINE, false, true);
            }
            if !wet {
                let k = KERB + (i % 2) as u8 * 4;
                strip(self, -half - 130, -half + 130, 0, 256, k, false, true);
                strip(self, half - 130, half + 130, 0, 256, k, false, true);
            }
            if i == 0 {
                for c in 0..8 {
                    let w = 2 * half / 8;
                    for r in 0..2 {
                        strip(self, -half + c * w, -half + (c + 1) * w, r * 32, r * 32 + 32, if (c + r) % 2 == 0 { WHITE_LINE } else { BLACK_LINE }, false, false);
                    }
                }
            }
            if i % 16 == 0 {
                tick();
            }
        }
        // sort by cell, keeping the order within each
        self.start.clear();
        self.start.resize(N * N + 1, 0);
        for (c, _) in &found {
            self.start[*c as usize + 1] += 1;
        }
        for i in 0..N * N {
            self.start[i + 1] += self.start[i];
        }
        let mut next = self.start.clone();
        self.pieces.clear();
        self.pieces.resize(found.len(), Piece::default());
        for (c, p) in found {
            let k = &mut next[c as usize];
            self.pieces[*k as usize] = p;
            *k += 1;
        }
    }

    /// One convex polygon of the plan (clockwise from above), cut along the triangles it lies on.
    fn cut(&mut self, q: &[(i32, i32)], colour: u8, shaded: bool, fine: bool, found: &mut Vec<(u16, Piece)>) {
        let (mut x0, mut x1, mut z0, mut z1) = (i32::MAX, i32::MIN, i32::MAX, i32::MIN);
        for p in q {
            (x0, x1, z0, z1) = (x0.min(p.0), x1.max(p.0), z0.min(p.1), z1.max(p.1));
        }
        for cz in (z0 / CELL).max(0)..=(z1 / CELL).min(N as i32 - 1) {
            for cx in (x0 / CELL).max(0)..=(x1 / CELL).min(N as i32 - 1) {
                let (ox, oz) = (cx * CELL, cz * CELL);
                let mut cell: Poly = Poly::new(q.iter().map(|p| (p.0 - ox, p.1 - oz)));
                // a hair too large, so that rounding leaves no gaps
                cell.clip(|p| p.0 + 3);
                cell.clip(|p| CELL + 3 - p.0);
                cell.clip(|p| p.1 + 3);
                cell.clip(|p| CELL + 3 - p.1);
                if cell.n < 3 {
                    continue;
                }
                let [a, b, c, d] = self.corners(cx as usize, cz as usize);
                for half in 0..2 {
                    let mut p = cell;
                    p.clip(|p| 3 + if half == 0 { p.1 - p.0 } else { p.0 - p.1 });
                    if p.n < 3 || p.area() < 4000 {
                        continue;
                    }
                    let (dx, dz) = if half == 0 { (c - b, b - a) } else { (d - a, c - d) };
                    let colour = if shaded { colour + (Self::shade(dx, dz) - 1).clamp(0, 2) as u8 * 4 } else { colour };
                    let first = self.points.len() as u32;
                    for &(x, z) in &p.p[..p.n] {
                        self.points.push([ox + x, a + ((dx * x) + (dz * z)) / CELL, oz + z]);
                    }
                    found.push(((cz as usize * N + cx as usize) as u16, Piece { first, n: p.n as u8, half, colour, fine }));
                }
            }
        }
    }

    fn furnish(&mut self, t: &Track, seed: i32) {
        let mut r = Rng(seed as u32 | 1);
        let clear = t.half / 256 + 3;
        for z in 0..N {
            for x in 0..N {
                let k = z * N + x;
                let away = self.objs[k].vary as i32;
                self.objs[k] = Obj::default();
                let roll = r.below(100);
                let o = Obj { kind: 0, x: 40 + r.below(80) as u8, z: 40 + r.below(80) as u8, vary: r.below(256) as u8 };
                if x < 1 || z < 1 || x > N - 2 || z > N - 2 || away <= clear {
                    continue;
                }
                let wet = self.colour[k][0] >= WATER || self.colour[k][1] >= WATER;
                let close = away <= clear + 9;
                let mut kind = obj::NONE;
                if !wet && !close && roll < t.dense {
                    kind = t.solid[r.below(t.solid.len() as u32) as usize];
                } else if close && roll < 13 {
                    // beside the road mostly what makes a good mess
                    kind = if roll < 9 { t.soft[r.below(t.soft.len() as u32) as usize] } else { t.solid[r.below(t.solid.len() as u32) as usize] };
                    if wet {
                        kind = if t.soft.contains(&obj::BUOY) { obj::BUOY } else { obj::NONE };
                    } else if kind == obj::BUOY {
                        kind = obj::NONE;
                    }
                    if kind == obj::HOUSE {
                        kind = obj::NONE; // needs more room
                    }
                }
                let [a, b, c, d] = self.corners(x, z);
                if kind == obj::HOUSE && (a - c).abs().max((b - d).abs()) > 700 {
                    kind = obj::NONE;
                }
                self.objs[k] = Obj { kind, ..o };
            }
        }
        // buoys along the way on the water, boards at the sharp bends
        let n = self.road.len();
        let mut last = 0;
        for i in 0..n {
            let (s, next) = (self.road[i], self.road[(i + 2) % n]);
            let turn = wrap(next.heading - self.road[(i + n - 1) % n].heading);
            let put = |s: &mut Self, r: i32, kind: u8| {
                let (x, z) = (self_at(&s.road[i], r).0, self_at(&s.road[i], r).1);
                let k = (z / CELL) as usize * N + (x / CELL) as usize;
                if s.objs[k].kind == obj::NONE || kind != obj::BUOY {
                    // the corner of the cell keeps it off the road
                    s.objs[k] = Obj { kind, x: (x % CELL / 16) as u8, z: (z % CELL / 16) as u8, vary: 128 };
                }
            };
            if s.wet {
                if i % 3 == 0 {
                    put(self, t.half + 100, obj::BUOY);
                    put(self, -t.half - 100, obj::BUOY);
                }
            } else if turn.abs() > 6200 && i > last + 3 {
                last = i;
                let out = t.half + 900;
                put(self, if turn > 0 { -out } else { out }, if turn > 0 { obj::RIGHT } else { obj::LEFT });
            }
        }
    }

    /// Height and slopes (rise per metre, 1/65536, to the east and north) of the ground at a point, 1/256 m.
    pub fn ground(&self, x: i32, z: i32) -> (i32, i32, i32) {
        let (x, z) = (x.clamp(0, N as i32 * CELL - 1), z.clamp(0, N as i32 * CELL - 1));
        let (cx, cz) = (x / CELL, z / CELL);
        let (fx, fz) = (x - cx * CELL, z - cz * CELL);
        let [a, b, c, d] = self.corners(cx as usize, cz as usize);
        let (dx, dz) = if fx <= fz { (c - b, b - a) } else { (d - a, c - d) };
        (a + (dx * fx + dz * fz) / CELL, dx * 128 / 5, dz * 128 / 5)
    }
    pub fn height(&self, x: i32, z: i32) -> i32 {
        self.ground(x, z).0
    }
    /// The corner of the grid, 1/256 m.
    #[inline]
    pub fn vertex(&self, x: i32, z: i32) -> i32 {
        self.h[z as usize * V + x as usize] as i32
    }
    pub fn wet(&self, x: i32, z: i32) -> bool {
        let (cx, cz) = ((x / CELL).clamp(0, N as i32 - 1), (z / CELL).clamp(0, N as i32 - 1));
        let half = (x - cx * CELL > z - cz * CELL) as usize;
        (WATER..WATER + 8).contains(&self.colour[cz as usize * N + cx as usize][half])
    }
}

/// `r` to the right of a point of the road.
pub fn self_at(s: &Sample, r: i32) -> (i32, i32) {
    (s.x + ((cos(s.heading) * r) >> 14), s.z - ((sin(s.heading) * r) >> 14))
}

#[derive(Clone, Copy)]
struct Poly {
    p: [(i32, i32); 12],
    n: usize,
}
impl Poly {
    fn new(q: impl Iterator<Item = (i32, i32)>) -> Self {
        let mut s = Poly { p: [(0, 0); 12], n: 0 };
        for v in q.take(12) {
            s.p[s.n] = v;
            s.n += 1;
        }
        s
    }
    /// Keeps the part where `inside` is not negative.
    fn clip(&mut self, inside: impl Fn((i32, i32)) -> i32) {
        let old = *self;
        self.n = 0;
        for i in 0..old.n {
            let (a, b) = (old.p[i], old.p[(i + 1) % old.n]);
            let (da, db) = (inside(a), inside(b));
            let mut push = |v| {
                if self.n < 12 {
                    self.p[self.n] = v;
                    self.n += 1;
                }
            };
            if da >= 0 {
                push(a);
            }
            if (da > 0 && db < 0) || (da < 0 && db > 0) {
                let f = |p: i32, q: i32| p + ((q - p) as i64 * da as i64 / (da as i64 - db as i64)) as i32;
                push((f(a.0, b.0), f(a.1, b.1)));
            }
        }
    }
    fn area(&self) -> i64 {
        (0..self.n).map(|i| {
            let (a, b) = (self.p[i], self.p[(i + 1) % self.n]);
            a.0 as i64 * b.1 as i64 - b.0 as i64 * a.1 as i64
        }).sum::<i64>().abs()
    }
}
