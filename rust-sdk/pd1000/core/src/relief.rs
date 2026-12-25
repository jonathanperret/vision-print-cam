//! The bodies in relief, ported from `core/relief.h` and `core/fusion.h`: a species' skeleton is laid on the picture, its joints and tips
//! drawn to the edges found there; its paths, swept with their thickness, make a map of depth through which the photograph is seen bent, each
//! stroke split into fine strands. As the game draws it: the other materials and levels of its atlas are not here.
use crate::hunt::{Edge, Engine, LIFT, Pt, anchor, clamp, lerp, magnitude, mix32, plus, service, wave};
use crate::species::{NODES, OFFSETS};

const HISTORY: usize = 17;
/// What a body in relief needs besides the picture.
pub(crate) struct Room {
    /// How near each point of the body is, 0 where there is none; 640 x 480 at most.
    depth: [u8; 640 * 480],
    /// The last rows of the picture as they were: what is behind is never read already bent.
    history: [[u8; 640]; HISTORY],
}
impl Room {
    pub const fn new() -> Self {
        Room { depth: [0; 640 * 480], history: [[0; 640]; HISTORY] }
    }

    fn swell(&mut self, w: i32, h: i32, x: i32, y: i32, r: i32) {
        let q = 65535 / (r * r);
        let (left, end) = (clamp(x - r, 0, w), clamp(x + r, 0, w));
        for j in clamp(y - r, 0, h)..(y + r).min(h) {
            let top = r * r - (j - y) * (j - y);
            // (top - (i - x)^2) * q, from one pixel to the next without a multiplication
            let mut v = (top - (left - x) * (left - x)) * q;
            let mut step = -(2 * (left - x) + 1) * q;
            for p in self.depth[(j * w + left) as usize..(j * w + end) as usize].iter_mut() {
                if v >> 8 > *p as i32 {
                    *p = (v >> 8) as u8;
                }
                v += step;
                step -= 2 * q;
            }
        }
    }
    /// From (u, v, r) to (x, y, radius).
    #[allow(clippy::too_many_arguments)]
    fn sweep(&mut self, w: i32, h: i32, u: i32, v: i32, r: i32, x: i32, y: i32, radius: i32) {
        let step = (r.min(radius) / 2 / 3).max(1);
        let n = 1 + (magnitude(x - u) + magnitude(y - v)) / step;
        for i in 1..=n {
            self.swell(w, h, u + (x - u) * i / n, v + (y - v) * i / n, r + (radius - r) * i / n);
        }
    }

    /// `immerse`, at the game's level 1 with its strands.
    fn immerse(&mut self, p: &mut [u8], s: i32, species: i32, poll: Option<fn()>) {
        let (w, h) = (320 * s, 240 * s);
        let (wu, hu) = (w as usize, h as usize);
        let phase = species * 37;
        let mut radial = [0i32; 256];
        let mut r = 0;
        for z in (0..256).rev() {
            while r < 255 && r * r < 256 * (255 - z) {
                r += 1;
            }
            radial[z as usize] = r;
        }
        let mut paper = [0u8; 256];
        for (i, v) in paper.iter_mut().enumerate() {
            *v = (i as i32 + (255 - i as i32) * LIFT / 100) as u8;
        }
        for y in 0..hu {
            if y & 7 == 0 {
                service(poll);
            }
            let start = y * wu;
            self.history[y % HISTORY][..wu].copy_from_slice(&p[start..start + wu]);
            let line = &self.history[y % HISTORY];
            let before = &self.history[y.saturating_sub(1) % HISTORY];
            for x in 0..wu {
                let i = start + x;
                let d = |i: usize| self.depth[i] as i32;
                let z = d(i);
                let v = line[x] as i32;
                let bg = paper[line[x] as usize] as i32;
                let right = (x + 1 < wu) as usize;
                let left = (x > 0) as usize;
                let below = if y + 1 < hu { wu } else { 0 };
                let (l, r, t, b) = (d(i - left), d(i + right), d(i - if y > 0 { wu } else { 0 }), d(i + below));
                let rim = l + r + t + b;
                if z == 0 && rim == 0 {
                    p[i] = bg as u8;
                    continue;
                }
                // through the body, along the slope of its surface
                let (gx, gy) = (l - r, t - b);
                let n = magnitude(gx) + magnitude(gy) + 9;
                let (nx, ny) = (gx * 128 / n, gy * 128 / n);
                let (xi, yi) = (x as i32, y as i32);
                let flow = wave((xi + 2 * yi) / s + phase);
                let fold = wave((2 * xi - yi) / s - phase);
                let dx = (nx * 3 + flow / 3) * s / 62;
                let dy = clamp((ny * 3 - fold / 4) * s / 74, -16, 16);
                let yy = clamp(yi + dy, 0, h - 1) as usize;
                let xx = clamp(xi + dx, 0, w - 1) as usize;
                let through = if yy <= y { self.history[yy % HISTORY][xx] } else { p[yy * wu + xx] } as i32;
                let seam = magnitude(line[x + right] as i32 - line[x - left] as i32) + magnitude(p[i + below] as i32 - before[x] as i32);
                let light = -(nx + ny);
                let ridge = wave(z * 2 + flow / 3 + phase);
                let spec = clamp(light - 30, 0, 96);
                let pigment = (through * 4 + v * 2) / 6;
                let mut ink = pigment + light * 3 / 4 + spec * spec / 105 + ridge * 2 / 14 - 12;
                let mut cover = clamp(195 - 19 + fold / 12 - seam / 3, 30, 242);
                if z != 0 {
                    // three strands along the stroke, the photograph between them
                    let radius = radial[z as usize];
                    let breath = wave((xi - 2 * yi) / s + phase + flow / 7);
                    let inner = 68 + flow / 6 + breath / 12;
                    let outer = 148 + breath / 6 - fold / 8;
                    let (a, c) = (magnitude(radius - inner), magnitude(radius - outer));
                    let glint = clamp(clamp(282 - a * 14, 0, 240) + clamp(255 - c * 12, 0, 220) + clamp(290 - radius * 11, 0, 248), 0, 255);
                    let shadow = clamp(275 - a * 5, 0, 208) + clamp(245 - c * 5, 0, 192) + clamp(253 - radius * 5, 0, 220);
                    let dark = through * through / 1000;
                    ink = clamp(ink, 0, 255);
                    ink += (dark - ink) * clamp(shadow, 0, 238) / 255;
                    ink += (255 - ink) * glint / 255;
                    cover = clamp(cover * 3 / 4 + glint / 2 + shadow / 3 + light / 7, 0, 247);
                }
                if z == 0 {
                    cover = cover * clamp(rim, 0, 160) / 512;
                } else if z < 45 {
                    cover = cover * (z + 20) / 65;
                }
                p[i] = clamp(bg + ((clamp(ink, 0, 255) - bg) * cover) / 256, 0, 255) as u8;
            }
        }
    }
}

/// `project_body` at level 1: the skeleton leans and bends in depth.
fn project(x: i32, y: i32, radius: i32, i: i32, k: i32, s: i32, species: i32, cx: i32, cy: i32) -> (i32, i32, i32) {
    let hand = if species % 2 != 0 { 1 } else { -1 };
    let phase = species * 29;
    let d = wave(i + 2 * k + phase) + wave(2 * i - k - phase) / 2;
    let z = clamp(d / 10 + hand * i / 3, -54, 54);
    (
        cx + (x - cx) * (256 + z / 2 - 14) / 256 + hand * s * d / 62,
        cy + (y - cy) * (256 + z / 2) / 256 + hand * s * i / 14 - s * wave(i - 2 * k + phase) / 94,
        clamp(radius * (256 + z) / 256, 2, 52),
    )
}

impl Engine {
    /// `extend_fans`: from the body's four ends to edges further out.
    fn fans(&mut self, p: &[u8], s: i32, roots: &[Pt; 4], cx: i32, cy: i32) {
        let species = self.last_species;
        let state = mix32(species as u32 * 7331);
        let (phase, flow) = ((state % 256) as i32 + self.trait_(3, 62), 29 + self.trait_(0, 12));
        let f = &mut self.field;
        (f.w, f.h, f.s, f.state) = (320 * s, 240 * s, s, state);
        (f.ax, f.by, f.ay, f.bx) = (256 * s, 256 * s, 0, 0);
        (f.n, f.links, f.phase, f.flow) = (0, 0, phase, flow);
        let (w, h) = (f.w, f.h);
        let hand = if species % 2 != 0 { 1 } else { -1 };
        for (k, a) in roots.iter().enumerate() {
            let (u, v) = (a.x - cx, a.y - cy);
            let x = clamp(a.x + (if k & 1 != 0 { -45 } else { 45 }) * s - v * hand / 3, 10 * s, 310 * s);
            let y = clamp(a.y + (if k & 2 != 0 { -40 } else { 40 }) * s + u * hand / 3, 10 * s, 230 * s);
            let mut e = anchor(p, w, h, x, y, 18 * s);
            if e.strength == 0 {
                e = anchor(p, w, h, x, y, 36 * s);
            }
            if e.strength == 0 || magnitude(e.x - a.x) + magnitude(e.y - a.y) < 24 * s {
                continue;
            }
            self.field.links += 1;
            let d = Pt { x: 16 * e.x, y: 16 * e.y };
            let a = Pt { x: 16 * a.x, y: 16 * a.y };
            let bow = hand * (24 + self.rnd(30));
            let (dx, dy) = (d.x - a.x, d.y - a.y);
            let len = magnitude(dx) + magnitude(dy);
            let normal = Pt { x: -dy * bow * s * 16 / len, y: dx * bow * s * 16 / len };
            let b = plus(lerp(a, d, 70), normal);
            let c = plus(lerp(a, d, 186), lerp(Pt::default(), normal, if k & 1 != 0 { -174 } else { 218 }));
            self.ribbon(a, b, c, d, 8, 19, if k & 1 != 0 { -118 } else { 106 });
        }
    }

    /// `relief`: the current species around `centre`. Returns the edges it holds on to, and one more.
    pub(crate) fn relief(&mut self, p: &mut [u8], s: i32, centre: Edge, hybrid: bool) -> u32 {
        let (w, h) = (320 * s, 240 * s);
        let species = self.last_species;
        let mut links = 0;
        self.room.depth[..(w * h) as usize].fill(0);
        let nodes = &NODES[OFFSETS[species as usize - 1] as usize..OFFSETS[species as usize] as usize];
        let (mut u, mut v, mut r) = (0, 0, 0);
        let cx = clamp(centre.x, 124 * s, 196 * s);
        let cy = clamp(centre.y, 98 * s, 142 * s);
        let mut roots = [Pt { x: cx, y: cy }; 4];
        let mut score = [0; 4];
        let (turn, sx, sy) = (self.trait_(3, 10), 98 + self.trait_(0, 7), 100 + self.trait_(1, 8));
        for (j, node) in nodes.iter().enumerate() {
            let (i, k, mark) = (node[0] as i32, node[1] as i32, node[2] as i32);
            let x = cx + s * (i * sx - k * turn) / 100;
            let y = cy + s * (k * sy + i * turn + self.trait_(2, 7) * (i * i / 100 - 42)) / 100;
            let radius = clamp(((mark & 63) * s + 1) / 2, 2, 52);
            let (mut x, mut y, radius) = project(x, y, radius, i, k, s, species, cx, cy);
            let start = mark & 64 != 0;
            let tip = nodes.get(j + 1).is_none_or(|n| n[2] & 64 != 0);
            if start || tip || j % 5 == 0 {
                let edge = anchor(p, w, h, x, y, (if start || tip { 7 } else { 4 }) * s);
                if edge.strength != 0 {
                    (x, y) = (edge.x, edge.y);
                    links += 1;
                }
            }
            if hybrid {
                for k in 0..4 {
                    let distance = (if k & 1 != 0 { cx - x } else { x - cx }) + (if k & 2 != 0 { cy - y } else { y - cy });
                    if distance > score[k] {
                        score[k] = distance;
                        roots[k] = Pt { x, y };
                    }
                }
            }
            if start {
                self.room.swell(w, h, x, y, radius);
            } else {
                self.room.sweep(w, h, u, v, r, x, y, radius);
            }
            (u, v, r) = (x, y, radius);
            if j % 8 == 0 {
                service(self.service);
            }
        }
        if hybrid {
            self.fans(p, s, &roots, cx, cy);
            if self.field.n != 0 {
                self.develop(p, 0);
            }
            links += self.field.links;
        }
        self.room.immerse(p, s, species, self.service);
        links as u32 + 1
    }
}
