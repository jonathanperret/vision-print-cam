//! Finding the eyes (`web/tracker.h`): Pico's decision trees find the face, others the pupils in
//! it. Pictures are 320 x 240, a byte of brightness a pixel.
use crate::Poll;

pub const WIDTH: usize = 320;
pub const HEIGHT: usize = 240;
pub type Picture = [u8; WIDTH * HEIGHT];

/// Pico's face cascade, version 6 (Nenad Markus, MIT licence): a head of 24 bytes, then 468 trees.
static FACES: &[u8; 24 + 468 * TREE] = include_bytes!("../models/facefinder");
/// A tree: nodes 1 to 63 (two points, down and right of the middle, in 256ths of the face's size)
/// from byte 0, what each compares the difference with from byte 253, 64 leaves of 2 bytes from
/// byte 316, the threshold in the last 4.
const TREE: usize = 448;
/// The pupils' trees (Nenad Markus and Endre Simo's Pigo, MIT licence), 5 stages of 20: 1023 nodes
/// of 4 bytes, then 1024 leaves of 2 (down, right), each the signed square root of the
/// displacement.
static PUPILS: &[u8; 100 * PUPIL_TREE] = include_bytes!("../models/pupils.bin");
const PUPIL_TREE: usize = 1023 * 4 + 1024 * 2;

/// A face: its middle, its size, how sure.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Face {
    pub x: i32,
    pub y: i32,
    pub size: i32,
    pub score: i32,
}
/// A pair of eyes, the left one of the picture first. `confidence` 0: none.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Eyes {
    pub lx: i32,
    pub ly: i32,
    pub rx: i32,
    pub ry: i32,
    pub confidence: i32,
}

/// The least score of a face.
const SURE: i32 = 8200;

fn get(g: &Picture, x: i32, y: i32) -> i32 {
    g[(y.clamp(0, HEIGHT as i32 - 1) * WIDTH as i32 + x.clamp(0, WIDTH as i32 - 1)) as usize] as i32
}

/// The trees' coordinates, a signed byte each, at one size of face: worked out once a size, since
/// the CPU takes 16 cycles for a multiplication.
struct Scaled {
    size: i32,
    pixels: [i32; 256],
    /// The same, in rows of the picture.
    rows: [i32; 256],
}
impl Scaled {
    fn new(size: i32) -> Scaled {
        let pixels = core::array::from_fn(|n| (n as u8 as i8 as i32 * size) >> 8);
        Scaled {
            size,
            pixels,
            rows: pixels.map(|n| n * WIDTH as i32),
        }
    }
}

/// How much the square of `scaled.size` pixels around (cx, cy) is a face; 0: not at all.
fn score(g: &Picture, cx: i32, cy: i32, scaled: &Scaled) -> i32 {
    let half = scaled.size / 2;
    let (width, height) = (WIDTH as i32, HEIGHT as i32);
    let edge = cx < half || cy < half || cx > width - half || cy > height - half;
    let base = cy * width + cx;
    let (mut sum, mut threshold) = (0, 0);
    for tree in FACES[24..].as_chunks::<TREE>().0 {
        let mut index = 1;
        for _ in 0..6 {
            let at = 4 * (index - 1);
            let point = |n: usize| {
                let (y, x) = (tree[at + n] as usize, tree[at + n + 1] as usize);
                if edge {
                    get(g, cx + scaled.pixels[x], cy + scaled.pixels[y])
                } else {
                    g[(base + scaled.rows[y] + scaled.pixels[x]) as usize] as i32
                }
            };
            let difference = point(0) - point(2);
            index = 2 * index + (difference <= tree[252 + index] as i8 as i32) as usize;
        }
        let leaf = 316 + 2 * (index - 64);
        sum += i16::from_le_bytes([tree[leaf], tree[leaf + 1]]) as i32;
        threshold = i32::from_le_bytes([tree[444], tree[445], tree[446], tree[447]]);
        if sum <= threshold {
            return 0;
        }
    }
    sum - threshold
}

/// The best face, at seven sizes over the middle of the picture, or, with a face before, near it
/// only.
fn search(g: &Picture, before: Face, poll: Poll) -> Face {
    let mut best = Face::default();
    let known = before.size != 0;
    for size in [248, 210, 178, 150, 126, 104, 86] {
        let step = size / 10;
        if known && (before.size - size).abs() > before.size / 4 {
            continue;
        }
        let (x0, y0, reach_x, reach_y) = if known {
            (before.x, before.y, size / 6, size / 6)
        } else {
            (
                160,
                124,
                (180 - size / 2).clamp(0, 85),
                (156 - size / 2).clamp(0, 65),
            )
        };
        let scaled = Scaled::new(size);
        let mut y = y0 - reach_y / step * step;
        while y <= y0 + reach_y {
            let mut x = x0 - reach_x / step * step;
            while (42..=198).contains(&y) && x <= x0 + reach_x {
                if (50..=270).contains(&x) {
                    let score = score(g, x, y, &scaled);
                    if score > best.score {
                        best = Face { x, y, size, score };
                    }
                }
                x += step;
            }
            y += step;
        }
        poll();
    }
    best
}

/// A leaf back from its square root.
fn square(x: u8) -> i32 {
    let x = x as i8 as i32;
    x * x.abs()
}

/// The pupil near (x, y), in a neighbourhood of `size` pixels that narrows at each stage.
fn pupil(g: &Picture, (x, y): (i32, i32), mut size: i32) -> (i32, i32) {
    let (mut u, mut v) = (x * 256, y * 256);
    for stage in PUPILS.as_chunks::<{ 20 * PUPIL_TREE }>().0 {
        let (mut du, mut dv) = (0, 0);
        for tree in stage.as_chunks::<PUPIL_TREE>().0 {
            let mut node = 0;
            for _ in 0..10 {
                let p = [0, 1, 2, 3].map(|n| tree[4 * node + n] as i8 as i32 * size);
                let a = get(g, (u + p[1]) >> 8, (v + p[0]) >> 8);
                let b = get(g, (u + p[3]) >> 8, (v + p[2]) >> 8);
                node = 2 * node + 1 + (a > b) as usize;
            }
            let leaf = 4092 + 2 * (node - 1023);
            dv += square(tree[leaf]);
            du += square(tree[leaf + 1]);
        }
        u += du * size / 128;
        v += dv * size / 128;
        size = (4 * size + 2) / 5;
    }
    ((u + 128) >> 8, (v + 128) >> 8)
}

/// Both pupils of a face, each the median of the first `samples` (5 or 9) of nine starts.
fn localize(g: &Picture, face: Face, samples: usize, poll: Poll) -> Eyes {
    const STARTS: [(i32, i32); 9] = [
        (0, 0),
        (1, 0),
        (-1, 0),
        (0, 1),
        (0, -1),
        (1, 1),
        (-1, 1),
        (1, -1),
        (-1, -1),
    ];
    let [left, right] = [-1, 1].map(|side| {
        let (mut xs, mut ys) = ([0; 9], [0; 9]);
        for (n, (dx, dy)) in STARTS.into_iter().take(samples).enumerate() {
            let start = (
                face.x + side * face.size * 18 / 100 + dx * face.size / 24,
                face.y - face.size * 14 / 100 + dy * face.size / 24,
            );
            (xs[n], ys[n]) = pupil(g, start, face.size * 35 / 100);
        }
        poll();
        let median = |values: &mut [i32]| {
            values.sort_unstable();
            values[values.len() / 2]
        };
        (median(&mut xs[..samples]), median(&mut ys[..samples]))
    });
    Eyes {
        lx: left.0,
        ly: left.1,
        rx: right.0,
        ry: right.1,
        confidence: face.score,
    }
}

/// Whether eyes are where a face has them.
fn plausible(e: &Eyes, f: &Face) -> bool {
    let apart = e.rx - e.lx;
    let up = f.y - (e.ly + e.ry) / 2;
    f.score >= SURE
        && (30..=126).contains(&apart)
        && (f.size * 25..=f.size * 52).contains(&(apart * 100))
        && 2 * (e.ry - e.ly).abs() <= apart
        && e.lx >= 8
        && e.rx <= 311
        && [e.ly, e.ry].iter().all(|y| (18..=196).contains(y))
        && up >= 0
        && up * 100 <= f.size * 24
        && (f.x - (e.lx + e.rx) / 2).abs() * 100 <= f.size * 13
}

fn detect(g: &Picture, face: &mut Face, samples: usize, poll: Poll) -> Eyes {
    let before = *face;
    *face = search(g, before, poll);
    if face.score < SURE && before.size != 0 {
        *face = search(g, Face::default(), poll);
    }
    if face.score < SURE {
        return Eyes::default();
    }
    let eyes = localize(g, *face, samples, poll);
    if plausible(&eyes, face) {
        eyes
    } else {
        Eyes::default()
    }
}

/// The eyes in a still picture; `confidence` 0 if there are none.
pub fn find(g: &Picture, poll: Poll) -> Eyes {
    detect(g, &mut Face::default(), 9, poll)
}

/// The eyes followed from one live picture to the next.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Track {
    pub face: Face,
    pub eyes: Eyes,
    pub hits: u32,
}
impl Track {
    /// Whether two pictures in a row agreed.
    pub fn ready(&self) -> bool {
        self.hits == 2
    }
    pub fn follow(&mut self, g: &Picture, poll: Poll) {
        let old = self.eyes;
        let new = detect(g, &mut self.face, 5, poll);
        if new.confidence == 0 {
            *self = Track::default();
            return;
        }
        let moved = (old.lx - new.lx).abs()
            + (old.ly - new.ly).abs()
            + (old.rx - new.rx).abs()
            + (old.ry - new.ry).abs();
        if self.hits != 0 && moved <= new.rx - new.lx {
            let mean = |a: i32, b: i32| (a + b + 1) / 2;
            self.eyes = Eyes {
                lx: mean(old.lx, new.lx),
                ly: mean(old.ly, new.ly),
                rx: mean(old.rx, new.rx),
                ry: mean(old.ry, new.ry),
                confidence: new.confidence,
            };
            self.hits = 2;
        } else {
            (self.eyes, self.hits) = (new, 1);
        }
    }
}
