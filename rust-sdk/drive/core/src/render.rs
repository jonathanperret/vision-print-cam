//! The town in 3D: tiles from far to near, in each the ground, then what stands on it. Flat colours, no depth buffer.
use crate::city::{GROUND, TOP};
use crate::fixed::{cos, sin};
use crate::map::{self, TILE, TILES, bilinear, kind, obj};
use crate::palette::{self, CAR, HAZE, mat, paint};
use crate::raster::{P2, Raster};
use crate::{HEIGHT, Pixels, WIDTH};

/// Focal length in pixels, and the middle of the picture.
pub const FOCAL: i32 = 200;
pub const MID_X: i32 = 160;
pub const MID_Y: i32 = 112;
/// Nothing nearer than this is drawn, 1/256 m.
const NEAR: i32 = 77;
/// Tiles drawn around the camera.
const RADIUS: i32 = 6;
/// Water lies this much under the banks.
const WATER_LEVEL: i32 = -2 * 256 - 50;

/// A point or vector: right, up, forward as the camera sees it, 1/256 m.
pub type V = [i32; 3];

#[derive(Clone, Copy, Default)]
pub struct Camera {
    /// 1/256 m.
    pub x: i32,
    pub y: i32,
    pub z: i32,
    pub heading: i32,
    /// Up is positive; roll to the right is positive.
    pub pitch: i32,
    pub roll: i32,
}

/// A car as drawn.
#[derive(Clone, Copy, Default)]
pub struct CarView {
    pub x: i32,
    pub y: i32,
    pub z: i32,
    pub heading: i32,
    pub pitch: i32,
    pub roll: i32,
    /// Body colour 0..4.
    pub colour: u8,
    pub van: bool,
    pub brake: bool,
    pub left: bool,
    pub right: bool,
    pub reverse: bool,
    /// Front wheels, angle.
    pub steer: i32,
}

pub struct Scene<'a> {
    pub cars: &'a [CarView],
    /// The player's car, drawn over everything: the camera follows it closely. None: seen from inside.
    pub own: Option<CarView>,
    /// Steps since the start, for everything that moves by itself.
    pub time: u32,
    /// How much lamps show, 0..256.
    pub lamps: i32,
    /// The minute of the day, for sun and moon.
    pub minutes: i32,
    /// Colour shown to traffic going north-south, then east-west: 0 red, 1 yellow, 2 green.
    pub signal: [u8; 2],
    /// Where pedestrians look out for a car: the player.
    pub player: (i32, i32),
    /// Headlight pool in front of this car.
    pub headlights: Option<CarView>,
    /// Marker for a delivery address.
    pub goal: Option<(i32, i32)>,
}

/// A frame of reference in camera space: origin 1/256 m, axes 4096 = 1.
#[derive(Clone, Copy)]
struct Frame {
    o: V,
    x: V,
    y: V,
    z: V,
}
/// a p + b q, with p and q 4096 = 1.
fn blend(a: V, p: i32, b: V, q: i32) -> V {
    [(a[0] * p + b[0] * q) >> 12, (a[1] * p + b[1] * q) >> 12, (a[2] * p + b[2] * q) >> 12]
}
/// From a to b, t of 256.
fn between(a: V, b: V, t: i32) -> V {
    [a[0] + (((b[0] - a[0]) * t) >> 8), a[1] + (((b[1] - a[1]) * t) >> 8), a[2] + (((b[2] - a[2]) * t) >> 8)]
}
impl Frame {
    #[inline]
    fn at(&self, x: i32, y: i32, z: i32) -> V {
        let c = |i: usize| self.o[i] + ((self.x[i] * x + self.y[i] * y + self.z[i] * z) >> 12);
        [c(0), c(1), c(2)]
    }
    fn moved(&self, x: i32, y: i32, z: i32) -> Frame {
        Frame { o: self.at(x, y, z), ..*self }
    }
    /// Turned about the vertical: `heading` as seen from above.
    fn turned(&self, heading: i32) -> Frame {
        let (s, c) = (sin(heading) >> 2, cos(heading) >> 2);
        Frame { o: self.o, x: blend(self.x, c, self.z, -s), y: self.y, z: blend(self.x, s, self.z, c) }
    }
    fn pitched(&self, pitch: i32, roll: i32) -> Frame {
        let (sp, cp, sr, cr) = (sin(pitch) >> 2, cos(pitch) >> 2, sin(roll) >> 2, cos(roll) >> 2);
        let z = blend(self.z, cp, self.y, sp);
        let y = blend(self.y, cp, self.z, -sp);
        Frame { o: self.o, x: blend(self.x, cr, y, -sr), y: blend(y, cr, self.x, sr), z }
    }
}

#[inline]
fn town(m: u8, haze: usize) -> u8 {
    m * HAZE as u8 + haze as u8
}
#[inline]
fn painted(p: u8, haze: usize) -> u8 {
    (CAR + p as usize * 2 + (haze >= 2) as usize) as u8
}
#[inline]
fn project(v: V) -> P2 {
    let z = v[2].max(16);
    (MID_X * 16 + v[0] * (FOCAL * 16) / z, MID_Y * 16 - v[1] * (FOCAL * 16) / z)
}
fn hash(x: i32, z: i32, k: i32) -> u32 {
    let h = (x as u32).wrapping_mul(0x9E37_79B1) ^ (z as u32).wrapping_mul(0x85EB_CA6B) ^ (k as u32).wrapping_mul(0xC2B2_AE35);
    (h ^ h >> 15).wrapping_mul(0x2C1B_3C6D) >> 12
}
fn haze_at(z: i32) -> usize {
    match z >> 8 {
        ..=64 => 0,
        65..=99 => 1,
        100..=134 => 2,
        135..=164 => 3,
        _ => 4,
    }
}

/// South, east, north, west, top; corners clockwise as seen from outside.
static BOX_FACES: [[u8; 4]; 5] = [[0, 4, 5, 1], [1, 5, 6, 2], [2, 6, 7, 3], [3, 7, 4, 0], [7, 6, 5, 4]];
/// Eight points on a circle of radius 16.
static ROUND: [(i32, i32); 8] = [(-6, 15), (6, 15), (15, 6), (15, -6), (6, -15), (-6, -15), (-15, -6), (-15, 6)];

/// Columns of 8 pixels, with the row from which down everything is covered by houses nearer than what is looked at.
struct Skyline([i16; WIDTH / 8]);
impl Skyline {
    /// Columns that a span of 1/16 pixels touches.
    fn columns(l: i32, r: i32) -> (usize, usize) {
        ((l >> 7).clamp(0, 40) as usize, ((r >> 7) + 1).clamp(0, 40) as usize)
    }
    /// Would something between l and r (1/16 pixel), nowhere higher than row `top`, be seen?
    fn sees(&self, l: i32, r: i32, top: i32) -> bool {
        let (a, b) = Self::columns(l, r);
        a < b && self.0[a..b].iter().any(|&s| top < s as i32)
    }
    /// A house front covers everything between l and r from row `top` down.
    fn cover(&mut self, l: i32, r: i32, top: i32) {
        if l >= r {
            return;
        }
        let top = top.clamp(0, HEIGHT as i32) as i16;
        // a column less on either side: walls lean when the camera does
        let (a, b) = (((l + 127) >> 7).max(0), (r >> 7).min(40));
        let a = if l > 0 { a + 1 } else { a };
        let b = if r < WIDTH as i32 * 16 { b - 1 } else { b };
        for c in a..b {
            let s = &mut self.0[c as usize];
            *s = (*s).min(top);
        }
    }
    /// The columns, in 1/16 pixel, between which row `y` can be seen.
    fn open(&self, y: i32) -> Option<(i32, i32)> {
        let a = self.0.iter().position(|&s| s as i32 > y)?;
        let b = self.0.iter().rposition(|&s| s as i32 > y)?;
        Some((a as i32 * 128, (b as i32 + 1) * 128))
    }
}

/// A tile to draw: where it is, whether its ground shows, and which of its objects do.
#[derive(Clone, Copy)]
struct Seen {
    x: i8,
    z: i8,
    ground: bool,
    objects: u64,
}

pub struct Renderer {
    pub raster: Raster,
    /// Tiles in the last picture.
    pub tiles: u32,
    /// Draw what houses hide as well, for the test that it makes no difference.
    pub all: bool,
}

struct Pen<'a> {
    buf: &'a mut Pixels,
    r: &'a mut Raster,
}

impl Pen<'_> {
    /// A convex polygon in camera space. `cull`: only when its corners go clockwise as seen.
    fn face(&mut self, v: &[V], colour: u8, cull: bool, sparse: bool) {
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
                    let t = ((NEAR - a[2]) << 12) / (b[2] - a[2]);
                    let m = |i: usize| a[i] + (((b[i] - a[i]) as i64 * t as i64) >> 12) as i32;
                    p[n] = project([m(0), m(1), NEAR]);
                    n += 1;
                }
            }
        }
        if n >= 3 && !(cull && Raster::winding(&p[..n]) <= 0) {
            self.r.fill(self.buf, &p[..n], colour, sparse);
        }
    }
    /// Faces of a solid by corner numbers, each corner projected once.
    fn solid<const N: usize>(&mut self, v: &[V; N], faces: &[([u8; 4], u8)]) {
        let near = v.iter().any(|c| c[2] < NEAR);
        let mut p = [(0, 0); N];
        if !near {
            for i in 0..N {
                p[i] = project(v[i]);
            }
        }
        for (f, colour) in faces {
            let n = if f[3] == f[2] { 3 } else { 4 };
            if near {
                let c = f.map(|i| v[i as usize]);
                self.face(&c[..n], *colour, true, false);
            } else {
                let c = f.map(|i| p[i as usize]);
                if Raster::winding(&c[..n]) > 0 {
                    self.r.fill(self.buf, &c[..n], *colour, false);
                }
            }
        }
    }
    /// A box: half width, half depth, from y0 to y1, colours S E N W top.
    fn block(&mut self, f: &Frame, hw: i32, hd: i32, y0: i32, y1: i32, colours: [u8; 5]) {
        self.taper(f, [-hw, hw, -hd, hd], y0, [-hw, hw, -hd, hd], y1, colours);
    }
    /// A box whose top may differ from its bottom: x0 x1 z0 z1 of each.
    fn taper(&mut self, f: &Frame, a: [i32; 4], y0: i32, b: [i32; 4], y1: i32, colours: [u8; 5]) {
        let mut v = [[0; 3]; 8];
        self.shell(f, &a, y0, &b, y1, &colours, &mut v);
    }
    /// The same, giving the corners in `v`.
    #[inline(never)]
    fn shell(&mut self, f: &Frame, a: &[i32; 4], y0: i32, b: &[i32; 4], y1: i32, colours: &[u8; 5], v: &mut [V; 8]) {
        // the corners by adding up edges: x and z of the box, at the two heights
        for (k, (q, y)) in [(a, y0), (b, y1)].into_iter().enumerate() {
            for i in 0..3 {
                let base = f.o[i] + ((f.y[i] * y) >> 12);
                let (x0, x1, z0, z1) = ((f.x[i] * q[0]) >> 12, (f.x[i] * q[1]) >> 12, (f.z[i] * q[2]) >> 12, (f.z[i] * q[3]) >> 12);
                v[k * 4][i] = base + x0 + z0;
                v[k * 4 + 1][i] = base + x1 + z0;
                v[k * 4 + 2][i] = base + x1 + z1;
                v[k * 4 + 3][i] = base + x0 + z1;
            }
        }
        let near = v.iter().any(|c| c[2] < NEAR);
        let mut p = [(0, 0); 8];
        if !near {
            for i in 0..8 {
                p[i] = project(v[i]);
            }
        }
        for (f, &colour) in BOX_FACES.iter().zip(colours) {
            if near {
                self.face(&f.map(|i| v[i as usize]), colour, true, false);
            } else {
                let c = f.map(|i| p[i as usize]);
                if Raster::winding(&c) > 0 {
                    self.r.fill(self.buf, &c, colour, false);
                }
            }
        }
    }
    /// An upright rectangle facing the camera: from y0 to y1 above `o`, `x` to the side, `w` wide; at least a pixel wide.
    fn post(&mut self, o: V, x: i32, y0: i32, y1: i32, w: i32, colour: u8) {
        if o[2] < NEAR {
            return;
        }
        let (cx, a) = project([o[0] + x, o[1] + y0, o[2]]);
        let b = MID_Y * 16 - (o[1] + y1) * (FOCAL * 16) / o[2];
        let hw = (w * (FOCAL * 8) / o[2]).max(8);
        self.r.fill(self.buf, &[(cx - hw, b), (cx + hw, b), (cx + hw, a), (cx - hw, a)], colour, false);
    }
    /// A round blob facing the camera.
    fn blob(&mut self, o: V, x: i32, y: i32, rx: i32, ry: i32, colour: u8) {
        if o[2] < NEAR {
            return;
        }
        let (cx, cy) = project([o[0] + x, o[1] + y, o[2]]);
        let (sx, sy) = (rx * FOCAL / o[2], ry * FOCAL / o[2]);
        self.disc(cx, cy, sx, sy, colour);
    }
    /// An eight-sided disc: centre in 1/16 pixel, radii in pixels.
    fn disc(&mut self, cx: i32, cy: i32, rx: i32, ry: i32, colour: u8) {
        let mut p = [(0, 0); 8];
        for (q, r) in p.iter_mut().zip(&ROUND) {
            *q = (cx + r.0 * rx, cy - r.1 * ry);
        }
        self.r.fill(self.buf, &p, colour, false);
    }

    /// Windows on a wall given by three corners as seen from outside: bottom left, bottom right, top left.
    fn windows(&mut self, bl: V, br: V, tl: V, len: i32, h: i32, seed: u32, office: bool, shop: bool, haze: usize) {
        let up = [tl[0] - bl[0], tl[1] - bl[1], tl[2] - bl[2]];
        let near = bl[2].min(br[2]);
        if near > 125 * 256 {
            return;
        }
        let floors = (h / 768).max(1);
        let first = shop as i32;
        let lerp = |t: i32| between(bl, br, t);
        let lift = |p: V, t: i32| [p[0] + ((up[0] * t) >> 8), p[1] + ((up[1] * t) >> 8), p[2] + ((up[2] * t) >> 8)];
        if shop {
            // the shop window over nearly the whole width
            let (a, b) = (lerp(12), lerp(244));
            let (y0, y1) = (150 * 256 / h, 680 * 256 / h);
            self.face(&[lift(a, y0), lift(a, y1), lift(b, y1), lift(b, y0)], town(mat::WINDOW_LIT, haze), true, false);
        }
        let cols = (len / 820).max(1);
        let wide = if near < NEAR { 999 } else { (project(br).0 - project(bl).0) / 16 };
        if office || wide < cols * 4 {
            // far away two floors make one band
            let two = near > 75 * 256;
            let (a, b) = (lerp(8), lerp(248));
            for f in first..floors {
                if two && (f - first) & 1 == 1 {
                    continue;
                }
                let (y0, y1) = ((f * 768 + 260) * 256 / h, ((f * 768 + if two { 1000 } else { 620 }) * 256 / h).min(250));
                let c = if hash(f, 7, seed as i32) & 3 == 0 { mat::WINDOW_LIT } else { mat::WINDOW };
                self.face(&[lift(a, y0), lift(a, y1), lift(b, y1), lift(b, y0)], town(c, haze), true, false);
            }
            return;
        }
        let door = if shop { -1 } else { (seed % cols as u32) as i32 };
        for c in 0..cols {
            let (a, b) = (lerp((c * 256 + 76) / cols), lerp((c * 256 + 180) / cols));
            if a[2] < NEAR || b[2] < NEAR {
                continue;
            }
            let (a0, a1, b0, b1) = (project(a), project(lift(a, 256)), project(b), project(lift(b, 256)));
            if b0.0 <= a0.0 || b0.0 < 0 || a0.0 > WIDTH as i32 * 16 {
                continue;
            }
            // next to the camera the numbers get too large
            if [a0, a1, b0, b1].iter().any(|p| p.0.abs().max(p.1.abs()) > 200_000) {
                continue;
            }
            // up a wall the distance hardly changes, so heights go evenly on the screen
            let m = |p: P2, q: P2, t: i32| (p.0 + (q.0 - p.0) * t / h, p.1 + (q.1 - p.1) * t / h);
            for f in first..floors {
                let (y0, y1, colour) = if f == 0 && c == door {
                    (0, 540, mat::TRUNK)
                } else {
                    (f * 768 + 240, f * 768 + 600, if hash(f, c, seed as i32) % 5 < 2 { mat::WINDOW_LIT } else { mat::WINDOW })
                };
                self.r.fill(self.buf, &[m(a0, a1, y1), m(b0, b1, y1), m(b0, b1, y0), m(a0, a1, y0)], town(colour, haze), false);
            }
        }
    }

    fn building(&mut self, f: &Frame, o: &[u8; 8], haze: usize, seed: u32) {
        let (hw, hd, h) = (o[3] as i32 * 16, o[4] as i32 * 16, o[5] as i32 * 64);
        let w = mat::WALL + o[6] % 5 * 2;
        let (lit, dark) = (town(w, haze), town(w + 1, haze));
        let shop = o[0] == obj::SHOP;
        if o[0] == obj::GABLE {
            let along_x = o[7] & 1 == 1;
            let rise = if along_x { hd } else { hw } * 3 / 4;
            let mut v = [[0; 3]; 8];
            let side = [-hw, hw, -hd, hd];
            self.shell(f, &side, 0, &side, h, &[lit, dark, dark, lit, lit], &mut v);
            let (r, rd) = if o[7] & 2 == 0 { (town(mat::ROOF, haze), town(mat::ROOF_DARK, haze)) } else { (town(mat::SLATE, haze), town(mat::SLATE_DARK, haze)) };
            let e = 90; // the eaves stand out a little
            let (x, z) = (hw + e, hd + e);
            let base = h - 60;
            let top = h + rise;
            if along_x {
                let q = [f.at(-x, base, -z), f.at(x, base, -z), f.at(x, base, z), f.at(-x, base, z), f.at(-x, top, 0), f.at(x, top, 0)];
                self.solid(&[v[4], v[5], v[6], v[7], f.at(-hw, top - 60, 0), f.at(hw, top - 60, 0)], &[([1, 5, 2, 2], dark), ([3, 4, 0, 0], lit)]);
                self.solid(&q, &[([0, 4, 5, 1], r), ([2, 5, 4, 3], rd)]);
            } else {
                let q = [f.at(-x, base, -z), f.at(x, base, -z), f.at(x, base, z), f.at(-x, base, z), f.at(0, top, -z), f.at(0, top, z)];
                self.solid(&[v[4], v[5], v[6], v[7], f.at(0, top - 60, -hd), f.at(0, top - 60, hd)], &[([0, 4, 1, 1], lit), ([2, 5, 3, 3], dark)]);
                self.solid(&q, &[([3, 5, 4, 0], r), ([1, 4, 5, 2], rd)]);
            }
            self.sides(&v, hw, hd, h, seed, false, false, haze);
            return;
        }
        let top = if shop { mat::SLATE } else { mat::STONE };
        let mut v = [[0; 3]; 8];
        let side = [-hw, hw, -hd, hd];
        self.shell(f, &side, 0, &side, h, &[lit, dark, dark, lit, town(top, haze)], &mut v);
        self.sides(&v, hw, hd, h, seed, o[7] == 1 && !shop, shop, haze);
        if shop && haze < 2 {
            // the awning over the front
            let (face, c) = (o[7] & 3, [mat::RED, mat::BLUE, mat::LEAF, mat::ROOF][(o[7] >> 2 & 3) as usize]);
            let (out, y0, y1) = (330, 620, 800);
            let q = match face {
                0 => [f.at(hw, y0, hd + out), f.at(hw, y1, hd), f.at(-hw, y1, hd), f.at(-hw, y0, hd + out)],
                1 => [f.at(hw + out, y0, -hd), f.at(hw, y1, -hd), f.at(hw, y1, hd), f.at(hw + out, y0, hd)],
                2 => [f.at(-hw, y0, -hd - out), f.at(-hw, y1, -hd), f.at(hw, y1, -hd), f.at(hw, y0, -hd - out)],
                _ => [f.at(-hw - out, y0, hd), f.at(-hw, y1, hd), f.at(-hw, y1, -hd), f.at(-hw - out, y0, -hd)],
            };
            self.face(&q, town(c, haze), true, false);
        }
    }
    fn sides(&mut self, v: &[V; 8], hw: i32, hd: i32, h: i32, seed: u32, office: bool, shop: bool, haze: usize) {
        for i in 0..4 {
            let [a, t, _, b] = BOX_FACES[i].map(|k| v[k as usize]);
            // only walls that face the camera
            let n = (b[2] - a[2]) as i64 * a[0] as i64 - (b[0] - a[0]) as i64 * a[2] as i64;
            if n >= 0 || (a[2] < NEAR && b[2] < NEAR) {
                continue;
            }
            self.windows(a, b, t, if i & 1 == 0 { 2 * hw } else { 2 * hd }, h, seed + i as u32, office, shop, haze);
        }
    }

    fn tree(&mut self, o: V, h: i32, variant: u8, fir: bool, haze: usize) {
        if o[2] < NEAR {
            return;
        }
        if fir {
            let (a, b) = (town(mat::FIR, haze), town(mat::FIR_DARK, haze));
            self.post(o, 0, 0, h / 5, 60, town(mat::TRUNK, haze));
            let s = |x: i32, y: i32| project([o[0] + x, o[1] + y, o[2]]);
            let layers = if o[2] > 100 * 256 { 1 } else { 3 };
            for i in 0..layers {
                let (y0, y1) = if layers == 1 { (h / 8, h) } else { (h * (1 + 2 * i) / 8, h * (5 + i + (i == 2) as i32) / 8) };
                let w = if layers == 1 { h / 4 } else { h * (7 - 2 * i) / 26 };
                self.r.fill(self.buf, &[s(0, y1), s(w, y0), s(-w, y0)], b, false);
                self.r.fill(self.buf, &[s(0, y1), s(w / 5, y0), s(-w, y0)], a, false);
            }
            return;
        }
        let x = (variant as i32 - 2) * 8;
        let (a, b) = (town(mat::LEAF, haze), town(mat::LEAF_DARK, haze));
        self.post(o, 0, 0, h / 2, 90, town(mat::TRUNK, haze));
        self.blob(o, x, h * 5 / 8, h * 3 / 8, h * 3 / 8, b);
        if o[2] < 130 * 256 {
            self.blob(o, x - h / 12, h * 11 / 16, h / 4, h / 4, a);
        }
    }

    fn car(&mut self, f: &Frame, c: &CarView, haze: usize, lamps: bool) {
        let near = f.o[2] < 60 * 256;
        let body = paint::BODY + c.colour % 5 * 2;
        let (lit, dark) = (painted(body, haze), painted(body + 1, haze));
        let (glass, tyre) = (painted(paint::GLASS, haze), painted(paint::TYRE, haze));
        self.face(&[f.at(-240, 6, -560), f.at(-240, 6, 560), f.at(240, 6, 560), f.at(240, 6, -560)], town(mat::SHADOW, haze), false, false);
        let f = &f.pitched(c.pitch, c.roll);
        let (w, l) = (215, 540);
        if near {
            for (sx, z) in [(-1, 335), (-1, -330), (1, 335), (1, -330)] {
                let g = f.moved(sx * 185, 82, z).turned(if z > 0 { c.steer } else { 0 });
                self.block(&g, 34, 84, -82, 84, [tyre; 5]);
            }
        }
        let side = |sx: i32, q: [V; 4]| if sx > 0 { q } else { [q[3], q[2], q[1], q[0]] };
        if c.van {
            self.taper(f, [-w, w, -l, l], 70, [-w, w, -l, l], 230, [dark, dark, dark, dark, lit]);
        } else {
            self.taper(f, [-w, w, -l, l], 70, [-w + 12, w - 12, -l + 20, l - 30], 215, [dark, dark, dark, dark, lit]);
        }
        if near {
            for sx in [-1, 1] {
                for z in [335, -330] {
                    let x = sx * (w - 2);
                    self.face(&side(sx, [f.at(x, 70, z - 100), f.at(x, 150, z - 70), f.at(x, 150, z + 70), f.at(x, 70, z + 100)]), tyre, true, false);
                }
            }
        }
        if c.van {
            let mut t = [[0; 3]; 8];
            self.shell(f, &[-w, w, -l, l - 130], 225, &[-w + 18, w - 18, -l + 8, l - 240], 500, &[lit, dark, dark, lit, lit], &mut t);
            for [a, b, c, d] in [[0usize, 4, 5, 1], [2, 6, 7, 3]] {
                let (p, q, r, s) = (between(t[a], t[b], 110), between(t[a], t[b], 225), between(t[d], t[c], 225), between(t[d], t[c], 110));
                self.face(&[between(p, s, 20), between(q, r, 20), between(q, r, 236), between(p, s, 236)], glass, true, false);
            }
        } else {
            self.taper(f, [-w + 20, w - 20, -430, 230], 212, [-w + 60, w - 60, -300, 70], 372, [glass, glass, glass, glass, lit]);
            if near {
                for sx in [-1, 1] {
                    let (a, b) = (sx * (w - 18), sx * (w - 58));
                    self.face(&side(sx, [f.at(a, 212, -130), f.at(b, 372, -130), f.at(b, 372, -90), f.at(a, 212, -90)]), dark, true, false);
                }
            }
        }
        if f.o[2] > 110 * 256 {
            return;
        }
        let tail = if c.brake { paint::BRAKE } else { paint::TAIL };
        let (back, front) = (-l - 2, l + 1);
        for sx in [-1, 1] {
            let (x0, x1) = if sx < 0 { (-200, -120) } else { (120, 200) };
            let amber = (sx < 0 && c.left) || (sx > 0 && c.right);
            let (m0, m1) = if sx < 0 { (x0, x0 + 36) } else { (x1 - 36, x1) };
            let q = |y0: i32, y1: i32, x0: i32, x1: i32| [f.at(x0, y0, back), f.at(x0, y1, back + 8), f.at(x1, y1, back + 8), f.at(x1, y0, back)];
            self.face(&q(140, 190, x0, x1), painted(tail, haze), true, false);
            if amber {
                self.face(&q(138, 192, m0, m1), painted(paint::AMBER, 0), true, false);
            }
            if c.reverse && sx > 0 {
                self.face(&q(120, 142, x0, x1), painted(paint::HEAD, haze), true, false);
            }
            let q = |x0: i32, x1: i32| [f.at(x1, 130, front), f.at(x1, 185, front - 24), f.at(x0, 185, front - 24), f.at(x0, 130, front)];
            self.face(&q(x0, x1), if lamps { painted(paint::HEAD, 0) } else { town(mat::LAMP, haze) }, true, false);
            if amber {
                self.face(&q(m0, m1), painted(paint::AMBER, 0), true, false);
            }
        }
        if near {
            self.face(&[f.at(-65, 100, back), f.at(-65, 132, back), f.at(65, 132, back), f.at(65, 100, back)], town(mat::LINE, haze), true, false);
        }
    }
}

impl Renderer {
    pub const fn new() -> Self {
        Renderer { raster: Raster::new(), tiles: 0, all: false }
    }

    /// `between` is called now and then, for what cannot wait until the picture is done.
    pub fn draw(&mut self, buf: &mut Pixels, cam: &Camera, scene: &Scene, between: &mut dyn FnMut()) {
        self.raster.polygons = 0;
        let world = {
            let (sh, ch, sp, cp) = (sin(cam.heading), cos(cam.heading), sin(cam.pitch), cos(cam.pitch));
            let m = |a: i32, b: i32| (a * b) >> 14;
            let right = [ch, 0, -sh];
            let up = [-m(sh, sp), cp, -m(ch, sp)];
            let fwd = [m(sh, cp), sp, m(ch, cp)];
            let (sr, cr) = (sin(cam.roll), cos(cam.roll));
            let r2 = [m(right[0], cr) - m(up[0], sr), m(right[1], cr) - m(up[1], sr), m(right[2], cr) - m(up[2], sr)];
            let u2 = [m(up[0], cr) + m(right[0], sr), m(up[1], cr) + m(right[1], sr), m(up[2], cr) + m(right[2], sr)];
            let axis = |i: usize| [r2[i] >> 2, u2[i] >> 2, fwd[i] >> 2];
            Frame { o: [0; 3], x: axis(0), y: axis(1), z: axis(2) }
        };
        let mut sky_line = Skyline([HEIGHT as i16; WIDTH / 8]);

        // the tiles in view, from near to far first: what stands behind houses is left out
        let (ctx, ctz) = (cam.x.div_euclid(TILE), cam.z.div_euclid(TILE));
        let mut list = [(0u32, 0i8, 0i8); 169];
        let mut n = 0;
        let mut edge = false;
        for tz in ctz - RADIUS..=ctz + RADIUS {
            for tx in ctx - RADIUS..=ctx + RADIUS {
                let (dx, dz) = (tx * TILE + TILE / 2 - cam.x, tz * TILE + TILE / 2 - cam.z);
                let v = world.at(dx, 0, dz);
                const R: i32 = 24 * 256;
                if v[2] < -R || v[0].abs() * 5 - v[2] * 4 > R * 7 {
                    continue;
                }
                let (a, b) = (dx >> 5, dz >> 5);
                let d = (a * a + b * b) as u32;
                const FAR: u32 = (RADIUS * 256 + 128) as u32;
                if d > FAR * FAR {
                    continue;
                }
                if map::tile(tx, tz).is_none() {
                    edge = true; // the end of the map: the plain beyond shows
                    continue;
                }
                list[n] = (d, tx as i8, tz as i8);
                n += 1;
            }
        }
        let list = &mut list[..n];
        list.sort_unstable_by(|a, b| a.0.cmp(&b.0));
        let mut seen = [Seen { x: 0, z: 0, ground: false, objects: 0 }; 169];
        let mut n = 0;
        for &(_, tx, tz) in list.iter() {
            if self.all {
                seen[n] = Seen { x: tx, z: tz, ground: true, objects: !0 };
                n += 1;
            } else if let Some((ground, objects)) = look(&world, cam, tx as i32, tz as i32, &mut sky_line) {
                seen[n] = Seen { x: tx, z: tz, ground, objects };
                n += 1;
            }
        }
        let mut pen = Pen { buf, r: &mut self.raster };
        between();
        sky(&mut pen, cam, scene, &sky_line, edge);
        between();
        // a car is drawn with the tile nearest to the camera that it touches
        let mut car_tile = [(0i8, 0i8); 32];
        for (c, t) in scene.cars.iter().zip(&mut car_tile) {
            let mut best = i64::MAX;
            for (ox, oz) in [(-300, -300), (300, -300), (-300, 300), (300, 300)] {
                let (tx, tz) = ((c.x + ox).div_euclid(TILE), (c.z + oz).div_euclid(TILE));
                let (dx, dz) = ((tx * TILE + TILE / 2 - cam.x) as i64, (tz * TILE + TILE / 2 - cam.z) as i64);
                if dx * dx + dz * dz < best {
                    best = dx * dx + dz * dz;
                    *t = (tx as i8, tz as i8);
                }
            }
        }
        self.tiles = n as u32;
        for t in seen[..n].iter().rev() {
            tile(&mut pen, &world, cam, scene, t, &car_tile, between);
            between();
        }
        if let Some(c) = &scene.own {
            let g = world.moved(c.x - cam.x, c.y - cam.y, c.z - cam.z);
            pen.car(&g.turned(c.heading), c, 0, scene.lamps > 100);
        }
    }
}

/// What of a tile can be seen past the houses nearer than it: its ground, and which of its objects. Then its own houses are added.
fn look(world: &Frame, cam: &Camera, tx: i32, tz: i32, line: &mut Skyline) -> Option<(bool, u64)> {
    let t = (tz * TILES + tx) as usize;
    let f = world.moved(tx * TILE - cam.x, -cam.y, tz * TILE - cam.z);
    let h = map::corners(tx, tz);
    let c = [f.at(0, h[0], 0), f.at(TILE, h[1], 0), f.at(0, h[2], TILE), f.at(TILE, h[3], TILE)];
    let all = if map::objects(t).len() >= 64 { !0 } else { (1u64 << map::objects(t).len()) - 1 };
    // next to the camera everything counts as seen
    let near = c.iter().any(|c| c[2] < 256);
    let mut ground = true;
    if !near {
        let (mut l, mut r, mut top, mut high) = (i32::MAX, i32::MIN, i32::MAX, i32::MAX);
        for v in &c {
            let p = project(*v);
            l = l.min(p.0);
            r = r.max(p.0);
            top = top.min(p.1);
            high = high.min(p.1 - TOP[t] as i32 * 64 * (FOCAL * 16) / v[2]);
        }
        if !line.sees(l - 64, r + 64, (high >> 4) - 2) {
            return None;
        }
        ground = line.sees(l, r, top >> 4);
    }
    let mut mask = all;
    // this tile's houses hide only what is on farther tiles
    let mut houses = [(0, 0, 0); 16];
    let mut n = 0;
    for (i, o) in map::objects(t).iter().enumerate().take(64) {
        let (x, z) = (o.0[1] as i32 * 32, o.0[2] as i32 * 32);
        let g = f.moved(x, bilinear(&h, x, z), z);
        let (hw, hd, up) = (o.0[3] as i32 * 16, o.0[4] as i32 * 16, o.0[5] as i32 * 64);
        let reach = hw + hd;
        let house = matches!(o.0[0], obj::BOX | obj::SHOP | obj::GABLE);
        if g.o[2] - reach < 256 {
            // at our side: seen, and it may still hide what is ahead
            if !house || g.o[2] + reach < 256 {
                continue;
            }
        } else if matches!(o.0[0], obj::BOX | obj::SHOP | obj::GABLE | obj::TREE | obj::FIR | obj::PARKED | obj::LAMP) {
            let (rise, wide) = match o.0[0] {
                obj::GABLE => (up + hw.max(hd), reach + 100),
                obj::TREE | obj::FIR => (up + 64, up / 2),
                obj::PARKED => (520, 700),
                obj::LAMP => (1700, 520),
                _ => (up, reach + 340),
            };
            // the box around it: its near and far depth, its sides, its top
            let (n, d) = (g.o[2] - reach, g.o[2] + reach);
            let at = |x: i32, z: i32| x * (FOCAL * 16) / z;
            let (l, r, y) = (g.o[0] - wide, g.o[0] + wide, g.o[1] + rise);
            let (l, r) = (at(l, n).min(at(l, d)), at(r, n).max(at(r, d)));
            let top = MID_Y - (at(y, n).max(at(y, d)) >> 4) - 2;
            if !line.sees(MID_X * 16 + l, MID_X * 16 + r, top) {
                mask &= !(1 << i);
                continue;
            }
        }
        if house {
            // the wall tops: what shows of the house reaches at least from the lowest of them down
            let v = [g.at(-hw, up, -hd), g.at(hw, up, -hd), g.at(hw, up, hd), g.at(-hw, up, hd)];
            let (mut l, mut r, mut top) = (i32::MAX, i32::MIN, i32::MIN);
            for (i, a) in v.iter().enumerate() {
                if a[2] >= NEAR {
                    let p = project(*a);
                    l = l.min(p.0);
                    r = r.max(p.0);
                    top = top.max(p.1);
                }
                // cut off beside the camera
                let b = v[(i + 1) % 4];
                if (a[2] < NEAR) != (b[2] < NEAR) {
                    let k = ((NEAR - a[2]) << 12) / (b[2] - a[2]);
                    let x = a[0] + (((b[0] - a[0]) as i64 * k as i64) >> 12) as i32;
                    let p = project([x, 0, NEAR]);
                    l = l.min(p.0);
                    r = r.max(p.0);
                }
            }
            if n < houses.len() {
                houses[n] = (l, r, (top >> 4) + 2);
                n += 1;
            }
        }
    }
    for h in &houses[..n] {
        line.cover(h.0, h.1, h.2);
    }
    Some((ground, mask))
}

fn sky(pen: &mut Pen, cam: &Camera, scene: &Scene, line: &Skyline, edge: bool) {
    // the horizon at the left and right borders, 1/16 pixel
    let tan = |a: i32| (sin(a) << 12) / cos(a);
    let mid = MID_Y * 16 + ((tan(cam.pitch) * FOCAL * 16) >> 12);
    let tilt = (tan(cam.roll) * 160 * 16) >> 12;
    let (l, r) = (mid + tilt, mid - tilt);
    let w = WIDTH as i32 * 16;
    let bands = [-900, -110, -80, -55, -34, -16, 0];
    for i in 0..6 {
        let (a, b) = (bands[i] * 16, bands[i + 1] * 16);
        // only where no house will stand; rows leave the borders along the horizon's tilt
        let Some((x0, x1)) = line.open((l.min(r) + a) >> 4) else { continue };
        let at = |x: i32| l + (r - l) * x / w;
        pen.r.fill(pen.buf, &[(x0, at(x0) + a), (x1, at(x1) + a), (x1, at(x1) + b), (x0, at(x0) + b)], palette::SKY + i as u8, false);
    }
    // the plain beyond the last tiles, down to where their ground begins
    let deep = if edge { HEIGHT as i32 * 16 } else { ((cam.y.max(0) + 512) * FOCAL / (RADIUS * TILE - TILE)) * 16 + 64 };
    pen.r.fill(pen.buf, &[(0, l), (w, r), (w, r + deep), (0, l + deep)], town(mat::GRASS_A, 4), false);
    // where a heading is on the horizon
    let place = |h: i32| {
        let d = (h - cam.heading) as i16 as i32;
        (d.abs() < 0x2000).then(|| {
            let x = MID_X * 16 + ((tan(d) * FOCAL * 16) >> 12);
            (x, l + (r - l) * x / w)
        })
    };
    // the sun from the east over the south to the west; the moon likewise at night
    let day = (330..1230).contains(&scene.minutes);
    let along = if day { (scene.minutes - 330) * 256 / 900 } else { (scene.minutes - 1230).rem_euclid(1440) * 256 / 540 };
    if let Some((x, y)) = place(0x4000 + along * 128) {
        let up = 14 + ((sin(along * 128) * 78) >> 14);
        let s = if day { 11 } else { 8 };
        pen.disc(x, y - up * 16, s, s, palette::SUN);
    }
    for i in 0..9 {
        let h = i * 7281 + (hash(i, 1, 1) & 0xfff) as i32 + (scene.time / 40) as i32;
        let Some((x, y)) = place(h & 0xffff) else { continue };
        let (y, s) = (y - 16 * (38 + (hash(i, 2, 1) % 50) as i32), 22 + (hash(i, 3, 1) % 26) as i32);
        for (dx, dy, k) in [(0, 0, 4), (-10, 1, 3), (11, 2, 3)] {
            pen.disc(x + dx * s, y + dy * 24, s * k / 4, s * k / 24, palette::CLOUD);
        }
    }
    // two rows of hills, by heading
    for (row, colour) in [(0, palette::HILL), (1, palette::HILL + 1)] {
        let mut last: Option<(i32, i32)> = None;
        for i in 0..=16 {
            let x = i * 20;
            let a = cam.heading + (x - MID_X) * 48; // nearly the angle, good enough for hills
            // whole numbers of waves around, so that they close; heights in 1/16 pixel
            let up = if row == 0 { 208 + ((sin(a * 3) * 80 + sin(a * 7 + 9000) * 64) >> 14) } else { 96 + ((sin(a * 5 + 20_000) * 48 + sin(a * 11) * 32) >> 14) };
            let x = x * 16;
            let y = l + (r - l) * x / w;
            if let Some((px, py)) = last {
                let y0 = l + (r - l) * px / w;
                pen.r.fill(pen.buf, &[(px, py), (x, y - up), (x, y + 24), (px, y0 + 24)], colour, false);
            }
            last = Some((x, y - up));
        }
    }
}

fn is_water(tx: i32, tz: i32) -> bool {
    map::tile(tx, tz).is_some_and(|t| GROUND[t] == 3)
}

/// The four directions as (x, z): N E S W.
pub static DIRS: [(i32, i32); 4] = [(0, 1), (1, 0), (0, -1), (-1, 0)];

fn tile(pen: &mut Pen, world: &Frame, cam: &Camera, scene: &Scene, seen: &Seen, car_tile: &[(i8, i8); 32], between: &mut dyn FnMut()) {
    let (tx, tz) = (seen.x as i32, seen.z as i32);
    let t = (tz * TILES + tx) as usize;
    let (ox, oz) = (tx * TILE - cam.x, tz * TILE - cam.z);
    let f = world.moved(ox, -cam.y, oz);
    let h = map::corners(tx, tz);
    let middle = f.at(TILE / 2, (h[0] + h[3]) / 2, TILE / 2);
    let haze = haze_at(middle[2].max(middle[0].abs()));
    let flat = h[0] == h[1] && h[0] == h[2] && h[0] == h[3];
    let ground = GROUND[t];
    if !seen.ground {
        // behind the houses
    } else if ground == 3 {
        let y = WATER_LEVEL;
        pen.face(&[f.at(0, y, 0), f.at(0, y, TILE), f.at(TILE, y, TILE), f.at(TILE, y, 0)], town(mat::WATER, haze), false, false);
        if haze < 2 {
            // ripples
            for i in 0..5 {
                let (a, b) = ((hash(tx, tz, i) & 0x17ff) as i32, (hash(tx, tz, i + 9) & 0x1fff) as i32);
                let a = (a + (sin((scene.time * 60) as i32 + i * 9000) >> 6)).clamp(0, TILE - 900);
                pen.face(&[f.at(a, y, b), f.at(a, y, b + 40), f.at(a + 700, y, b + 40), f.at(a + 700, y, b)], town(mat::WATER, haze + 2), false, false);
            }
        }
        // the banks on the far sides
        let (s, d) = (town(mat::STONE, haze), town(mat::STONE_DARK, haze));
        for (dir, a, b, seen, c) in [
            (0, (0, TILE, 2), (TILE, TILE, 3), oz + TILE > 0, s),
            (1, (TILE, TILE, 3), (TILE, 0, 1), ox + TILE > 0, s),
            (2, (TILE, 0, 1), (0, 0, 0), oz < 0, d),
            (3, (0, 0, 0), (0, TILE, 2), ox < 0, d),
        ] {
            let (dx, dz): (i32, i32) = DIRS[dir];
            if seen && !is_water(tx + dx, tz + dz) {
                pen.face(&[f.at(a.0, y, a.1), f.at(a.0, h[a.2], a.1), f.at(b.0, h[b.2], b.1), f.at(b.0, y, b.1)], c, false, false);
            }
        }
    } else {
        let m = match ground {
            1 => mat::GRASS_A + ((tx ^ tz) & 1) as u8,
            4 => mat::PLAZA,
            5 => mat::FOREST,
            6 => mat::FIELD,
            _ => mat::PAVING,
        };
        let c = town(m, haze);
        let v = [f.at(0, h[0], 0), f.at(0, h[2], TILE), f.at(TILE, h[3], TILE), f.at(TILE, h[1], 0)];
        if flat {
            pen.face(&v, c, false, false);
        } else {
            pen.face(&v[..3], c, true, false);
            pen.face(&[v[0], v[2], v[3]], c, true, false);
        }
    }
    let near = middle[2] < 75 * 256;
    for p in map::polys(t) {
        if !seen.ground {
            break;
        }
        if p.kind & 16 != 0 && !near {
            continue;
        }
        let m = match p.kind & 15 {
            kind::ASPHALT => mat::ASPHALT,
            kind::PAVE => mat::PAVE,
            kind::LINE => mat::LINE,
            kind::EARTH => mat::EARTH,
            kind::WATER => mat::WATER,
            _ => mat::PLAZA,
        };
        let mut v = [[0; 3]; 14];
        let c = map::verts(p);
        for (q, c) in v.iter_mut().zip(c) {
            let (u, w) = (c[0] as i32 * 32, c[1] as i32 * 32);
            *q = f.at(u, if flat { h[0] } else { bilinear(&h, u, w) }, w);
        }
        pen.face(&v[..c.len().min(14)], town(m, haze), false, false);
    }
    between();
    let lamps = scene.lamps > 100;
    if let (true, Some(c)) = (lamps, &scene.headlights) {
        let (px, pz) = (c.x - tx * TILE, c.z - tz * TILE);
        const R: i32 = 20 * 256;
        if (-R..TILE + R).contains(&px) && (-R..TILE + R).contains(&pz) {
            let g = world.moved(c.x - cam.x, c.y - cam.y, c.z - cam.z).turned(c.heading).pitched(c.pitch, 0);
            pen.face(&[g.at(-200, 0, 700), g.at(-700, 0, 3000), g.at(-500, 0, 5200), g.at(500, 0, 5200), g.at(700, 0, 3000), g.at(200, 0, 700)], town(mat::POOL, 0), false, true);
        }
    }

    // what stands here, far to near
    let objects = map::objects(t);
    let mut order = [(0i32, 0u8); 64];
    let mut n = 0;
    for (i, o) in objects.iter().enumerate().take(40) {
        if seen.objects >> i & 1 == 0 {
            continue;
        }
        let (x, z) = place(o, scene, tx, tz);
        let mut d = (world.x[2] * (x + ox) + world.z[2] * (z + oz)) >> 12;
        let reach = (o.0[3].max(o.0[4]) as i32) * 16 + 512;
        if d + reach < 0 {
            continue;
        }
        match o.0[0] {
            obj::WALL | obj::RAIL => d += reach,
            obj::LAMP if lamps && d < 60 * 256 => {
                let g = f.moved(x, bilinear(&h, x, z) + 5, z);
                let s = DIRS[(o.0[6] & 3) as usize];
                let mut p = [[0; 3]; 8];
                for (q, r) in p.iter_mut().zip(&ROUND) {
                    *q = g.at(s.0 * 500 + r.0 * 88, 0, s.1 * 500 + r.1 * 88);
                }
                pen.face(&p, town(mat::POOL, haze), false, true);
            }
            _ => {}
        }
        order[n] = (d, i as u8);
        n += 1;
    }
    for (i, c) in scene.cars.iter().enumerate().take(32) {
        if car_tile[i] == (tx as i8, tz as i8) && n < 64 {
            let d = (world.x[2] * (c.x - cam.x) + world.z[2] * (c.z - cam.z)) >> 12;
            order[n] = (d, 128 + i as u8);
            n += 1;
        }
    }
    order[..n].sort_unstable_by(|a, b| b.0.cmp(&a.0));
    for &(d, i) in &order[..n] {
        if i >= 128 {
            let c = &scene.cars[i as usize - 128];
            let g = world.moved(c.x - cam.x, c.y - cam.y, c.z - cam.z);
            if g.o[2] > -3 * 256 && g.o[0].abs() < g.o[2] + 6 * 256 {
                pen.car(&g.turned(c.heading), c, haze_at(d), lamps);
                between();
            }
            continue;
        }
        let o = &objects[i as usize];
        let (x, z) = place(o, scene, tx, tz);
        let g = f.moved(x, bilinear(&h, x, z), z);
        // out of the picture to the side?
        let reach = (o.0[3] as i32 + o.0[4] as i32) * 16 + 4 * 256;
        if g.o[0].abs() * 5 - g.o[2] * 4 > reach * 7 {
            continue;
        }
        thing(pen, &g, &o.0, scene, haze_at(d), (tx * 32 + i as i32, tz), lamps);
        between();
    }
    if let Some((gx, gz)) = scene.goal {
        if gx.div_euclid(TILE) == tx && gz.div_euclid(TILE) == tz {
            // a big arrow over the address
            let (x, z) = (gx - tx * TILE, gz - tz * TILE);
            let g = f.moved(x, bilinear(&h, x, z), z);
            let bob = sin(scene.time as i32 * 1024) >> 7;
            if g.o[2] > NEAR {
                let s = |x: i32, y: i32| project([g.o[0] + x, g.o[1] + y + 900 + bob, g.o[2]]);
                pen.r.fill(pen.buf, &[s(-420, 600), s(420, 600), s(0, 0)], palette::hud::YELLOW, false);
                pen.r.fill(pen.buf, &[s(-160, 1300), s(160, 1300), s(160, 600), s(-160, 600)], palette::hud::YELLOW, false);
            }
        }
    }
}

/// Where an object is in its tile now, 1/256 m: people walk.
fn place(o: &map::Obj, scene: &Scene, tx: i32, tz: i32) -> (i32, i32) {
    let (x, z) = (o.0[1] as i32 * 32, o.0[2] as i32 * 32);
    if o.0[0] != obj::PERSON {
        return (x, z);
    }
    // up and down along the pavement, 24 m; o[7] is the side of the street
    let phase = (scene.time as i32 * 14 + o.0[6] as i32 * 256) & 0xffff;
    let there = if phase < 0x8000 { phase } else { 0xffff - phase };
    let s = ((there * 24) >> 7) - 12 * 256;
    let (mut px, mut pz) = if o.0[7] & 1 == 1 { (x, z + s) } else { (x + s, z) };
    // away from the player's car, up to 4 m to the house side
    let (dx, dz) = (px + tx * TILE - scene.player.0, pz + tz * TILE - scene.player.1);
    let d = dx.abs().max(dz.abs());
    if d < 7 * 256 {
        let back = (7 * 256 - d) * 3 / 5;
        let (ax, az) = DIRS[(o.0[7] & 3) as usize];
        px += ax * back;
        pz += az * back;
    }
    (px.clamp(0, TILE - 1), pz.clamp(0, TILE - 1))
}

fn thing(pen: &mut Pen, g: &Frame, o: &[u8; 8], scene: &Scene, haze: usize, id: (i32, i32), lamps: bool) {
    let (hw, hd, h) = (o[3] as i32 * 16, o[4] as i32 * 16, o[5] as i32 * 64);
    let seed = hash(id.0, id.1, 3);
    let same = |a: u8, b: u8, top: u8| [town(a, haze), town(b, haze), town(b, haze), town(a, haze), town(top, haze)];
    match o[0] {
        obj::BOX | obj::GABLE | obj::SHOP => pen.building(g, o, haze, seed),
        obj::TREE => pen.tree(g.o, h, o[6], false, haze),
        obj::FIR => pen.tree(g.o, h, o[6], true, haze),
        obj::LAMP if haze < 3 => {
            let c = town(mat::METAL, haze);
            pen.post(g.o, 0, 0, 1500, 26, c);
            let (dx, dz) = DIRS[(o[6] & 3) as usize];
            let (a, b) = (g.at(0, 1500, 0), g.at(dx * 400, 1560, dz * 400));
            let up = |v: V, d: i32| [v[0], v[1] + d, v[2]];
            pen.face(&[a, up(a, 34), up(b, 34), b], c, false, false);
            pen.post(b, 0, -50, 10, 130, if lamps { town(mat::LAMP, 0) } else { c });
        }
        obj::LIGHT if haze < 3 => {
            let c = town(mat::METAL, haze);
            pen.post(g.o, 0, 0, h, 30, c);
            // the box looks towards the traffic coming in through side a
            let d = g.moved(0, h - 60, 0).turned((o[6] & 3) as i32 * 0x4000);
            pen.block(&d, 56, 34, -100, 200, [c; 5]);
            let lit = scene.signal[(o[6] & 1) as usize];
            for (i, y) in [150, 50, -50].into_iter().enumerate() {
                let colour = match (lit as usize == i, i) {
                    (false, _) => painted(paint::TYRE, 0),
                    (_, 0) => palette::hud::RED,
                    (_, 1) => palette::hud::YELLOW,
                    _ => palette::hud::GREEN,
                };
                let q = |x: i32, y: i32| d.at(x, y, 36);
                pen.face(&[q(40, y - 40), q(40, y + 40), q(-40, y + 40), q(-40, y - 40)], colour, true, false);
            }
        }
        obj::PARKED => {
            let heading = if o[7] & 1 == 1 { 0x4000 } else { 0 } + if o[7] & 2 == 2 { 0x8000 } else { 0 };
            pen.car(&g.turned(heading), &CarView { colour: 1 + o[6] % 4, van: o[6] == 5, ..CarView::default() }, haze, false);
        }
        obj::WALL => {
            pen.block(g, hw, hd, 0, h, same(mat::STONE, mat::STONE_DARK, mat::PAVE));
        }
        obj::HEDGE => {
            pen.block(g, hw, hd, 0, h, same(mat::LEAF, mat::LEAF_DARK, mat::LEAF));
        }
        obj::RAIL => {
            // the bridge's side, then the railing
            pen.block(g, hw.max(40), hd.max(40), -300, 40, same(mat::STONE, mat::STONE_DARK, mat::STONE));
            pen.block(&g.moved(0, h - 60, 0), hw.max(20), hd.max(20), 0, 50, same(mat::METAL, mat::METAL, mat::METAL));
            for i in 0..9 {
                let s = (i - 4) * 1000;
                let p = if hw > hd { g.at(s, 0, 0) } else { g.at(0, 0, s) };
                if p[2] < 70 * 256 {
                    pen.post(p, 0, 0, h - 40, 24, town(mat::METAL, haze));
                }
            }
        }
        obj::BENCH => {
            pen.block(g, hw, hd, h - 20, h + 20, same(mat::TRUNK, mat::TRUNK, mat::TRUNK));
        }
        obj::BOAT => {
            let b = g.moved(0, WATER_LEVEL + (sin(scene.time as i32 * 300 + seed as i32) >> 9), 0);
            let w = mat::WALL + o[6] % 5 * 2;
            pen.taper(&b, [-hw * 2 / 3, hw * 2 / 3, -hd * 4 / 5, hd * 4 / 5], 0, [-hw, hw, -hd, hd], 200, same(w, w + 1, mat::TRUNK));
            pen.block(&b.moved(0, 200, -hd / 3), hw * 2 / 3, hd / 3, 0, 260, same(mat::LINE, mat::WALL + 9, mat::LINE));
        }
        obj::STALL => {
            for (x, z) in [(-hw, hd), (hw, hd), (-hw, -hd), (hw, -hd)] {
                pen.post(g.at(x, 0, z), 0, 0, 560, 16, town(mat::TRUNK, haze));
            }
            pen.block(g, hw - 30, hd - 30, 0, 230, same(mat::EARTH, mat::TRUNK, [mat::RED, mat::LEAF, mat::FIELD, mat::ROOF, mat::LINE][(o[6] % 5) as usize]));
            let c = [mat::RED, mat::BLUE, mat::LEAF, mat::FIELD, mat::LINE][(o[6] % 5) as usize];
            pen.taper(g, [-hw - 60, hw + 60, -hd - 60, hd + 60], 540, [-hw, hw, -20, 20], 720, [town(c, haze); 5]);
        }
        obj::FOUNTAIN => {
            pen.block(g, hw, hd, 0, h / 2, same(mat::STONE, mat::STONE_DARK, mat::WATER));
            pen.block(g, 90, 90, h / 2, 500, same(mat::STONE, mat::STONE_DARK, mat::STONE));
            for i in 0..12 {
                let u = (scene.time as i32 * 6 + i * 43) & 255;
                let y = 500 + u * (200 - u) / 40;
                let a = i * 0x1555;
                pen.post(g.at((sin(a) * u) >> 13, y.max(200), (cos(a) * u) >> 13), 0, 0, 60, 40, town(mat::LINE, haze));
            }
        }
        obj::CHURCH => {
            pen.building(&g.moved(0, 0, hd / 3), &[obj::GABLE, 0, 0, o[3], (o[4] as i32 * 2 / 3) as u8, (o[5] as i32 * 2 / 3) as u8, 4, 2], haze, 1);
            let t = g.moved(0, 0, -hd * 2 / 3);
            pen.block(&t, 560, 560, 0, h * 2, same(mat::WALL + 8, mat::WALL + 9, mat::SLATE));
            pen.taper(&t, [-620, 620, -620, 620], h * 2, [-10, 10, -10, 10], h * 2 + 2300, same(mat::SLATE, mat::SLATE_DARK, mat::SLATE));
            if haze < 2 {
                // the clock
                let c = t.moved(0, h * 2 - 560, -566);
                let mut p = [[0; 3]; 8];
                for (q, r) in p.iter_mut().zip(&ROUND) {
                    *q = c.at(r.0 * 22, r.1 * 22, 0);
                }
                pen.face(&p, town(mat::LINE, haze), true, false);
                if c.o[2] > 0 && Raster::winding(&[project_far(p[0]), project_far(p[1]), project_far(p[2])]) > 0 {
                    for (a, l) in [(scene.minutes % 60 * 65536 / 60, 290), (scene.minutes % 720 * 65536 / 720, 190)] {
                        let (s, k) = (sin(a), cos(a));
                        let v = |r: i32, w: i32| c.at((s * r + k * w) >> 14, (k * r - s * w) >> 14, -8);
                        pen.face(&[v(0, -20), v(l, -14), v(l, 14), v(0, 20)], town(mat::METAL, 0), false, false);
                    }
                }
            }
        }
        obj::MILL => {
            pen.taper(g, [-hw, hw, -hw, hw], 0, [-hw * 5 / 8, hw * 5 / 8, -hw * 5 / 8, hw * 5 / 8], h, same(mat::WALL + 8, mat::WALL + 9, mat::ROOF));
            pen.taper(&g.moved(0, h, 0), [-hw * 3 / 4, hw * 3 / 4, -hw * 3 / 4, hw * 3 / 4], 0, [-60, 60, -60, 60], 420, same(mat::ROOF, mat::ROOF_DARK, mat::ROOF));
            let c = g.moved(0, h + 60, -hw);
            for i in 0..4 {
                let a = scene.time as i32 * 60 + i * 0x4000;
                let (s, k) = (sin(a), cos(a));
                let v = |r: i32, w: i32| c.at((s * r + k * w) >> 14, (k * r - s * w) >> 14, 0);
                pen.face(&[v(100, 0), v(1700, 0), v(1700, 330), v(400, 330)], town(mat::LINE, haze), false, false);
                pen.face(&[v(0, -25), v(1750, -25), v(1750, 25), v(0, 25)], town(mat::TRUNK, haze), false, false);
            }
        }
        obj::PERSON if g.o[2] < 90 * 256 && g.o[2] > NEAR => {
            let coat = [painted(paint::BODY, haze), painted(paint::BODY + 2, haze), painted(paint::BODY + 6, haze), painted(paint::BODY + 8, haze), town(mat::TRUNK, haze)][(o[6] % 5) as usize];
            let step = sin(scene.time as i32 * 2600 + o[6] as i32 * 999) >> 10;
            let legs = painted(paint::TYRE, haze);
            pen.post(g.o, -24 + step, 0, 220, 40, legs);
            pen.post(g.o, 24 - step, 0, 220, 40, legs);
            pen.post(g.o, 0, 200, 370, 110, coat);
            pen.blob(g.o, 0, 415, 38, 46, palette::hud::SKIN);
        }
        _ => {}
    }
}
fn project_far(v: V) -> P2 {
    project([v[0], v[1], v[2].max(NEAR)])
}
