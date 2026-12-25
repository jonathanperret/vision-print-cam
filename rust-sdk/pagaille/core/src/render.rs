//! The land in 3D: cells from far to near, in each the ground, the road on it, then what stands there. Flat colours, no depth buffer.
use crate::palette::{self, CLOUD, DUST, HILLS, KERB, PART, SHADOW, SKIES, SKY, THING, WATER, mat, part};
use crate::race::Race;
use crate::world::{CELL, N, Obj, World, obj};
use crate::models;
use alloc::{vec, vec::Vec};
use drive_core::fixed::{cos, sin, wrap};
use drive_core::raster::{P2, Raster, rect, span};
use drive_core::{HEIGHT, Pixels, WIDTH};

/// Focal length in pixels, and the middle of the picture.
pub const FOCAL: i32 = 200;
pub const MID_X: i32 = 160;
pub const MID_Y: i32 = 120;
/// Nothing nearer than this is drawn, 1/256 m.
pub const NEAR: i32 = 90;
/// Cells drawn around the camera.
const R: i32 = 17;
const SIDE: usize = 2 * R as usize + 4;

/// A point or vector: right, up, forward as the camera sees it, 1/256 m.
pub type V = [i32; 3];

#[derive(Clone, Copy, Default)]
pub struct Camera {
    /// 1/256 m.
    pub x: i32,
    pub y: i32,
    pub z: i32,
    pub heading: i32,
    /// Up is positive.
    pub pitch: i32,
}

/// A frame of reference in camera space: origin 1/256 m, axes 4096 = 1.
#[derive(Clone, Copy)]
pub struct Frame {
    pub o: V,
    x: V,
    y: V,
    z: V,
}
fn blend(a: V, p: i32, b: V, q: i32) -> V {
    [(a[0] * p + b[0] * q) >> 12, (a[1] * p + b[1] * q) >> 12, (a[2] * p + b[2] * q) >> 12]
}
impl Frame {
    #[inline]
    pub fn at(&self, x: i32, y: i32, z: i32) -> V {
        let c = |i: usize| self.o[i] + ((self.x[i] * x + self.y[i] * y + self.z[i] * z) >> 12);
        [c(0), c(1), c(2)]
    }
    pub fn moved(&self, x: i32, y: i32, z: i32) -> Frame {
        Frame { o: self.at(x, y, z), ..*self }
    }
    pub fn turned(&self, heading: i32) -> Frame {
        let (s, c) = (sin(heading) >> 2, cos(heading) >> 2);
        Frame { o: self.o, x: blend(self.x, c, self.z, -s), y: self.y, z: blend(self.x, s, self.z, c) }
    }
    pub fn pitched(&self, pitch: i32, roll: i32) -> Frame {
        let (sp, cp, sr, cr) = (sin(pitch) >> 2, cos(pitch) >> 2, sin(roll) >> 2, cos(roll) >> 2);
        let z = blend(self.z, cp, self.y, sp);
        let y = blend(self.y, cp, self.z, -sp);
        Frame { o: self.o, x: blend(self.x, cr, y, -sr), y: blend(y, cr, self.x, sr), z }
    }
}

#[inline]
pub fn project(v: V) -> P2 {
    let z = v[2].max(16);
    (MID_X * 16 + v[0] * (FOCAL * 16) / z, MID_Y * 16 - v[1] * (FOCAL * 16) / z)
}

/// South, east, north, west, top; corners clockwise as seen from outside.
static BOX_FACES: [[u8; 4]; 5] = [[0, 4, 5, 1], [1, 5, 6, 2], [2, 6, 7, 3], [3, 7, 4, 0], [7, 6, 5, 4]];
/// Eight points on a circle of radius 16.
pub static ROUND: [(i32, i32); 8] = [(-6, 15), (6, 15), (15, 6), (15, -6), (6, -15), (-6, -15), (-15, -6), (-15, 6)];

/// Do these corners go clockwise on the screen? In 32 bits when the numbers allow it, as they nearly always do.
#[inline]
fn clockwise(a: P2, b: P2, c: P2) -> bool {
    let small = |p: P2| ((p.0 + 0x3000) as u32) < 0x6000 && ((p.1 + 0x3000) as u32) < 0x6000;
    if small(a) && small(b) && small(c) {
        (b.0 - a.0) * (c.1 - a.1) > (b.1 - a.1) * (c.0 - a.0)
    } else {
        (b.0 - a.0) as i64 * (c.1 - a.1) as i64 > (b.1 - a.1) as i64 * (c.0 - a.0) as i64
    }
}

pub struct Pen<'a> {
    pub buf: &'a mut Pixels,
    pub r: &'a mut Raster,
}
impl Pen<'_> {
    /// A convex polygon in camera space. `cull`: only when its corners go clockwise as seen.
    pub fn face(&mut self, v: &[V], colour: u8, cull: bool, sparse: bool) {
        if let &[a, b, c, d] = v
            && a[2].min(b[2]).min(c[2]).min(d[2]) >= NEAR
        {
            // most of them, without an array to clear first
            let p = [project(a), project(b), project(c), project(d)];
            if !cull || clockwise(p[0], p[1], p[2]) || clockwise(p[0], p[2], p[3]) {
                self.r.fill(self.buf, &p, colour, sparse);
            }
            return;
        }
        let mut p = [(0, 0); 16];
        let mut n = 0;
        if v.iter().all(|c| c[2] >= NEAR) {
            for c in v {
                p[n] = project(*c);
                n += 1;
            }
        } else {
            for i in 0..v.len() {
                let (a, b) = (v[i], v[(i + 1) % v.len()]);
                if a[2] >= NEAR {
                    p[n] = project(a);
                    n += 1;
                }
                if (a[2] >= NEAR) != (b[2] >= NEAR) {
                    let t = (((NEAR - a[2]) as i64) << 12) / (b[2] - a[2]) as i64;
                    let m = |i: usize| a[i] + (((b[i] - a[i]) as i64 * t) >> 12) as i32;
                    p[n] = project([m(0), m(1), NEAR]);
                    n += 1;
                }
            }
        }
        if n >= 3 && !(cull && Raster::winding(&p[..n]) <= 0) {
            self.r.fill(self.buf, &p[..n], colour, sparse);
        }
    }
    /// A box whose top may differ from its bottom: x0 x1 z0 z1 of each, colours S E N W top.
    pub fn taper(&mut self, f: &Frame, a: &[i32; 4], y0: i32, b: &[i32; 4], y1: i32, colours: [u8; 5]) {
        let v = [
            f.at(a[0], y0, a[2]), f.at(a[1], y0, a[2]), f.at(a[1], y0, a[3]), f.at(a[0], y0, a[3]),
            f.at(b[0], y1, b[2]), f.at(b[1], y1, b[2]), f.at(b[1], y1, b[3]), f.at(b[0], y1, b[3]),
        ];
        let near = v.iter().any(|c| c[2] < NEAR);
        let p = v.map(project); // of no use when it is near, but that is rare
        for (f, &colour) in BOX_FACES.iter().zip(&colours) {
            if near {
                self.face(&f.map(|i| v[i as usize]), colour, true, false);
            } else {
                let c = f.map(|i| p[i as usize]);
                if clockwise(c[0], c[1], c[2]) || clockwise(c[0], c[2], c[3]) {
                    self.r.fill(self.buf, &c, colour, false);
                }
            }
        }
    }
    /// An upright rectangle facing the camera: from y0 to y1 above `o`, `x` to the side, `w` wide; at least a pixel wide.
    pub fn post(&mut self, o: V, x: i32, y0: i32, y1: i32, w: i32, colour: u8) {
        if o[2] < NEAR {
            return;
        }
        let (cx, a) = project([o[0] + x, o[1] + y0, o[2]]);
        let b = MID_Y * 16 - (o[1] + y1) * (FOCAL * 16) / o[2];
        let hw = (w * (FOCAL * 8) / o[2]).max(8);
        self.r.fill(self.buf, &[(cx - hw, b), (cx + hw, b), (cx + hw, a), (cx - hw, a)], colour, false);
    }
    /// A round blob facing the camera.
    pub fn blob(&mut self, o: V, x: i32, y: i32, rx: i32, ry: i32, colour: u8, sparse: bool) {
        if o[2] < NEAR {
            return;
        }
        let (cx, cy) = project([o[0] + x, o[1] + y, o[2]]);
        // radii in 1/16 pixel
        let (sx, sy) = (rx * (FOCAL * 16) / o[2], ry * (FOCAL * 16) / o[2]);
        let p = ROUND.map(|r| (cx + ((r.0 * sx) >> 4), cy - ((r.1 * sy) >> 4)));
        self.r.fill(self.buf, &p, colour, sparse);
    }
    /// A flat shape facing the camera: x and y from `o`, clockwise.
    fn flat<const K: usize>(&mut self, o: V, q: [(i32, i32); K], colour: u8) {
        if o[2] >= NEAR {
            let p = q.map(|(x, y)| project([o[0] + x, o[1] + y, o[2]]));
            self.r.fill(self.buf, &p, colour, false);
        }
    }

    /// What stands on the land, or flies over it. `o`: its foot; `f`: the same with axes, for solid things.
    fn thing(&mut self, f: &Frame, kind: u8, vary: u8, haze: u8, time: u32) {
        let o = f.o;
        let c = |m: u8| THING + m * 4 + haze;
        let big = 200 + vary as i32 / 3;
        let near = o[2] < 90 * 256;
        match kind {
            obj::TREE => {
                let h = big * 7;
                self.post(o, 0, 0, h / 2, 100, c(mat::TRUNK));
                self.blob(o, 0, h * 5 / 8, h * 3 / 8, h * 3 / 8, c(mat::LEAF_DARK), false);
                if near {
                    self.blob(o, -h / 12, h * 11 / 16, h / 4, h / 4, c(mat::LEAF), false);
                }
            }
            obj::FIR => {
                let h = big * 9;
                self.post(o, 0, 0, h / 5, 90, c(mat::TRUNK));
                for i in 0..if near { 3 } else { 1 } {
                    let (y0, y1, w) = if near { (h * (1 + 2 * i) / 8, h * (5 + i + (i == 2) as i32) / 8, h * (7 - 2 * i) / 26) } else { (h / 8, h, h / 4) };
                    self.flat(o, [(0, y1), (w, y0), (-w, y0)], c(mat::LEAF_DARK));
                    self.flat(o, [(0, y1), (w / 5, y0), (-w, y0)], c(mat::LEAF));
                }
            }
            obj::PALM => {
                let (h, bend) = (big * 8, vary as i32 * 2 - 256);
                self.flat(o, [(bend / 2 - 40, h / 2), (bend / 2 + 40, h / 2), (60, 0), (-60, 0)], c(mat::TRUNK));
                self.flat(o, [(bend - 30, h), (bend + 30, h), (bend / 2 + 40, h / 2), (bend / 2 - 40, h / 2)], c(mat::TRUNK));
                for (dx, dy) in [(-620, -120), (620, -160), (-460, 260), (480, 240), (-340, -420), (360, -400)] {
                    let m = if dy > 0 { mat::LEAF } else { mat::LEAF_DARK };
                    self.r_leaf(o, bend, h, dx, dy, c(m));
                }
            }
            obj::CACTUS => {
                let h = big * 4;
                self.post(o, 0, 0, h, 190, c(mat::LEAF_DARK));
                self.post(o, -40, 0, h, 80, c(mat::LEAF));
                for (s, y) in [(-1, h / 3), (1, h / 2)] {
                    self.post(o, s * 190, y, y + 110, 240, c(mat::LEAF_DARK));
                    self.post(o, s * 270, y, y + h / 3, 110, c(mat::LEAF));
                }
            }
            obj::ROCK => {
                let g = f.turned(vary as i32 * 256);
                let (l, m, d) = (c(mat::STONE), c(mat::STONE_DARK), c(mat::STONE_DARK));
                self.taper(&g, &[-420, 400, -380, 400], -80, &[-260, 200, -160, 260], big * 2, [m, d, l, m, l]);
            }
            obj::SPIRE => {
                let g = f.turned(vary as i32 * 256);
                let (l, d) = (c(mat::STONE), c(mat::STONE_DARK));
                self.taper(&g, &[-460, 460, -420, 420], -100, &[-230, 260, -260, 200], big * 5, [l, d, d, l, l]);
                self.taper(&g, &[-230, 260, -260, 200], big * 5, &[-330, 300, -330, 260], big * 7, [l, d, d, l, l]);
            }
            obj::CRYSTAL => {
                for (x, h, w, m) in [(-190, 700, 130, mat::LEAF_DARK), (200, 900, 140, mat::LEAF_DARK), (0, 1400, 190, mat::LEAF)] {
                    self.flat(o, [(x, h), (x + w, h * 3 / 4), (x + w * 2 / 3, 0), (x - w * 2 / 3, 0), (x - w, h * 3 / 4)], c(m));
                }
            }
            obj::HOUSE => {
                let g = f.turned((vary as i32 & 3) * 0x4000 + 0x600);
                let (l, d) = (c(mat::WALL), c(mat::WALL_DARK));
                self.taper(&g, &[-760, 760, -560, 560], -200, &[-760, 760, -560, 560], 760, [l, d, d, l, l]);
                if near {
                    for (x, y, w, h, m) in [(-440, 300, 130, 260, mat::BLACK), (440, 300, 130, 260, mat::BLACK), (0, 0, 130, 520, mat::ROOF)] {
                        for s in [-1, 1] {
                            let q = [g.at(x - w, y, s * 562), g.at(x - w, y + h, s * 562), g.at(x + w, y + h, s * 562), g.at(x + w, y, s * 562)];
                            self.face(&if s < 0 { q } else { [q[3], q[2], q[1], q[0]] }, c(m), true, false);
                        }
                    }
                }
                self.taper(&g, &[-860, 860, -700, 700], 720, &[-700, 700, -20, 20], 1300, [c(mat::ROOF), c(mat::ROOF_DARK), c(mat::ROOF_DARK), c(mat::ROOF_DARK), c(mat::ROOF)]);
            }
            obj::COW => {
                let g = f.turned(vary as i32 * 256);
                let (w, b) = (c(mat::WHITE), c(mat::BLACK));
                for (x, z) in [(-80, 190), (80, 190), (-80, -190), (80, -190)] {
                    self.taper(&g, &[x - 28, x + 28, z - 28, z + 28], 0, &[x - 28, x + 28, z - 28, z + 28], 160, [b; 5]);
                }
                self.taper(&g, &[-120, 120, -260, 240], 150, &[-110, 110, -250, 230], 370, [w, w, w, b, w]);
                self.taper(&g, &[-122, 122, -120, 60], 190, &[-114, 114, -140, 40], 374, [b; 5]);
                self.taper(&g, &[-75, 75, 230, 420], 280, &[-70, 70, 220, 400], 460, [w, b, w, b, b]);
                self.taper(&g, &[-60, 60, 400, 440], 280, &[-60, 60, 390, 425], 350, [THING + mat::ROOF * 4 + haze; 5]);
            }
            obj::SNOWMAN => {
                self.blob(o, 0, 170, 210, 200, c(mat::WHITE), false);
                self.blob(o, 0, 430, 150, 140, c(mat::WHITE), false);
                self.blob(o, 0, 630, 110, 105, c(mat::WHITE), false);
                if near {
                    self.post(o, 0, 700, 730, 260, c(mat::BLACK));
                    self.post(o, 0, 720, 860, 160, c(mat::BLACK));
                    self.blob(o, -40, 650, 16, 16, c(mat::BLACK), false);
                    self.blob(o, 40, 650, 16, 16, c(mat::BLACK), false);
                    self.flat(o, [(0, 630), (120, 605), (0, 595)], c(mat::RED));
                    self.post(o, 0, 520, 560, 240, c(mat::RED));
                }
            }
            obj::ALIEN => {
                let wave = (sin(time as i32 * 1400 + vary as i32 * 999) * 90) >> 14;
                self.post(o, 0, 0, 330, 130, c(mat::GREEN));
                self.flat(o, [(150, 420 + wave), (190, 420 + wave), (60, 230), (40, 270)], c(mat::GREEN));
                self.flat(o, [(-190, 420 - wave), (-150, 420 - wave), (-40, 270), (-60, 230)], c(mat::GREEN));
                self.blob(o, 0, 450, 190, 150, c(mat::GREEN), false);
                if near {
                    self.blob(o, 0, 480, 80, 80, c(mat::WHITE), false);
                    self.blob(o, 0, 475, 34, 40, c(mat::BLACK), false);
                    self.post(o, 0, 580, 740, 20, c(mat::GREEN));
                    self.blob(o, 0, 750, 34, 34, c(mat::YELLOW), false);
                }
            }
            obj::CRATE => {
                let g = f.turned(vary as i32 * 256);
                self.taper(&g, &[-190, 190, -190, 190], 0, &[-190, 190, -190, 190], 380, [c(mat::WALL_DARK), c(mat::TRUNK), c(mat::TRUNK), c(mat::WALL_DARK), c(mat::WALL)]);
            }
            obj::BUOY => {
                let bob = (sin(time as i32 * 500 + vary as i32 * 250) * 25) >> 14;
                self.blob(o, 0, 90 + bob, 190, 120, c(mat::RED), false);
                self.flat(o, [(-30, 460 + bob), (30, 460 + bob), (110, 150 + bob), (-110, 150 + bob)], c(mat::WHITE));
                self.blob(o, 0, 470 + bob, 50, 50, c(mat::YELLOW), false);
            }
            obj::LEFT | obj::RIGHT => {
                self.post(o, -330, 0, 260, 50, c(mat::BLACK));
                self.post(o, 330, 0, 260, 50, c(mat::BLACK));
                self.post(o, 0, 240, 700, 1000, c(mat::RED));
                let s = if kind == obj::LEFT { -1 } else { 1 };
                for x in [-300, 0, 300] {
                    let q = [(x - s * 70, 660), (x + s * 20, 660), (x + s * 120, 470), (x + s * 30, 470)];
                    let r = [(x + s * 30, 470), (x + s * 120, 470), (x + s * 20, 280), (x - s * 70, 280)];
                    self.flat(o, q, c(mat::WHITE));
                    self.flat(o, r, c(mat::WHITE));
                }
            }
            _ => {}
        }
    }
    /// One frond of a palm tree, bent.
    fn r_leaf(&mut self, o: V, x: i32, y: i32, dx: i32, dy: i32, colour: u8) {
        self.flat(o, [(x, y + 40), (x + dx * 2 / 3, y + dy * 2 / 3 + 130), (x + dx, y + dy), (x, y - 40)], colour);
    }
}

#[derive(Clone, Copy, Default)]
struct Vertex {
    v: V,
    p: P2,
    frame: u32,
}
/// A thing that moves, and the cell with which it is drawn.
#[derive(Clone, Copy)]
enum Mover {
    Racer(u8),
    Debris(u8),
    /// One of the two posts of the starting line, and the banner.
    Arch(u8),
}

pub struct Renderer {
    pub raster: Raster,
    /// On the heap: the camera's stack is 56 KB.
    grid: Vec<Vertex>,
    frame: u32,
    /// How far each column and each row of the grid is to the right and ahead: a corner is the sum of two.
    columns: [(i32, i32); SIDE],
    /// Room for the corners of one piece of road: kept, so that it is not cleared each time.
    corners: [V; 12],
    flat: [P2; 12],
    rows: [(i32, i32); SIDE],
}

pub struct Scene<'a> {
    pub world: &'a World,
    pub race: &'a Race,
    pub time: u32,
    /// The player's vehicle is not drawn: seen from inside.
    pub inside: bool,
    /// The camera is behind the player.
    pub chase: bool,
}

impl Renderer {
    pub fn new() -> Self {
        Renderer { raster: Raster::new(), grid: vec![Vertex::default(); SIDE * SIDE], frame: 0, corners: [[0; 3]; 12], flat: [(0, 0); 12], columns: [(0, 0); SIDE], rows: [(0, 0); SIDE] }
    }

    /// `tick` is called some thirty times on the way.
    pub fn draw(&mut self, buf: &mut Pixels, cam: &Camera, s: &Scene, tick: &mut dyn FnMut()) {
        self.raster.polygons = 0;
        self.frame += 1;
        let w = s.world;
        let (sh, ch, sp, cp) = (sin(cam.heading), cos(cam.heading), sin(cam.pitch), cos(cam.pitch));
        let look = |dx: i32, dy: i32, dz: i32| -> V {
            let ahead = (dx * sh + dz * ch) >> 14;
            [(dx * ch - dz * sh) >> 14, (dy * cp - ahead * sp) >> 14, (dy * sp + ahead * cp) >> 14]
        };
        let axes = |heading: i32| {
            let (s, c) = (sin(heading) >> 2, cos(heading) >> 2);
            Frame { o: [0; 3], x: look(c, 0, -s), y: look(0, 4096, 0), z: look(s, 0, c) }
        };
        let upright = axes(0);
        sky(buf, &mut self.raster, cam, w.track.theme.stars);
        tick();

        // what moves, each with the cell in which it is drawn: the one three metres nearer to the camera, so that the ground there
        // does not cover its wheels
        let mut movers: [(i32, i32, i32, Mover); 14] = [(0, 0, 0, Mover::Arch(0)); 14];
        let mut n = 0;
        let mut add = |x: i32, z: i32, near: i32, m: Mover| {
            let (dx, dz) = (cam.x - x, cam.z - z);
            let d = drive_core::fixed::hypot(dx, dz).max(1);
            if d > (R + 1) * CELL {
                return;
            }
            let k = near.min(d);
            let (x, z) = (x + (dx as i64 * k as i64 / d as i64) as i32, z + (dz as i64 * k as i64 / d as i64) as i32);
            movers[n] = (x.div_euclid(CELL), z.div_euclid(CELL), d, m);
            n += 1;
        };
        for i in s.inside as usize..s.race.count {
            let r = &s.race.racers[i];
            // whoever follows so closely that they are between the camera and the player is left out
            let ahead = (((r.x >> 8) - cam.x) as i64 * sh as i64 + ((r.z >> 8) - cam.z) as i64 * ch as i64) >> 14;
            if s.chase && i > 0 && ahead < 1300 {
                continue;
            }
            add(r.x >> 8, r.z >> 8, 800, Mover::Racer(i as u8));
        }
        for (i, d) in s.race.debris.iter().enumerate().filter(|d| d.1.left > 0) {
            add(d.x >> 8, d.z >> 8, 500, Mover::Debris(i as u8));
        }
        let line = w.road[0];
        for i in 0..2 {
            let (x, z) = crate::world::self_at(&line, [-1, 1][i] * (w.track.half + 200));
            add(x, z, 300, Mover::Arch(i as u8));
        }
        movers[..n].sort_unstable_by_key(|m| -m.2);
        let movers = &movers[..n];

        let (cx, cz) = (cam.x.div_euclid(CELL), cam.z.div_euclid(CELL));
        let (bx, bz) = (cx - R - 1, cz - R - 1);
        for i in 0..SIDE as i32 {
            let (dx, dz) = ((bx + i) * CELL - cam.x, (bz + i) * CELL - cam.z);
            self.columns[i as usize] = (dx * ch, dx * sh);
            self.rows[i as usize] = (-dz * sh, dz * ch);
        }
        let half = (CELL / 2 * (ch - sh), CELL / 2 * (sh + ch));
        // rows square to the direction in which the camera mostly looks
        let deep_z = ch.abs() >= sh.abs();
        let forward = if deep_z { ch.signum() } else { sh.signum() };
        for d in (-2..=R).rev() {
            tick();
            for m in (0..=R).rev() {
                for side in [-1, 1] {
                    if m == 0 && side == 1 {
                        continue;
                    }
                    let (x, z) = if deep_z { (cx + m * side, cz + d * forward) } else { (cx + d * forward, cz + m * side) };
                    if (x as u32) >= N as u32 || (z as u32) >= N as u32 {
                        continue;
                    }
                    // the cell's middle: in view?
                    let (c, r) = (self.columns[(x - bx) as usize], self.rows[(z - bz) as usize]);
                    let ahead = (c.1 + r.1 + half.1) >> 14;
                    let aside = (c.0 + r.0 + half.0) >> 14;
                    if ahead < -1800 || ahead > R * CELL || aside.abs() > ahead.max(0) * 13 / 16 + 3200 {
                        continue;
                    }
                    self.cell(buf, cam, s, x, z, (bx, bz), (sp, cp), ahead, &look, &upright, &axes, movers);
                }
            }
        }
    }

    fn cell(
        &mut self, buf: &mut Pixels, cam: &Camera, s: &Scene, x: i32, z: i32, base: (i32, i32), tilt: (i32, i32), ahead: i32, look: &impl Fn(i32, i32, i32) -> V, upright: &Frame,
        axes: &impl Fn(i32) -> Frame, movers: &[(i32, i32, i32, Mover)],
    ) {
        let w = s.world;
        let k = z as usize * N + x as usize;
        let haze = match ahead / CELL {
            ..=6 => 0,
            7..=9 => 1,
            10..=13 => 2,
            _ => 3,
        };
        let frame = self.frame;
        let (sp, cp) = tilt;
        let first = (z - base.1) as usize * SIDE + (x - base.0) as usize;
        let place = [first, first + SIDE, first + SIDE + 1, first + 1];
        for (&i, (x, z)) in place.iter().zip([(x, z), (x, z + 1), (x + 1, z + 1), (x + 1, z)]) {
            let e = &mut self.grid[i];
            if e.frame != frame {
                e.frame = frame;
                let (c, r) = (self.columns[(x - base.0) as usize], self.rows[(z - base.1) as usize]);
                let (dy, ahead) = (w.vertex(x, z) - cam.y, (c.1 + r.1) >> 14);
                e.v[0] = (c.0 + r.0) >> 14;
                e.v[1] = (dy * cp - ahead * sp) >> 14;
                e.v[2] = (dy * sp + ahead * cp) >> 14;
                if e.v[2] >= NEAR {
                    e.p = project(e.v);
                }
            }
        }
        let grid = &self.grid;
        let q = place.map(|i| &grid[i]);
        let mut pen = Pen { buf, r: &mut self.raster };
        let mut colours = w.colour[k];
        for c in &mut colours {
            if (WATER..WATER + 8).contains(c) && (s.time / 24 + k as u32 * 7) % 4 == 0 {
                *c = WATER + (WATER + 4 - *c); // ripples
            }
            *c += haze;
        }
        let near = q.iter().any(|v| v.v[2] < NEAR);
        // which halves face the camera
        let mut seen = [true; 2];
        if near {
            pen.face(&[q[0].v, q[1].v, q[2].v], colours[0], true, false);
            pen.face(&[q[0].v, q[2].v, q[3].v], colours[1], true, false);
        } else {
            let p = q.map(|v| v.p);
            seen = [clockwise(p[0], p[1], p[2]), clockwise(p[0], p[2], p[3])];
            if seen == [true; 2] && colours[0] == colours[1] && clockwise(p[0], p[1], p[3]) && clockwise(p[1], p[2], p[3]) {
                pen.r.fill(pen.buf, &p, colours[0], false);
            } else {
                if seen[0] {
                    pen.r.fill(pen.buf, &p[..3], colours[0], false);
                }
                if seen[1] {
                    pen.r.fill(pen.buf, &[p[0], p[2], p[3]], colours[1], false);
                }
            }
        }
        for piece in &w.pieces[w.start[k] as usize..w.start[k + 1] as usize] {
            if !seen[piece.half as usize] || (piece.fine && haze > 1) {
                continue;
            }
            let n = piece.n as usize;
            let points = &w.points[piece.first as usize..piece.first as usize + n];
            if near {
                for (v, p) in self.corners.iter_mut().zip(points) {
                    *v = look(p[0] - cam.x, p[1] - cam.y, p[2] - cam.z);
                }
                pen.face(&self.corners[..n], piece.colour + haze, true, false);
            } else {
                for (s, p) in self.flat.iter_mut().zip(points) {
                    *s = project(look(p[0] - cam.x, p[1] - cam.y, p[2] - cam.z));
                }
                pen.r.fill(pen.buf, &self.flat[..n], piece.colour + haze, false);
            }
        }
        let o: Obj = w.objs[k];
        if o.kind != obj::NONE && !s.race.gone[k] {
            let (ox, oz) = (x * CELL + o.x as i32 * 16, z * CELL + o.z as i32 * 16);
            let f = Frame { o: look(ox - cam.x, w.height(ox, oz) - cam.y, oz - cam.z), ..*upright };
            pen.thing(&f, o.kind, o.vary, haze, s.time);
        }
        for m in movers.iter().filter(|m| m.0 == x && m.1 == z) {
            match m.3 {
                Mover::Racer(i) => {
                    let r = &s.race.racers[i as usize];
                    let (px, pz) = (r.x >> 8, r.z >> 8);
                    let ground = w.height(px, pz);
                    let up = (r.y >> 8).max(ground);
                    let f = Frame { o: look(px - cam.x, up - cam.y, pz - cam.z), ..axes(r.angle()) };
                    // the shadow lies on the ground, so it shows how high the thing is
                    let (sn, cs) = (sin(r.angle()), cos(r.angle()));
                    let (l, wd) = models::size(r.kind);
                    let corner = |a: i32, b: i32| {
                        let (x, z) = (px + ((sn * a + cs * b) >> 14), pz + ((cs * a - sn * b) >> 14));
                        look(x - cam.x, w.height(x, z) + 12 - cam.y, z - cam.z)
                    };
                    pen.face(&[corner(-l, -wd), corner(l, -wd), corner(l, wd), corner(-l, wd)], SHADOW, false, true);
                    if r.boosting || (r.slide.abs() > 4 << 16 && r.air == 0 && r.y >> 8 <= ground + 60) {
                        // dust, or fire
                        for i in 0..3 {
                            let t = (s.time as i32 * 5 + i * 21) % 64;
                            let c = if r.boosting { PART + 2 * if i == 1 { part::YELLOW } else { part::RED } } else if r.wet { PART + 2 * part::WHITE } else { DUST };
                            let o = f.at((i - 1) * 110, 110 + t * 3, -l - t * 9);
                            pen.blob(o, 0, 0, 60 + t * 3, 50 + t * 2, c, t > 30);
                        }
                    }
                    let spun = f.pitched(r.pitch, r.roll + r.spin * r.spin * 28);
                    models::draw(&mut pen, &spun, r, s.time);
                }
                Mover::Debris(i) => {
                    let d = &s.race.debris[i as usize];
                    let f = Frame { o: look((d.x >> 8) - cam.x, (d.y >> 8) - cam.y, (d.z >> 8) - cam.z), ..*upright };
                    let t = d.left as i32;
                    pen.thing(&f.pitched(t * 1500, t * 900), d.kind, 128, 0, s.time);
                }
                Mover::Arch(i) => {
                    // the banner goes with the post that is further away; it never touches anything
                    let line = w.road[0];
                    let half = w.track.half + 200;
                    let post = |i: i32| crate::world::self_at(&line, i * half);
                    let at = |p: (i32, i32), y: i32| look(p.0 - cam.x, y - cam.y, p.1 - cam.z);
                    let (a, b) = (post(-1), post(1));
                    let p = [a, b][i as usize];
                    let foot = w.height(p.0, p.1);
                    let top = w.height(line.x, line.z) + 1500;
                    pen.post(at(p, foot), 0, 0, top - foot, 110, KERB + haze);
                    if movers.iter().filter(|m| matches!(m.3, Mover::Arch(_))).next_back().is_some_and(|m| matches!(m.3, Mover::Arch(j) if j == i)) {
                        let m = |k: i32| (a.0 + (b.0 - a.0) * k / 8, a.1 + (b.1 - a.1) * k / 8);
                        for k in 0..8 {
                            let c = if k & 1 == 0 { palette::KERB + 4 } else { palette::KERB };
                            pen.face(&[at(m(k), top - 420), at(m(k), top), at(m(k + 1), top), at(m(k + 1), top - 420)], c + haze, false, false);
                        }
                    }
                }
            }
        }
    }
}

/// Sky, far hills, and the plain beyond the last cells.
fn sky(buf: &mut Pixels, r: &mut Raster, cam: &Camera, stars: bool) {
    // the horizon's row
    let y = MID_Y + sin(cam.pitch) * FOCAL / cos(cam.pitch).max(4000);
    let band = 11;
    for i in 0..SKIES as i32 {
        let top = if i == 0 { 0 } else { y - (SKIES as i32 - i) * band };
        let bottom = if i == SKIES as i32 - 1 { HEIGHT as i32 } else { y - (SKIES as i32 - 1 - i) * band };
        for row in top.max(0)..bottom.min(HEIGHT as i32) {
            span(buf, row as usize, 0, WIDTH, SKY + i as u8);
        }
    }
    // a pixel to the angle: a full turn is 2 pi focal lengths, about 1257 pixels
    let place = |a: i32| MID_X + wrap(a - cam.heading) * 1257 / 65536;
    if stars {
        let mut s = 0x1234_5678u32;
        for _ in 0..90 {
            s = s.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            let x = place((s >> 16) as i32);
            let up = (s & 0xff) as i32;
            rect(buf, x, y - 20 - up, 1 + (up & 1), 1, CLOUD);
        }
        // the Earth, for those who feel homesick
        let (x, h) = (place(0x3000) * 16, (y - 74) * 16);
        for (dx, dy, k, c) in [(0, 0, 17, crate::palette::hud::BLUE), (-40, 40, 7, crate::palette::hud::GREEN), (70, -50, 6, crate::palette::hud::GREEN), (0, -190, 4, crate::palette::hud::WHITE)] {
            r.fill(buf, &ROUND.map(|p| (x + dx + p.0 * k, h + dy + p.1 * k)), c, false);
        }
    } else {
        for i in 0..9 {
            let (x, h) = (place(i * 7300 + 900) * 16, (y - 52 - (i * 37) % 50) * 16);
            for (dx, w, t) in [(-300, 22, 6), (0, 30, 9), (330, 18, 5)] {
                r.fill(buf, &ROUND.map(|p| (x + dx + p.0 * w, h - p.1 * t)), CLOUD, false);
            }
        }
    }
    for i in 0..24 {
        let a = i * 65536 / 24;
        let x = place(a);
        if (-90..WIDTH as i32 + 90).contains(&x) {
            let up = 9 + (i * 29) % 17;
            r.fill(buf, &[((x - 60) * 16, (y + 1) * 16), ((x - 12) * 16, (y - up) * 16), ((x + 14) * 16, (y - up + 3) * 16), ((x + 66) * 16, (y + 1) * 16)], HILLS, false);
        }
    }
}
