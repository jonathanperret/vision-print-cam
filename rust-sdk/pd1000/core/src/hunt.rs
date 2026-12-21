//! The engine of Pocket Dimensional 1000, ported from `core/hunt.c` and `core/place.h` of
//! github.com/juliendorra/pocket-dimensional-1000 (commit ba2c30fe, 2026-12-20). Function for function and line for line: the
//! same integer arithmetic (C's `int` is `i32` here, with the same truncating `/` and `%`; C's `unsigned` is `u32`, wrapping), the
//! same order of random draws. `check/` compares this port with the original C on the host, output for output.
//!
//! Not ported: the lab's tuning (`PD_LAB`: the game build has bend = warp = strands = brightness = 100, lift = 30, no forced form,
//! variation 0, no inset) and the WebAssembly exports.
#![allow(clippy::too_many_arguments)]

// The game build's constants (hunt.c: the #else branch of PD_LAB).
const BEND: i32 = 100;
const WARP: i32 = 100;
const STRANDS: i32 = 100;
const BRIGHTNESS: i32 = 100;
const LIFT: i32 = 30;
const FORCED: i32 = 0;
const VARIATION: u32 = 0;
const INSET: i32 = 0;

fn clamp(x: i32, a: i32, b: i32) -> i32 {
    if x < a { a } else if x > b { b } else { x }
}
fn magnitude(n: i32) -> i32 {
    if n < 0 { -n } else { n }
}

/// Input 320 x 240 Y8 (any stride). Bits 0..7 strength (0..100), bits 8..9 band (0 = absent).
pub fn scan(y: &[u8], stride: usize, x: i32, row: i32) -> u32 {
    let cx = clamp(x, 33, 286);
    let cy = clamp(row, 33, 206);
    let s = stride as isize;
    let (mut edges, mut active) = (0i32, 0i32);
    let mut j = -32;
    while j < 32 {
        let mut i = -32;
        while i < 32 {
            let mut hits = 0;
            for v in 0..8 {
                for u in 0..8 {
                    let p = ((cy + j + v) as isize * s + (cx + i + u) as isize) as usize;
                    let g = magnitude(y[p + 1] as i32 - y[p - 1] as i32)
                        + magnitude(y[p + stride] as i32 - y[p - stride] as i32);
                    hits += (g >= 38) as i32;
                }
            }
            active += (hits >= 6) as i32;
            edges += hits;
            i += 8;
        }
        j += 8;
    }
    let score = clamp(edges / 17 + active, 0, 100);
    let family = if score < 32 || active < 7 { 0 } else if score < 55 { 1 } else if score < 82 { 2 } else { 3 };
    (score | (family << 8)) as u32
}

/// A strong, locally supported edge near a point, with its original gradient.
#[derive(Clone, Copy, Default, Debug, PartialEq, Eq)]
pub struct Edge {
    pub x: i32,
    pub y: i32,
    pub gx: i32,
    pub gy: i32,
    pub strength: i32,
}

/// `p` is the picture from its first row of interest (hunt.c passes `p + offset`); w x h is what may be read from there.
fn anchor(p: &[u8], w: i32, h: i32, x: i32, y: i32, radius: i32) -> Edge {
    let mut best = Edge::default();
    let mut merit = 0;
    let w_ = w as usize;
    let mut j = clamp(y - radius, 2, h - 3);
    while j <= y + radius && j < h - 2 {
        let mut i = clamp(x - radius, 2, w - 3);
        while i <= x + radius && i < w - 2 {
            let q = (j * w + i) as usize;
            let a = p[q + 1] as i32 - p[q - 1] as i32;
            let b = p[q + w_] as i32 - p[q - w_] as i32;
            let g = magnitude(a) + magnitude(b);
            if g >= 32 {
                let dx = i - x;
                let dy = j - y;
                let support = magnitude(p[q + 2] as i32 - p[q - 2] as i32) + magnitude(p[q + 2 * w_] as i32 - p[q - 2 * w_] as i32);
                let rank = g + support / 2 + 128 - ((dx * dx + dy * dy) * 200) / (radius * radius);
                if rank > merit {
                    merit = rank;
                    best = Edge { x: i, y: j, gx: a, gy: b, strength: g };
                }
            }
            i += 1;
        }
        j += 1;
    }
    best
}

#[derive(Clone, Copy, Default, Debug, PartialEq, Eq)]
struct Pt {
    x: i32,
    y: i32,
}
#[derive(Clone, Copy, Default, Debug)]
struct Arc {
    a: Pt,
    b: Pt,
    c: Pt,
    d: Pt,
    width: i32,
    opacity: i32,
}

const ARCS: usize = 144;
const ROWS: i32 = 8;

struct Field {
    w: i32,
    h: i32,
    s: i32,
    ax: i32,
    ay: i32,
    bx: i32,
    by: i32,
    band: i32,
    n: usize,
    links: i32,
    phase: i32,
    flow: i32,
    state: u32,
    origin: Pt,
    arc: [Arc; ARCS],
}

fn mix32(mut n: u32) -> u32 {
    n ^= n >> 16;
    n = n.wrapping_mul(0x7feb352d);
    n ^= n >> 15;
    n = n.wrapping_mul(0x846ca68b);
    n ^ (n >> 16)
}
fn plus(a: Pt, b: Pt) -> Pt {
    Pt { x: a.x + b.x, y: a.y + b.y }
}
fn lerp(a: Pt, b: Pt, t: i32) -> Pt {
    Pt { x: a.x + (b.x - a.x) * t / 256, y: a.y + (b.y - a.y) * t / 256 }
}
fn cubic(a: &Arc, t: i32) -> Pt {
    let q = lerp(a.b, a.c, t);
    lerp(lerp(lerp(a.a, a.b, t), q, t), lerp(q, lerp(a.c, a.d, t), t), t)
}

// ------------------------------------------------------------------------------------------------------------- place.h
const PLACES: usize = 12;
const GRID: i32 = 40;
const MAP_ROWS: i32 = 30;
const LANDMARKS: usize = 9 * 7;
const MAP: usize = (GRID * MAP_ROWS) as usize;

#[derive(Clone, Copy, Default)]
struct Mark {
    sign: u8,
    valid: u8,
    light: u8,
}
#[derive(Clone, Copy)]
struct Place {
    reference: [Mark; LANDMARKS],
    key: u32,
    used: u32,
    x: i32,
    y: i32,
    band: i32,
}
const EMPTY_PLACE: Place = Place { reference: [Mark { sign: 0, valid: 0, light: 0 }; LANDMARKS], key: 0, used: 0, x: 0, y: 0, band: 0 };

fn bits(mut n: u32) -> i32 {
    n = n.wrapping_sub((n >> 1) & 85);
    n = (n & 51) + ((n >> 2) & 51);
    ((n + (n >> 4)) & 15) as i32
}
fn project(a: i32, center: i32, z: i32, off: i32) -> i32 {
    center + ((a - center) * z + 1024 + 8) / 16 - 64 + off
}

/// The engine: one printer job at a time (hunt.c keeps a single static `Field`), plus the session's memory of places.
pub struct Engine {
    field: Field,
    shadow: [u8; ROWS as usize * 640],
    glint: [u8; ROWS as usize * 640],
    places: [Place; PLACES],
    tick: u32,
    reused: i32,
    last_form: i32,
    map: [Mark; MAP],
    gray: [u8; MAP],
    service: Option<fn()>,
}

impl Engine {
    pub const fn new() -> Self {
        Engine {
            field: Field {
                w: 0,
                h: 0,
                s: 0,
                ax: 0,
                ay: 0,
                bx: 0,
                by: 0,
                band: 0,
                n: 0,
                links: 0,
                phase: 0,
                flow: 0,
                state: 0,
                origin: Pt { x: 0, y: 0 },
                arc: [Arc { a: Pt { x: 0, y: 0 }, b: Pt { x: 0, y: 0 }, c: Pt { x: 0, y: 0 }, d: Pt { x: 0, y: 0 }, width: 0, opacity: 0 }; ARCS],
            },
            shadow: [0; ROWS as usize * 640],
            glint: [0; ROWS as usize * 640],
            places: [EMPTY_PLACE; PLACES],
            tick: 0,
            reused: 0,
            last_form: 0,
            map: [Mark { sign: 0, valid: 0, light: 0 }; MAP],
            gray: [0; MAP],
            service: None,
        }
    }

    /// What hunt.c calls `pd_service()` (with PD_COOPERATIVE) during long work: the place search and every 8 rows of development.
    pub fn set_service(&mut self, service: fn()) {
        self.service = Some(service);
    }

    pub fn matched(&self) -> i32 {
        self.reused
    }
    pub fn morphology(&self) -> i32 {
        self.last_form
    }
    pub fn forget(&mut self) {
        for p in self.places.iter_mut() {
            p.used = 0;
        }
        self.tick = 0;
        self.reused = 0;
    }

    // --------------------------------------------------------------------------------------------- the random generator
    fn rnd(&mut self, n: i32) -> i32 {
        self.field.state = self.field.state.wrapping_mul(1664525).wrapping_add(1013904223);
        ((self.field.state >> 8) % (n as u32)) as i32
    }
    fn vary(&mut self, n: i32) -> i32 {
        self.rnd(2 * n + 1) - n
    }

    // --------------------------------------------------------------------------------------------- geometry
    fn delta(&self, x: i32, y: i32) -> Pt {
        let f = &self.field;
        Pt { x: (x * f.ax + y * f.bx) / 16, y: (x * f.ay + y * f.by) / 16 }
    }
    fn local(&self, x: i32, y: i32) -> Pt {
        plus(self.field.origin, self.delta(x, y))
    }
    fn pin(&mut self, src: &[u8], x: i32, y: i32, r: i32) -> Pt {
        let q = self.local(x, y);
        let f = &self.field;
        let s = f.s;
        let cx = clamp(q.x / 16, 9 * s, f.w - 9 * s);
        let pad = (INSET + 6) * s;
        let height = f.h - 2 * pad;
        let cy = clamp(q.y / 16, pad + 6 * s, f.h - pad - 6 * s);
        let start = &src[(pad * f.w) as usize..];
        let mut e = anchor(start, f.w, height, cx, cy - pad, r * s);
        if e.strength == 0 {
            e = anchor(start, f.w, height, cx, cy - pad, r * 2 * s);
        }
        if e.strength != 0 {
            self.field.links += 1;
            return Pt { x: 16 * e.x, y: 16 * (e.y + pad) };
        }
        Pt { x: cx * 16, y: cy * 16 }
    }
    fn thread(&mut self, a: Pt, b: Pt, c: Pt, d: Pt, width: i32, opacity: i32) {
        if self.field.n >= ARCS || STRANDS == 0 {
            return;
        }
        let b = lerp(lerp(a, d, 85), b, BEND * 256 / 100);
        let c = lerp(lerp(a, d, 171), c, BEND * 256 / 100);
        let s = self.field.s;
        let n = self.field.n;
        self.field.arc[n] = Arc { a, b, c, d, width: (width + 1) * s, opacity };
        self.field.n += 1;
    }
    fn ribbon(&mut self, a: Pt, b: Pt, c: Pt, d: Pt, count: i32, fan: i32, twist: i32) {
        let n = clamp((count * STRANDS + 50) / 100, 1, 25);
        let dx = d.x - a.x;
        let dy = d.y - a.y;
        let norm = magnitude(dx) + magnitude(dy) + 1;
        let s = self.field.s;
        let v = Pt { x: -dy * s * 16 / norm, y: dx * s * 16 / norm };
        for k in 0..n {
            let r = (if k % 2 != 0 { 1 } else { -1 }) * ((k + 1) / 2);
            let off = r * fan * 2 / n;
            let other = off * twist / 100;
            let mut m = Pt { x: b.x + v.x * off, y: b.y + v.y * off };
            let mut l = Pt { x: c.x + v.x * other, y: c.y + v.y * other };
            let (mut width, mut opacity) = (27, 255);
            if k != 0 {
                let mx = self.vary(3);
                let my = self.vary(3);
                m = plus(m, self.delta(mx, my));
                let lx = self.vary(4);
                let ly = self.vary(4);
                l = plus(l, self.delta(lx, ly));
                width = 8 + self.rnd(10);
                opacity = 155 + self.rnd(96);
            }
            self.thread(a, m, l, d, width, opacity);
        }
    }
    fn many(&self, n: i32) -> i32 {
        clamp((n * STRANDS + 50) / 100, 1, 32)
    }

    /// Comb of sweeping streamers emerging from a translucent, ribbed bell.
    fn mantle(&mut self, src: &[u8]) {
        let r = 39 + self.rnd(21);
        let top = 64 + self.rnd(32);
        let drift = self.vary(42);
        let left = self.pin(src, -r, -13, 15);
        let right = self.pin(src, r, -13, 15);
        let rim = Arc { a: left, b: self.local(-r / 2, -27), c: self.local(r / 2, 4), d: right, width: 0, opacity: 0 };
        self.ribbon(left, rim.b, rim.c, right, 5, 12, 65);
        let (b, c) = (self.local(-r - 3, -top), self.local(r - 5, -top - 16));
        self.ribbon(left, b, c, right, 6, 15, 100);
        let n = self.many(12);
        for i in 1..=n {
            let t = i * 256 / (n + 1);
            let x = (t - 128) * r / 128;
            let start = cubic(&rim, t);
            let (b, c, d) = (self.local(x * 5 / 4, -56), self.local(x * 2 / 3, -top), self.local(0, -top * 3 / 4));
            self.thread(start, b, c, d, 8, 165);
        }
        let n = 4 + self.field.band + self.rnd(3);
        for i in 0..n {
            let t = 24 + 208 * i / (n - 1);
            let x = (t - 128) * r / 128;
            let ey = 46 + self.rnd(44);
            let end = self.pin(src, x * 2 + drift, ey, 14);
            let mx = x * 2 + drift + self.vary(15);
            let m = self.local(mx, 19);
            let lx = x / 2 - drift + self.vary(20);
            let ly = 48 + self.rnd(22);
            let l = self.local(lx, ly);
            let fan = 9 + self.rnd(12);
            self.ribbon(cubic(&rim, t), m, l, end, if i % 2 != 0 { 2 } else { 4 }, fan, -65);
        }
    }

    /// Asymmetrically folded paired sails, with a second smaller pair.
    fn sails(&mut self, src: &[u8]) {
        let root = self.field.origin;
        let base = self.pin(src, 0, 20, 10);
        let sweep = 33 + self.rnd(33);
        let mut sign = -1;
        while sign <= 1 {
            let l = 78 + self.rnd(25);
            let up = sweep + self.vary(15);
            let tip = self.pin(src, sign * l, -up, 17);
            let m = self.local(sign * (l + 12), 15);
            let k = self.local(sign * (l / 2), -up - 28);
            let b = self.local(sign * 17, -up + 6);
            self.ribbon(root, b, k, tip, 6, 21, 74);
            let c = self.local(sign * 25, 33);
            self.ribbon(tip, m, c, base, 6, 20, 47);
            let n = self.many(7);
            for i in 1..=n {
                let t = i * 256 / (n + 1);
                let b = lerp(k, self.local(sign * 33, 44), t);
                self.thread(root, b, lerp(tip, m, t), tip, 8, 172);
            }
            let tx = sign * (48 + self.rnd(44));
            let ty = 42 + self.rnd(41);
            let tail = self.pin(src, tx, ty, 16);
            let (b, c) = (self.local(sign * 81, 4), self.local(sign * 28, 58));
            self.ribbon(root, b, c, tail, 6, 23, -81);
            sign += 2;
        }
        let px = self.vary(9);
        let a = self.pin(src, px, -39, 12);
        let (b, c) = (self.local(-8, -5), self.local(12, 21));
        self.ribbon(a, b, c, base, 5, 9, 36);
    }

    /// A twisting spine with membranous, periodically crossing ribs.
    fn coil(&mut self, src: &[u8]) {
        let amp = 60 + self.rnd(61);
        let flip = if self.rnd(2) != 0 { -1 } else { 1 };
        let ay = self.vary(31);
        let a = self.pin(src, -108, ay, 20);
        let dy = self.vary(26);
        let d = self.pin(src, 110, dy, 21);
        let b = self.local(-36, -amp * flip);
        let c = self.local(32, amp * flip);
        self.ribbon(a, b, c, d, 8, 23, -115);
        let n = self.many(22);
        let span = 26 + self.rnd(29);
        let len = 48 + self.rnd(39);
        let spine = Arc { a, b, c, d, width: 0, opacity: 0 };
        for i in 0..n {
            let t = i * (256 - len) / n;
            let l = cubic(&spine, t);
            let r = cubic(&spine, t + len);
            let mid = cubic(&spine, t + len / 2);
            let dy = (i * 2 - n) * span * 2 / n;
            let (b1, c1) = (plus(mid, self.delta(-10, dy)), plus(mid, self.delta(12, dy)));
            self.thread(l, b1, c1, r, 11, 214);
            let (b2, c2) = (plus(mid, self.delta(7, -dy)), plus(mid, self.delta(15, -dy)));
            self.thread(l, b2, c2, r, 7, 176);
        }
        let mut k = -1;
        while k <= 1 {
            let (b, c) = (self.local(34 * k, -25 * k), self.local(k * 68, 80 * k));
            let d = self.pin(src, k * 80, k * 50, 18);
            self.ribbon(cubic(&spine, 130), b, c, d, 4, 13, 85);
            k += 2;
        }
    }

    /// Dendritic growth. Branch tangents inherit the trunk's direction.
    fn dendrite(&mut self, src: &[u8]) {
        let start = self.pin(src, -78, 49, 20);
        let tip = self.pin(src, 66, -54, 19);
        let trunk = Arc { a: start, b: self.local(-36, 70), c: self.local(-27, -58), d: tip, width: 0, opacity: 0 };
        self.ribbon(trunk.a, trunk.b, trunk.c, trunk.d, 8, 18, -57);
        let n = 6 + self.field.band + self.rnd(3);
        for i in 0..n {
            let t = 27 + i * 180 / n;
            let sign = if i % 2 != 0 { -1 } else { 1 };
            let root = cubic(&trunk, t);
            let ex = (t - 128) * 97 / 128 + sign * 37 + self.vary(17);
            let ey = sign * (41 + self.rnd(36)) - (t - 128) / 4;
            let end = self.pin(src, ex, ey, 17);
            let fy = sign * (23 + self.rnd(20));
            let fork = plus(root, self.delta(sign * 12, fy));
            let arm = Arc { a: root, b: plus(root, self.delta(23, -9)), c: fork, d: end, width: 0, opacity: 0 };
            self.ribbon(root, arm.b, fork, end, 4, 10, 120);
            let leaves = self.many(3 + self.field.band);
            for j in 0..leaves {
                let k = 73 + 135 * j / leaves;
                let a = cubic(&arm, k);
                let bx = (if j % 2 != 0 { 20 } else { -20 }) + self.vary(9);
                let b = plus(a, self.delta(bx, sign * 8));
                let dx = (if j % 2 != 0 { 27 } else { -31 }) + self.vary(13);
                let dyy = sign * (13 + self.rnd(24));
                let d = plus(a, self.delta(dx, dyy));
                let c1 = plus(d, self.delta(-16, -sign * 18));
                self.thread(a, b, c1, d, 10, 217);
                let c2 = plus(d, self.delta(8, -sign * 7));
                self.thread(a, b, c2, d, 6, 165);
            }
        }
    }

    /// Quarter turns of a contracting spiral, with a free streaming tail.
    fn vortex(&mut self, src: &[u8]) {
        let mut r = 54 + self.rnd(23);
        let fall = 74 + self.rnd(14);
        let a = self.pin(src, -106, -46, 17);
        let mut d = self.pin(src, 0, -r, 15);
        let (b, c) = (self.local(-79, 73), self.local(-102, -r - 25));
        self.ribbon(a, b, c, d, 9, 35, 62);
        static VX: [i32; 4] = [0, 1, 0, -1];
        static VY: [i32; 4] = [-1, 0, 1, 0];
        for i in 0..10 {
            let j = (i % 4) as usize;
            let k = ((i + 1) % 4) as usize;
            let next = r * fall / 100;
            let b = plus(d, self.delta(VX[k] * r * 59 / 100, VY[k] * r * 59 / 100));
            let e = self.local(VX[k] * next, VY[k] * next);
            let c = plus(e, self.delta(VX[j] * r * 53 / 100, VY[j] * r * 53 / 100));
            self.ribbon(d, b, c, e, if i < 5 { 5 } else { 3 }, r / 5, 90);
            let n = self.many(if i < 4 { 5 } else { 2 });
            let arc = Arc { a: d, b, c, d: e, width: 0, opacity: 0 };
            for l in 0..n {
                let g = cubic(&arc, 256 * l / n);
                let h = lerp(g, self.field.origin, 100);
                let hh = plus(h, self.delta(-VX[k] * 9, -VY[k] * 9));
                self.thread(g, lerp(g, h, 112), hh, h, 7, 172);
            }
            d = e;
            r = next;
        }
        for i in 0..3 {
            let tx = 80 + self.rnd(25);
            let (b, c) = (self.local(59, 42 + i * 16), self.local(26, -50 + i * 29));
            let ty = self.vary(64);
            let end = self.pin(src, tx, ty, 15);
            self.ribbon(d, b, c, end, 4, 14, -72);
        }
    }

    /// A folded fan, swept by a common current between two edge clusters.
    fn plume(&mut self, src: &[u8]) {
        let base = self.pin(src, -100, 48, 16);
        let tip = self.pin(src, 92, -41, 18);
        let bow = 57 + self.rnd(47);
        let spine = Arc { a: base, b: self.local(-47, 51), c: self.local(-45, -bow), d: tip, width: 0, opacity: 0 };
        self.ribbon(base, spine.b, spine.c, tip, 7, 16, 131);
        let n = self.many(24);
        let end = self.pin(src, 95, 40, 22);
        for i in 0..n {
            let t = i * 242 / n;
            let a = cubic(&spine, t);
            let d = lerp(end, tip, t);
            let bx = 18 + self.vary(5);
            let b = plus(a, self.delta(bx, 35 + t / 8));
            let c = plus(d, self.delta(-53, 65 - t / 3));
            let width = 8 + self.rnd(8);
            let opacity = 170 + self.rnd(80);
            self.thread(a, b, c, d, width, opacity);
        }
        for i in 0..4 {
            let a = cubic(&spine, 20 + i * 30);
            let (b, c) = (plus(a, self.delta(-24, -30)), self.local(-86 + i * 24, -84));
            let d = self.pin(src, -55 + i * 32, -60, 14);
            self.ribbon(a, b, c, d, 3, 14, 70);
        }
    }

    // --------------------------------------------------------------------------------------------- rasterising
    fn segment(&mut self, a: Pt, b: Pt, radius: i32, alpha: i32, y0: i32) {
        let dx = b.x - a.x;
        let dy = b.y - a.y;
        let nx = magnitude(dx);
        let ny = magnitude(dy);
        let w = self.field.w;
        let mut n = (nx + ny + 11) / 12;
        let reach = radius + 22;
        if n == 0 {
            n = 1;
        }
        for k in 0..n {
            let x = a.x + dx * k / n;
            let y = a.y + dy * k / n - y0 * 16;
            let left = clamp((x - reach) / 16, 0, w - 1);
            let right = clamp((x + reach) / 16, 0, w - 1);
            let top = clamp((y - reach) / 16, 0, ROWS - 1);
            let bottom = clamp((y + reach) / 16, 0, ROWS - 1);
            for j in top..=bottom {
                let v = magnitude(j * 16 - y);
                for i in left..=right {
                    let u = magnitude(i * 16 - x);
                    let distance = if u > v { u + 3 * v / 8 } else { v + 3 * u / 8 };
                    if distance >= reach {
                        continue;
                    }
                    let at = (j * w + i) as usize;
                    let dark = clamp(128 + (radius - distance) * 13, 0, 255) * alpha / 255;
                    let spec = clamp((radius * 9 / 20 - distance + 7) * 22, 0, 255) * clamp(radius - 12, 0, 13) / 13;
                    if dark > self.shadow[at] as i32 {
                        self.shadow[at] = dark as u8;
                    }
                    if spec > self.glint[at] as i32 {
                        self.glint[at] = spec as u8;
                    }
                }
            }
        }
    }
    fn drift(&self, mut pt: Pt, env: i32, weight: i32) -> Pt {
        let f = &self.field;
        let x = pt.x / (f.s * 16);
        let y = pt.y / (f.s * 16);
        let z = f.phase;
        let a = wave(2 * x + y + z) + wave(x - 4 * y + z) / 3;
        let b = wave(x - 2 * y - z) + wave(5 * x + y - z) / 4;
        let k = f.flow * env / 256 * f.s * BEND / 100;
        pt.x += a * k / 112;
        pt.y += b * k / 104;
        if weight < 16 {
            pt.x += wave(x + 3 * y + z * weight) * k / 440;
            pt.y += wave(x * 4 - y + weight * 41) * k / 414;
        }
        pt
    }
    fn soft_edge(&self, x: i32, a: i32, b: i32) -> i32 {
        let u = if x < a { a - x } else if x > b { x - b } else { 0 };
        let edge = self.field.s * 72;
        if u == 0 {
            return x;
        }
        if x < a { a - edge * u / (edge + u) } else { b + edge * u / (edge + u) }
    }
    fn fit(&self, a: Pt) -> Pt {
        let f = &self.field;
        let border = 6 * f.s * 16;
        let pad = (INSET + 6) * f.s * 16;
        Pt { x: self.soft_edge(a.x, border, f.w * 16 - border), y: self.soft_edge(a.y, pad, f.h * 16 - pad) }
    }
    fn draw_arc(&mut self, a: Arc, y0: i32) {
        let lo = y0 * 16 - 96;
        let hi = (y0 + ROWS) * 16 + 96;
        let (s, flow, h) = (self.field.s, self.field.flow, self.field.h);
        let slack = s * flow * BEND / 22;
        let pad = (INSET + 6) * s * 16;
        if (lo > pad && a.a.y < lo - slack && a.b.y < lo - slack && a.c.y < lo - slack && a.d.y < lo - slack)
            || (hi < h * 16 - pad && a.a.y > hi + slack && a.b.y > hi + slack && a.c.y > hi + slack && a.d.y > hi + slack)
        {
            return;
        }
        let len = magnitude(a.a.x - a.b.x)
            + magnitude(a.a.y - a.b.y)
            + magnitude(a.b.x - a.c.x)
            + magnitude(a.b.y - a.c.y)
            + magnitude(a.d.x - a.c.x)
            + magnitude(a.d.y - a.c.y);
        let steps = clamp(len / 122, 12, 80);
        let mut prev = self.fit(a.a);
        for k in 1..=steps {
            let t = 256 * k / steps;
            let q = self.fit(self.drift(cubic(&a, t), 4 * t * (256 - t) / 256, a.width / s));
            if !((prev.y < lo && q.y < lo) || (prev.y > hi && q.y > hi)) {
                let m = t - 128 / steps;
                let envelope = 4 * m * (256 - m) / 256;
                let mut r = a.width * (45 + 211 * envelope / 256) / 256;
                r += r * wave(m * 3 + a.a.x + a.d.y) / 1400;
                self.segment(prev, q, r, a.opacity * (120 + 136 * envelope / 256) / 256, y0);
            }
            prev = q;
        }
    }
    fn develop(&mut self, p: &mut [u8]) {
        let w = self.field.w;
        let wu = w as usize;
        let mut line = [0u8; 640];
        let mut paper = [0u8; 256];
        let mut spread = [0u8; 640];
        for (i, v) in paper.iter_mut().enumerate() {
            let i = i as i32;
            *v = (i + (255 - i) * LIFT / 100) as u8;
        }
        let mut y = 0;
        while y < self.field.h {
            if let Some(f) = self.service {
                f();
            }
            let (s, h) = (self.field.s, self.field.h);
            if y + ROWS < INSET * s || y >= h - INSET * s {
                y += ROWS;
                continue;
            }
            for i in 0..wu * ROWS as usize {
                self.shadow[i] = 0;
                self.glint[i] = 0;
            }
            for i in 0..self.field.n {
                let arc = self.field.arc[i];
                self.draw_arc(arc, y);
            }
            for j in 0..ROWS {
                let row = ((y + j) * w) as usize;
                let mask = &self.shadow[j as usize * wu..j as usize * wu + wu];
                let shine = &self.glint[j as usize * wu..j as usize * wu + wu];
                // A fading pressure field around each fibre displaces the surrounding photograph.
                let mut reach = 0i32;
                for i in 0..wu {
                    line[i] = p[row + i];
                    reach = reach * 226 / 256;
                    if mask[i] as i32 > reach {
                        reach = mask[i] as i32;
                    }
                    spread[i] = reach as u8;
                }
                reach = 0;
                for i in (0..wu).rev() {
                    reach = reach * 226 / 256;
                    if mask[i] as i32 > reach {
                        reach = mask[i] as i32;
                    }
                    spread[i] = ((reach + spread[i] as i32) / 2) as u8;
                }
                for i in 0..w {
                    let iu = i as usize;
                    let left = mask[if i >= 2 { iu - 2 } else { 0 }] as i32;
                    let right = mask[if i < w - 2 { iu + 2 } else { wu - 1 }] as i32;
                    let pressure = spread[iu] as i32;
                    if pressure == 0 {
                        p[row + iu] = paper[line[iu] as usize];
                        continue;
                    }
                    let dir = wave((i + 2 * (y + j)) / s + self.field.phase);
                    let offset = (left - right + pressure * dir / 128) * WARP * s / 3900;
                    let reference = clamp(i + offset, 0, w - 1);
                    let depth = clamp(pressure * s * WARP / 4550, 0, h - 1 - y - j);
                    let shade = if depth != 0 { p[row + (reference + depth * w) as usize] as i32 } else { line[reference as usize] as i32 };
                    let mut v = paper[shade as usize] as i32;
                    let a = clamp((mask[iu] as i32 + pressure * 3 / 4) * BRIGHTNESS / 100, 0, 255);
                    let light = clamp((shine[iu] as i32 + left / 8) * BRIGHTNESS / 100, 0, 255);
                    let ink = (shade * shade) / 1100;
                    // Preserve a thin bright seam inside textured shadow.
                    v += ((ink - v) * a) / 255;
                    v += ((255 - v) * light) / 255;
                    p[row + iu] = v as u8;
                }
            }
            y += ROWS;
        }
    }

    // --------------------------------------------------------------------------------------------- place.h
    fn describe(&mut self, p: &[u8], s: i32) {
        for y in 0..MAP_ROWS {
            for x in 0..GRID {
                let mut sum = 0i32;
                let mut j = 1;
                while j < 8 {
                    let mut i = 1;
                    while i < 8 {
                        sum += p[((8 * y + j) * s * 320 * s + (8 * x + i) * s) as usize] as i32;
                        i += 2;
                    }
                    j += 2;
                }
                self.gray[(y * GRID + x) as usize] = (sum / 16) as u8;
            }
        }
        // Ordinal comparisons tolerate changes in exposure. Ignore weak votes.
        static D: [i32; 8] = [2, 82, 80, 78, -2, -82, -80, -78];
        for y in 2..MAP_ROWS - 2 {
            for x in 2..GRID - 2 {
                let k = (y * GRID + x) as usize;
                let mut m = Mark { sign: 0, valid: 0, light: self.gray[k] };
                for (i, d) in D.iter().enumerate() {
                    let diff = self.gray[(k as i32 + d) as usize] as i32 - self.gray[k] as i32;
                    if magnitude(diff) >= 5 {
                        m.valid |= 1 << i;
                    }
                    if diff > 0 {
                        m.sign |= 1 << i;
                    }
                }
                self.map[k] = m;
            }
        }
    }
    fn agrees(&self, a: &Place, z: i32, dx: i32, dy: i32) -> bool {
        let (mut n, mut k, mut bias, mut light) = (0usize, 0usize, 0i32, 0i32);
        let mut diff = [0i32; LANDMARKS];
        let mut reference = [0i32; LANDMARKS];
        let mut j = 3;
        while j <= 27 {
            let v = project(j, 15, z, dy);
            let mut i = 4;
            while i <= 36 {
                let u = project(i, 20, z, dx);
                if !(u < 2 || u >= GRID - 2 || v < 2 || v >= MAP_ROWS - 2) {
                    reference[n] = a.reference[k].light as i32;
                    light += reference[n];
                    diff[n] = self.map[(v * GRID + u) as usize].light as i32 - reference[n];
                    bias += diff[n];
                    n += 1;
                }
                i += 4;
                k += 1;
            }
            j += 4;
        }
        if n == 0 {
            return false;
        }
        let n_ = n as i32;
        let (mut err, mut spread) = (0, 0);
        for i in 0..n {
            err += magnitude(diff[i] - bias / n_);
            spread += magnitude(reference[i] - light / n_);
        }
        err * 10 < spread * 5 + 55 * n_
    }
    fn locate(&mut self, p: &[u8], s: i32, root: &mut Edge, key: &mut u32, band: &mut i32, x: i32, y: i32) -> i32 {
        self.describe(p, s);
        let mut old = 0usize;
        let mut best: Option<usize> = None;
        let (mut top, mut bx, mut by, mut zoom) = (54, 0, 0, 16);
        for ai in 0..PLACES {
            if self.places[ai].used < self.places[old].used {
                old = ai;
            }
            if self.places[ai].used == 0 {
                continue;
            }
            {
                let a = &self.places[ai];
                if *key == a.key && root.x / s == a.x && root.y / s == a.y {
                    *band = a.band;
                    self.tick += 1;
                    self.places[ai].used = self.tick;
                    self.reused = 1;
                    return 16;
                }
            }
            for z in 11..=24 {
                for dy in -5..=5 {
                    for dx in -6..=6 {
                        if dx == -6 && dy == -5 {
                            if let Some(f) = self.service {
                                f();
                            }
                        }
                        let a = &self.places[ai];
                        let px = 160 + (a.x - 160) * z / 16 + 8 * dx;
                        let py = 120 + (a.y - 120) * z / 16 + 8 * dy;
                        if magnitude(px - x) > 72 || magnitude(py - y) > 64 {
                            continue;
                        }
                        let (mut votes, mut bad, mut support, mut k) = (0, 0, 0, 0usize);
                        let mut j = 3;
                        while j <= 27 {
                            let v = project(j, 15, z, dy);
                            let mut i = 4;
                            while i <= 36 {
                                let u = project(i, 20, z, dx);
                                if !(u < 2 || u >= GRID - 2 || v < 2 || v >= MAP_ROWS - 2) {
                                    let b = self.map[(v * GRID + u) as usize];
                                    let r = a.reference[k];
                                    let valid = (r.valid & b.valid) as u32;
                                    votes += bits(valid);
                                    bad += bits(valid & (b.sign ^ r.sign) as u32);
                                    support += (bits(valid) >= 3) as i32;
                                }
                                i += 4;
                                k += 1;
                            }
                            j += 4;
                        }
                        if support < 13 || votes < 75 {
                            continue;
                        }
                        let score = (votes - 2 * bad) * 100 / (votes + 14) - (magnitude(dx) + magnitude(dy) + magnitude(z - 16)) / 4;
                        if score > top && self.agrees(a, z, dx, dy) {
                            top = score;
                            best = Some(ai);
                            bx = px;
                            by = py;
                            zoom = z;
                        }
                    }
                }
            }
        }
        if let Some(bi) = best {
            let mut e = anchor(p, 320 * s, 240 * s, bx * s, by * s, 10 * s);
            if e.strength == 0 {
                e = anchor(p, 320 * s, 240 * s, bx * s, by * s, 22 * s);
            }
            if e.strength != 0 {
                *key = self.places[bi].key;
                *band = self.places[bi].band;
                *root = e;
                self.tick += 1;
                self.places[bi].used = self.tick;
                self.reused = 1;
                return zoom;
            }
        }
        let mut k = 0;
        let mut j = 3;
        while j <= 27 {
            let mut i = 4;
            while i <= 36 {
                self.places[old].reference[k] = self.map[(j * GRID + i) as usize];
                k += 1;
                i += 4;
            }
            j += 4;
        }
        let o = &mut self.places[old];
        o.x = root.x / s;
        o.y = root.y / s;
        o.band = *band;
        o.key = *key;
        self.tick += 1;
        o.used = self.tick;
        16
    }

    // --------------------------------------------------------------------------------------------- render
    fn render(&mut self, p: &mut [u8], s: i32, x: i32, row: i32, mut band: i32, remember: bool) -> u32 {
        self.reused = 0;
        self.last_form = 0;
        if !(1..=3).contains(&band) || (s != 1 && s != 2) {
            return 0;
        }
        let w = 320 * s;
        let h = 240 * s;
        let x = clamp(x, 33, 286) * s;
        let row = clamp(row, 33, 206) * s;
        let crop = INSET * s;
        let mut c = anchor(&p[(crop * w) as usize..], w, h - 2 * crop, x, row - crop, 34 * s);
        c.y += crop;
        if c.strength == 0 {
            return 0;
        }
        let mut fingerprint = (c.gx + 257 * c.gy + 641 * c.y + 137 * c.x) as u32;
        let mut j = -24;
        while j <= 24 {
            let mut i = -24;
            while i <= 24 {
                fingerprint = fingerprint.wrapping_mul(16777619) ^ p[((row + j * s) * w + x + i * s) as usize] as u32;
                i += 12;
            }
            j += 12;
        }
        let mut key = mix32(fingerprint);
        let zoom = if remember { self.locate(p, s, &mut c, &mut key, &mut band, x / s, row / s) } else { 16 };
        let form = if FORCED != 0 { FORCED } else { 1 + ((key % 6 + VARIATION % 6) % 6) as i32 };
        self.last_form = form;
        self.field.state = mix32(key.wrapping_add(VARIATION.wrapping_mul(2593)).wrapping_add((form as u32).wrapping_mul(733)));
        {
            let f = &mut self.field;
            f.w = w;
            f.h = h;
            f.s = s;
            f.n = 0;
            f.links = 0;
            f.band = band;
            f.phase = (key % 256) as i32;
            f.flow = (f.state % 45) as i32 + 28;
        }
        // Rotate around the detected edge. Steer inward near a frame boundary.
        let cx = clamp(c.x, 76 * s, 244 * s);
        let cy = clamp(c.y, 72 * s, 168 * s);
        self.field.origin = Pt { x: cx * 16, y: cy * 16 };
        static SN: [i32; 16] = [0, 98, 181, 237, 256, 237, 181, 98, 0, -98, -181, -237, -256, -237, -181, -98];
        let mut angle = self.rnd(5) - 2;
        if self.rnd(2) != 0 {
            angle += 8;
        }
        let co = SN[((angle + 4) & 15) as usize];
        let si = SN[((angle + 16) & 15) as usize];
        let mut scale = (88 + self.rnd(22) + band * 3) * s;
        let mut aspect = (76 + self.rnd(34)) * s;
        scale = scale * (zoom + 16) / 32;
        aspect = aspect * (zoom + 16) / 32;
        let shear = self.vary(49);
        let flip = if self.rnd(2) != 0 { 1 } else { -1 };
        {
            let f = &mut self.field;
            f.ax = co * scale / 100;
            f.ay = si * scale / (if INSET != 0 { 127 } else { 110 });
            f.bx = (-si + shear) * aspect * flip / 100;
            f.by = co * aspect * flip / (if INSET != 0 { 111 } else { 100 });
        }
        {
            let src: &[u8] = p;
            match form {
                1 => self.mantle(src),
                2 => self.sails(src),
                3 => self.coil(src),
                4 => self.dendrite(src),
                5 => self.vortex(src),
                _ => self.plume(src),
            }
        }
        if self.field.n == 0 {
            return 0;
        }
        // Preserve an attachment to the exact detection point even at the edge.
        let root = Pt { x: 16 * c.x, y: 16 * c.y };
        let join = cubic(&self.field.arc[0], 128);
        if magnitude(join.x - root.x) + magnitude(join.y - root.y) > 16 * s * 9 {
            let b = plus(root, self.delta(-10, 6));
            self.ribbon(root, b, lerp(root, join, 155), join, 3, 10, 70);
        }
        self.develop(p);
        (self.field.links + 1) as u32
    }

    /// Develop `p` (Y8, 320 x 240 for s = 1, 640 x 480 for s = 2) around (x, row) in LCD pixels. Stateless.
    pub fn expose(&mut self, p: &mut [u8], s: i32, x: i32, row: i32, band: i32) -> u32 {
        self.render(p, s, x, row, band, false)
    }
    /// The same with the session's memory of places: a view that overlaps a recent one keeps its being.
    pub fn encounter(&mut self, p: &mut [u8], s: i32, x: i32, row: i32, band: i32) -> u32 {
        self.render(p, s, x, row, band, true)
    }
}

impl Default for Engine {
    fn default() -> Self {
        Self::new()
    }
}

/// Shared, smooth pressure waves: an integer parabola approximating a sine, period 256.
fn wave(t: i32) -> i32 {
    let u = ((t as u32) & 127) as i32;
    let v = u * (128 - u) / 16;
    if (t as u32) & 128 != 0 { -v } else { v }
}

/// False colour for the display only (input is visible-light luma). 0xRRGGBB.
pub fn palette(value: u32) -> u32 {
    static RGB: [[u32; 3]; 9] = [
        [2, 3, 20],
        [10, 11, 57],
        [24, 23, 125],
        [33, 54, 200],
        [15, 113, 239],
        [0, 178, 252],
        [53, 231, 255],
        [168, 250, 255],
        [245, 255, 255],
    ];
    let i = ((value & 255) >> 5) as usize;
    let f = value & 31;
    let mut color = 0u32;
    for k in 0..3 {
        let ch = RGB[i][k] * (32 - f) + RGB[i + 1][k] * f;
        color = (color << 8) | (ch >> 5);
    }
    color
}
