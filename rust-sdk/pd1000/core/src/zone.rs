//! Which being lives in a picture: ported from `core/zone_features.h`, `zone_axes.h`, `chroma.h`, `zone.h` and `catalogue.h`. The brightness,
//! texture and colours of the whole scene, those near the reticle counting more, choose one of 12 plans, one of its 19 or 20 species,
//! and four proportions that move with the scene. No place is remembered: the same view gives the same being by itself.
use crate::hunt::{clamp, magnitude, service};

const FEATURES: usize = 20;
static CENTRE: [i32; FEATURES] = [114, 36, 5, 5, 51, 38, 109, -17, -2, 130, 49, 134, -18, -2, 129, 60, 152, -18, -4, 130];
static AXES: [[i32; FEATURES]; 4] = [
    [0, 45, 4, -13, 0, 38, 22, 7, -20, 6, 4, 15, 6, 0, 12, 1, 14, 3, 15, 6],
    [57, 51, 12, 20, -11, -19, -21, 8, -4, -32, 15, -13, 10, -4, 3, 46, -2, 17, 2, 28],
    [-29, -29, -11, 5, 2, -1, -10, 42, 36, 54, -12, -15, 20, 11, 29, 15, -6, -3, -44, 13],
    [-15, 57, -7, -46, 0, -8, -30, -13, -46, 21, 45, -25, -6, -65, 4, 83, -13, -17, -15, -7],
];
const W: usize = 80;
const H: usize = 60;

/// The colours handed to [`crate::hunt::Engine::encounter`]: 40 x 30 pairs V, U, 128 being neutral.
pub const COLOR_BYTES: usize = 40 * 30 * 2;

#[derive(Clone, Copy, Default)]
pub(crate) struct Tint {
    v: i32,
    u: i32,
}
#[derive(Clone, Copy, Default)]
pub(crate) struct Zone {
    /// The plan, 1 to 12.
    pub form: i32,
    /// The species within the plan, from 0.
    pub variant: i32,
    /// The proportions, -128 to 128.
    pub t: [i32; 4],
}

/// `zone_features`. One cell for 4 x 4 pixels of the viewfinder; `g` is room for the cells.
fn features(p: &[u8], s: i32, cx: i32, cy: i32, g: &mut [u8; W * H], poll: Option<fn()>) -> [i32; FEATURES] {
    let su = s as usize;
    let stride = 320 * su;
    let mut lum = 0i32;
    for y in 0..H {
        for x in 0..W {
            let q = (y * stride + x) * 4 * su;
            let mut sum = 0i32;
            for j in 0..4 {
                for i in 0..4 {
                    let r = q + (j * stride + i) * su;
                    sum += if s == 1 { p[r] as i32 } else { (p[r] as i32 + p[r + 1] as i32 + p[r + 640] as i32 + p[r + 641] as i32 + 2) / 4 };
                }
            }
            let v = (sum + 8) / 16;
            g[y * W + x] = v as u8;
            lum += v;
        }
        if y & 15 == 0 {
            service(poll);
        }
    }
    let mean = lum / (W * H) as i32;
    let (mut total, mut mad, mut light, mut dark, mut high, mut low, mut top, mut bottom) = (0i32, 0i32, 0i32, 0i32, 0i32, 0i32, 0i32, 0i32);
    let (mut variance, mut edges, mut balance, mut bias, mut corner) = ([0i32; 3], [0i32; 3], [0i32; 3], [0i32; 3], [0i32; 3]);
    for y in 1..H - 1 {
        for x in 1..W - 1 {
            let dx = magnitude(x as i32 * 4 + 2 - cx);
            let dy = magnitude(y as i32 * 4 + 2 - cy);
            let weight = 1 + clamp(5 - (dx + dy) / 28, 0, 5);
            let at = y * W + x;
            let q = g[at] as i32;
            let value = q - mean;
            total += weight;
            mad += weight * magnitude(value);
            light += if value > 12 { weight } else { 0 };
            dark += if value < -12 { weight } else { 0 };
            high += if q > 210 { weight } else { 0 };
            low += if q < 45 { weight } else { 0 };
            *(if y < H / 2 { &mut top } else { &mut bottom }) += q;
            for i in 0..3 {
                let r = 1usize << i;
                if x < r || x >= W - r || y < r || y >= H - r {
                    continue;
                }
                let a = g[at + r] as i32 - g[at - r] as i32;
                let b = g[at + r * W] as i32 - g[at - r * W] as i32;
                let (u, v) = (magnitude(a), magnitude(b));
                let strength = u + v;
                variance[i] += weight * strength;
                edges[i] += if strength >= 30 { weight } else { 0 };
                balance[i] += weight * (u - v);
                bias[i] += weight * (magnitude(a + b) - magnitude(a - b));
                corner[i] += weight * if u < v { u } else { v };
            }
        }
    }
    let mut out = [0; FEATURES];
    out[0] = mean;
    out[1] = mad / total;
    out[2] = (light - dark) * 256 / total;
    out[3] = (top - bottom) / ((W as i32 - 2) * (H as i32 / 2 - 1));
    out[4] = (high + low) * 256 / total;
    for i in 0..3 {
        let k = 5 + i * 5;
        let den = variance[i] + total;
        out[k] = variance[i] / total;
        out[k + 1] = edges[i] * 256 / total;
        out[k + 2] = balance[i] * 256 / den;
        out[k + 3] = bias[i] * 128 / den;
        out[k + 4] = corner[i] * 512 / den;
    }
    out
}

/// `palette_tint`: the scene's colour, where one seen often near the reticle and seldom elsewhere counts more.
pub(crate) fn tint(grid: &[u8; COLOR_BYTES]) -> Tint {
    static DIR: [[i32; 2]; 12] =
        [[16, 0], [14, 8], [8, 14], [0, 16], [-8, 14], [-14, 8], [-16, 0], [-14, -8], [-8, -14], [0, -16], [8, -14], [14, -8]];
    let (mut count, mut local, mut sx, mut sy) = ([0i32; 12], [0i32; 12], [0i32; 12], [0i32; 12]);
    let (mut total, mut v, mut u) = (0, 0, 0);
    for y in 0..30 {
        for x in 0..40 {
            let dx = magnitude(2 * x - 39);
            let dy = magnitude(2 * y - 29);
            let w = 1 + clamp(6 - (dx + dy) / 4, 0, 6);
            total += w;
            let k = 2 * (y * 40 + x) as usize;
            let (a, b) = (grid[k] as i32 - 128, grid[k + 1] as i32 - 128);
            let (mut best, mut bin) = (0, 0);
            for (i, d) in DIR.iter().enumerate() {
                let dot = a * d[0] + b * d[1];
                if dot > best {
                    bin = i;
                    best = dot;
                }
            }
            if best < 16 * 8 {
                continue;
            }
            let gain = clamp((best - 128) / 8, 0, 24);
            let a = clamp(a, -56, 56) * gain / 24;
            let b = clamp(b, -56, 56) * gain / 24;
            v += w * a;
            u += w * b;
            count[bin] += 1;
            if dx < 12 && dy < 12 {
                local[bin] += 1;
                sx[bin] += a;
                sy[bin] += b;
            }
        }
    }
    let (mut av, mut au, mut weights) = (0, 0, 0);
    for i in 0..12 {
        if local[i] < 5 {
            continue;
        }
        let w = clamp(400 / (count[i] + 24), 1, 10);
        av += w * sx[i];
        au += w * sy[i];
        weights += w * local[i];
    }
    Tint { v: v * 4 / total + av * 2 / (weights + 160), u: u * 4 / total + au * 2 / (weights + 160) }
}

/// `zone_seed`, around (x, y) of the viewfinder.
pub(crate) fn seed(p: &[u8], s: i32, x: i32, y: i32, tint: Tint, room: &mut [u8; W * H], poll: Option<fn()>) -> Zone {
    let f = features(p, s, x, y, room, poll);
    let mut z = Zone::default();
    let mut a = [0; 4];
    let adjust = [tint.v, tint.u, tint.u - tint.v, tint.u + tint.v];
    for i in 0..4 {
        let mut sum = 0;
        for j in 0..FEATURES {
            sum += AXES[i][j] * (f[j] - CENTRE[j]);
        }
        a[i] = sum / 64 + adjust[i];
        z.t[i] = clamp(a[i], -128, 128);
    }
    // six sectors of the two steadiest coordinates, then some of them in two
    static DIR: [[i32; 2]; 6] = [[241, 88], [44, 252], [-196, 165], [-241, -88], [-44, -252], [196, -165]];
    let mut best = 0;
    for (i, d) in DIR.iter().enumerate() {
        let score = a[0] * d[0] + a[1] * d[1];
        if i == 0 || score > best {
            best = score;
            z.form = i as i32 + 1;
        }
    }
    match z.form {
        1 if f[7] <= -4 => z.form = 7,
        2 if z.t[2] <= 16 => z.form = 8,
        3 if tint.u <= 24 => z.form = 9,
        5 if z.t[3] <= -16 => z.form = 10,
        6 if tint.v > 52 => z.form = 12,
        6 if tint.v > 12 => z.form = 11,
        _ => {}
    }
    static CUT: [[i32; 7]; 12] = [
        [417, 463, 498, 534, 136, 182, 231],
        [493, 518, 543, 602, 200, 263, 315],
        [442, 490, 517, 558, 235, 273, 348],
        [280, 360, 411, 473, 150, 211, 256],
        [164, 278, 338, 387, 112, 167, 234],
        [346, 391, 418, 453, 86, 154, 226],
        [409, 452, 483, 507, 186, 238, 261],
        [438, 483, 525, 570, 174, 216, 282],
        [442, 490, 532, 594, 118, 181, 232],
        [318, 353, 376, 442, -41, 84, 129],
        [336, 376, 405, 433, 97, 160, 209],
        [282, 340, 393, 453, 83, 135, 182],
    ];
    let c = &CUT[z.form as usize - 1];
    let a1 = f[0] * 4 + tint.v + z.t[2];
    let a2 = f[1] * 5 + tint.u + z.t[3];
    z.variant = c[..4].iter().filter(|&&c| a1 > c).count() as i32 + 5 * c[4..].iter().filter(|&&c| a2 > c).count() as i32;
    if z.form >= 10 && z.variant == 19 {
        z.variant = 18;
    }
    z
}

/// The number before a plan's first species: nine plans of 20, then three of 19.
pub(crate) fn base_id(plan: i32) -> i32 {
    (plan - 1) * 20 - if plan > 10 { plan - 10 } else { 0 }
}
/// How a species is drawn.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Material {
    Relief,
    Filaments,
    /// Relief, with fans of filaments.
    Hybrid,
}
/// `material`, for a species 1 to 237.
pub(crate) fn material(id: i32) -> Material {
    static VARIANTS: [[u8; 4]; 12] = [
        [7, 0, 11, 17],
        [12, 3, 9, 16],
        [2, 1, 13, 19],
        [8, 0, 6, 14],
        [13, 3, 10, 17],
        [6, 1, 12, 16],
        [17, 4, 8, 12],
        [3, 0, 8, 16],
        [11, 3, 7, 18],
        [7, 2, 10, 14],
        [12, 0, 6, 17],
        [2, 5, 11, 15],
    ];
    let plan = if id <= 180 { (id - 1) / 20 } else { 9 + (id - 181) / 19 };
    let v = (id - 1 - base_id(plan + 1)) as u8;
    let map = &VARIANTS[plan as usize];
    if v == map[0] {
        Material::Filaments
    } else if map[1..].contains(&v) {
        Material::Hybrid
    } else {
        Material::Relief
    }
}

/// The photograph's colours, a V,U pair for each of 40 x 30 tiles, from the V,U plane that follows its 640 x 480 luma.
pub fn sample(vu: &[u8], colors: &mut [u8; COLOR_BYTES]) {
    for (n, out) in colors.iter_mut().enumerate() {
        let (x, y) = (n / 2 % 40, n / 80);
        let p = (y * 8 + 2) * 640 + 16 * x + 4 + n % 2;
        let sum: i32 = [0, 6, 1920, 1926].iter().map(|d| vu[p + d] as i32 - 128).sum();
        *out = (128 + sum / 4) as u8;
    }
}
