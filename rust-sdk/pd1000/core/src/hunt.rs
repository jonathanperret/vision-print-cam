//! The engine of Pocket Dimensional 1000, ported from `core/hunt.c` of github.com/juliendorra/pocket-dimensional-1000 (commit 409d040,
//! 2026-12-24, built with `PD_ZONE` as the game is): the same integer arithmetic (C's `int` is `i32` here, with the same truncating `/` and
//! `%`; C's `unsigned` is `u32`, wrapping), the same order of random draws, so the same picture gives the same print. Compared with the C
//! (README, "What was checked").
//!
//! [`crate::zone`] chooses the being, this file draws those made of filaments, `anatomy.rs` their six later plans, `relief.rs` the others.
//! Not ported: the lab's tuning, the atlas's proofs, the older engine with a memory of places.
#![allow(clippy::too_many_arguments)]

use crate::relief::Room;
use crate::zone::{self, COLOR_BYTES, Material, Tint, Zone};

pub(crate) const LIFT: i32 = 30;

pub(crate) fn clamp(x: i32, a: i32, b: i32) -> i32 {
    if x < a { a } else if x > b { b } else { x }
}
pub(crate) fn magnitude(n: i32) -> i32 {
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
pub(crate) fn anchor(p: &[u8], w: i32, h: i32, x: i32, y: i32, radius: i32) -> Edge {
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
pub(crate) struct Pt {
    pub x: i32,
    pub y: i32,
}
#[derive(Clone, Copy, Default, Debug)]
pub(crate) struct Arc {
    pub a: Pt,
    pub b: Pt,
    pub c: Pt,
    pub d: Pt,
    pub width: i32,
    pub opacity: i32,
}

const ARCS: usize = 144;
const ROWS: i32 = 8;

pub(crate) struct Field {
    pub w: i32,
    pub h: i32,
    pub s: i32,
    pub ax: i32,
    pub ay: i32,
    pub bx: i32,
    pub by: i32,
    pub band: i32,
    pub n: usize,
    pub links: i32,
    pub phase: i32,
    pub flow: i32,
    pub state: u32,
    pub origin: Pt,
    pub arc: [Arc; ARCS],
}

pub(crate) fn mix32(mut n: u32) -> u32 {
    n ^= n >> 16;
    n = n.wrapping_mul(0x7feb352d);
    n ^= n >> 15;
    n = n.wrapping_mul(0x846ca68b);
    n ^ (n >> 16)
}
pub(crate) fn plus(a: Pt, b: Pt) -> Pt {
    Pt { x: a.x + b.x, y: a.y + b.y }
}
pub(crate) fn lerp(a: Pt, b: Pt, t: i32) -> Pt {
    Pt { x: a.x + (b.x - a.x) * t / 256, y: a.y + (b.y - a.y) * t / 256 }
}
pub(crate) fn cubic(a: &Arc, t: i32) -> Pt {
    let q = lerp(a.b, a.c, t);
    lerp(lerp(lerp(a.a, a.b, t), q, t), lerp(q, lerp(a.c, a.d, t), t), t)
}

pub(crate) fn service(poll: Option<fn()>) {
    if let Some(f) = poll {
        f();
    }
}

/// The engine: one printer job at a time (hunt.c keeps a single static `Field`), and the being it drew last.
pub struct Engine {
    pub(crate) field: Field,
    shadow: [u8; ROWS as usize * 640],
    glint: [u8; ROWS as usize * 640],
    shape: Zone,
    /// -2 to 2: how large this species is among those of its plan.
    pub(crate) growth: i32,
    last_form: i32,
    pub(crate) last_species: i32,
    pub(crate) room: Room,
    cells: [u8; 80 * 60],
    pub(crate) service: Option<fn()>,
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
            shape: Zone { form: 0, variant: 0, t: [0; 4] },
            growth: 0,
            last_form: 0,
            last_species: 0,
            room: Room::new(),
            cells: [0; 80 * 60],
            service: None,
        }
    }

    /// What hunt.c calls `pd_service()` (with PD_COOPERATIVE) during long work: the scene's measure and every few rows of development.
    pub fn set_service(&mut self, service: fn()) {
        self.service = Some(service);
    }

    /// The plan of the last being, 1 to 12.
    pub fn morphology(&self) -> i32 {
        self.last_form
    }
    /// The species of the last being, 1 to 237; 0 if there was none.
    pub fn species(&self) -> i32 {
        self.last_species
    }

    /// One of the scene's four proportions, as -amplitude to amplitude.
    pub(crate) fn trait_(&self, i: usize, amplitude: i32) -> i32 {
        self.shape.t[i] * amplitude / 128
    }

    // --------------------------------------------------------------------------------------------- the random generator
    pub(crate) fn rnd(&mut self, n: i32) -> i32 {
        self.field.state = self.field.state.wrapping_mul(1664525).wrapping_add(1013904223);
        ((self.field.state >> 8) % (n as u32)) as i32
    }
    fn vary(&mut self, n: i32) -> i32 {
        self.rnd(2 * n + 1) - n
    }

    // --------------------------------------------------------------------------------------------- geometry
    pub(crate) fn delta(&self, x: i32, y: i32) -> Pt {
        let f = &self.field;
        Pt { x: (x * f.ax + y * f.bx) / 16, y: (x * f.ay + y * f.by) / 16 }
    }
    pub(crate) fn local(&self, x: i32, y: i32) -> Pt {
        plus(self.field.origin, self.delta(x, y))
    }
    pub(crate) fn pin(&mut self, src: &[u8], x: i32, y: i32, r: i32) -> Pt {
        let q = self.local(x, y);
        let f = &self.field;
        let s = f.s;
        let cx = clamp(q.x / 16, 9 * s, f.w - 9 * s);
        let pad = 6 * s;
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
    pub(crate) fn thread(&mut self, a: Pt, b: Pt, c: Pt, d: Pt, width: i32, opacity: i32) {
        if self.field.n >= ARCS {
            return;
        }
        let bend = (100 + self.trait_(2, 27) + self.growth * 14) * 256 / 100;
        let b = lerp(lerp(a, d, 85), b, bend);
        let c = lerp(lerp(a, d, 171), c, bend);
        let s = self.field.s;
        let n = self.field.n;
        self.field.arc[n] = Arc { a, b, c, d, width: (width + 1) * s, opacity };
        self.field.n += 1;
    }
    pub(crate) fn ribbon(&mut self, a: Pt, b: Pt, c: Pt, d: Pt, count: i32, fan: i32, twist: i32) {
        let n = clamp(count, 1, 25);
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
    pub(crate) fn many(&self, n: i32) -> i32 {
        clamp((n * (100 + self.growth * 15) + 50) / 100, 2, 32)
    }

    /// Comb of sweeping streamers emerging from a translucent, ribbed bell.
    fn mantle(&mut self, src: &[u8]) {
        let r = 39 + self.rnd(21) + self.trait_(3, 10);
        let top = 64 + self.rnd(32) + self.trait_(0, 14);
        let drift = self.vary(42) + self.trait_(1, 28);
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
        let sweep = 33 + self.rnd(33) + self.trait_(2, 16);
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
        let amp = 60 + self.rnd(61) + self.trait_(0, 25);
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
        let trunk = Arc { a: start, b: self.local(-36, 70 + self.trait_(3, 26)), c: self.local(-27 + self.trait_(1, 23), -58), d: tip, width: 0, opacity: 0 };
        self.ribbon(trunk.a, trunk.b, trunk.c, trunk.d, 8, 18, -57);
        let n = 6 + self.field.band + self.rnd(3) + self.growth;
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
        let mut r = 54 + self.rnd(23) + self.trait_(1, 11);
        let fall = 74 + self.rnd(14) + self.trait_(0, 6);
        let a = self.pin(src, -106, -46, 17);
        let mut d = self.pin(src, 0, -r, 15);
        let (b, c) = (self.local(-79, 73), self.local(-102, -r - 25));
        self.ribbon(a, b, c, d, 9, 35, 62);
        static VX: [i32; 4] = [0, 1, 0, -1];
        static VY: [i32; 4] = [-1, 0, 1, 0];
        for i in 0..10 + self.growth * 2 {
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
        let bow = 57 + self.rnd(47) + self.trait_(1, 23);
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
        let k = f.flow * env / 256 * f.s;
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
        let pad = 6 * f.s * 16;
        Pt { x: self.soft_edge(a.x, border, f.w * 16 - border), y: self.soft_edge(a.y, pad, f.h * 16 - pad) }
    }
    fn draw_arc(&mut self, a: Arc, y0: i32) {
        let lo = y0 * 16 - 96;
        let hi = (y0 + ROWS) * 16 + 96;
        let (s, flow, h) = (self.field.s, self.field.flow, self.field.h);
        let slack = s * flow * 100 / 22;
        let pad = 6 * s * 16;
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
    /// `lift`: how much paler the photograph gets, in percent.
    pub(crate) fn develop(&mut self, p: &mut [u8], lift: i32) {
        let w = self.field.w;
        let wu = w as usize;
        let mut line = [0u8; 640];
        let mut paper = [0u8; 256];
        let mut spread = [0u8; 640];
        for (i, v) in paper.iter_mut().enumerate() {
            let i = i as i32;
            *v = (i + (255 - i) * lift / 100) as u8;
        }
        let mut y = 0;
        while y < self.field.h {
            service(self.service);
            let (s, h) = (self.field.s, self.field.h);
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
                    let offset = (left - right + pressure * dir / 128) * 100 * s / 3900;
                    let reference = clamp(i + offset, 0, w - 1);
                    let depth = clamp(pressure * s * 100 / 4550, 0, h - 1 - y - j);
                    let shade = if depth != 0 { p[row + (reference + depth * w) as usize] as i32 } else { line[reference as usize] as i32 };
                    let mut v = paper[shade as usize] as i32;
                    let a = clamp(mask[iu] as i32 + pressure * 3 / 4, 0, 255);
                    let light = clamp(shine[iu] as i32 + left / 8, 0, 255);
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

    // --------------------------------------------------------------------------------------------- render
    /// Develops `p` (Y8, 320 x 240 for s = 1, 640 x 480 for s = 2) around (x, row) in LCD pixels. `forced`: a species in place of the scene's
    /// own, 0 for that one.
    fn render(&mut self, p: &mut [u8], s: i32, x: i32, row: i32, band: i32, tint: Tint, forced: i32) -> u32 {
        self.last_form = 0;
        self.last_species = 0;
        if !(1..=3).contains(&band) || (s != 1 && s != 2) {
            return 0;
        }
        let (w, h) = (320 * s, 240 * s);
        let (x, row) = (clamp(x, 33, 286), clamp(row, 33, 206));
        let c = anchor(p, w, h, x * s, row * s, 34 * s);
        if c.strength == 0 {
            return 0;
        }
        self.shape = zone::seed(p, s, x, row, tint, &mut self.cells, self.service);
        if forced != 0 {
            self.shape.form = (1..12).find(|&form| forced <= zone::base_id(form + 1)).unwrap_or(12);
            self.shape.variant = forced - zone::base_id(self.shape.form) - 1;
        }
        let form = self.shape.form;
        self.last_form = form;
        self.last_species = zone::base_id(form) + self.shape.variant + 1;
        self.growth = self.shape.variant % 5 - 2;
        let material = zone::material(self.last_species);
        if material != Material::Filaments {
            return self.relief(p, s, c, material == Material::Hybrid);
        }
        // the same draws for a whole plan: a small change of the scene must not change the whole anatomy
        let key = mix32(7331 * form as u32);
        let state = mix32(key.wrapping_add(form as u32 * 733));
        let (phase, flow) = ((key % 256) as i32 + self.trait_(3, 62), (state % 45) as i32 + 28 + self.trait_(0, 15));
        let f = &mut self.field;
        (f.w, f.h, f.s, f.n, f.links, f.band) = (w, h, s, 0, 0, 2);
        (f.state, f.phase, f.flow) = (state, phase, flow);
        // Rotate around the detected edge. Steer inward near a frame boundary.
        f.origin = Pt { x: clamp(c.x, 76 * s, 244 * s) * 16, y: clamp(c.y, 72 * s, 168 * s) * 16 };
        static SN: [i32; 16] = [0, 98, 181, 237, 256, 237, 181, 98, 0, -98, -181, -237, -256, -237, -181, -98];
        let mut angle = self.rnd(5) - 2;
        if self.rnd(2) != 0 {
            angle += 8;
        }
        let turn = angle * 64 + self.trait_(3, 90) + 1024;
        let (i, t) = ((turn / 64 % 16) as usize, turn % 64);
        let co = (SN[(i + 4) % 16] * (64 - t) + SN[(i + 5) % 16] * t) / 64;
        let si = (SN[i] * (64 - t) + SN[(i + 1) % 16] * t) / 64;
        let scale = (99 + self.trait_(0, 21) - self.growth * 9) * s;
        let aspect = (92 + self.trait_(1, 26) + self.growth * 13) * s;
        let shear = self.vary(49) + self.trait_(2, 42);
        let flip = if self.rnd(2) != 0 { 1 } else { -1 };
        let f = &mut self.field;
        f.ax = co * scale / 100;
        f.ay = si * scale / 110;
        f.bx = (-si + shear) * aspect * flip / 100;
        f.by = co * aspect * flip / 100;
        let src: &[u8] = p;
        match form {
            1 => self.mantle(src),
            2 => self.sails(src),
            3 => self.coil(src),
            4 => self.dendrite(src),
            5 => self.vortex(src),
            7 => self.corona(src),
            8 => self.strider(src),
            9 => self.colony(src),
            10 => self.loom(src),
            11 => self.baleen(src),
            12 => self.carapace(src),
            _ => self.plume(src),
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
        self.develop(p, LIFT);
        (self.field.links + 1) as u32
    }

    /// `encounter_color`: develops a 640 x 480 photograph around its middle. `colors`: 40 x 30 pairs V, U. Returns one more than the edges the
    /// being holds on to, or 0 without a being.
    pub fn encounter(&mut self, p: &mut [u8], band: i32, colors: &[u8; COLOR_BYTES]) -> u32 {
        self.render(p, 2, 160, 120, band, zone::tint(colors), 0)
    }
    /// The same without colours, at either size and around any point, and with a given species unless `forced` is 0: for comparisons.
    pub fn expose(&mut self, p: &mut [u8], s: i32, x: i32, row: i32, band: i32, forced: i32) -> u32 {
        self.render(p, s, x, row, band, Tint::default(), forced)
    }
}

impl Default for Engine {
    fn default() -> Self {
        Self::new()
    }
}

/// Shared, smooth pressure waves: an integer parabola approximating a sine, period 256.
pub(crate) fn wave(t: i32) -> i32 {
    let u = ((t as u32) & 127) as i32;
    let v = u * (128 - u) / 16;
    if (t as u32) & 128 != 0 { -v } else { v }
}

/// False colour for the display only (input is visible-light luma). 0xRRGGBB.
pub const fn palette(value: u32) -> u32 {
    const RGB: [[u32; 3]; 9] = [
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
    let mut k = 0;
    while k < 3 {
        let ch = RGB[i][k] * (32 - f) + RGB[i + 1][k] * f;
        color = (color << 8) | (ch >> 5);
        k += 1;
    }
    color
}
