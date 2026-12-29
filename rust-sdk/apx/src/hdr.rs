//! Three shots of one scene, two stops apart, made into one picture that shows what is bright and what is dark. Whole numbers only.
//! [`crate::camera::Camera::take_hdr`] takes the shots and calls this; the functions here touch no hardware and also build on a computer.
//!
//! The sum of the three shots grows with the light over all their range, but is flat. It is split into a base, smooth except at strong
//! edges, and the detail: the base is spread over most of the brightness, the detail strengthened. (Mixing the shots in a pyramid, as
//! exposure fusion does, left light rims along the edges of a window: `rust-sdk/bracket/README.md`.) The base is a guided filter
//! (He, Sun, Tang 2010) worked out at a quarter of the size.
//!
//! The first and last shots are moved as a whole onto the middle one, by whole pixels, up to 31. What moves by itself in the scene shows
//! two or three times.
extern crate alloc;
use alloc::{vec, vec::Vec};

pub const W: usize = 640;
pub const H: usize = 480;
const SW: usize = W / 4;
const SH: usize = H / 4;
const SMALL: usize = SW * SH;
/// The guided filter's radius in pixels of the small picture, and what it takes for an edge: a variance, of sums of 0 to 765.
const RADIUS: usize = 8;
const EDGE: u32 = 5852;
const SIDE: u32 = 2 * RADIUS as u32 + 1;
/// The least range of sums spread over the brightness.
const NARROW: i32 = 230;

pub struct Shot<'a> {
    pub luma: &'a [u8],
    /// V, U pairs, one for 2 x 2 pixels.
    pub chroma: &'a [u8],
}

/// What was done, for the program's log.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Merged {
    /// How far the first and the last shot were moved: down, right.
    pub moved: [(i32, i32); 2],
}

fn clamp(at: i32, len: usize) -> usize {
    at.clamp(0, len as i32 - 1) as usize
}

/// The brightness under which `parts` of 100 pixels are.
fn level(counts: &[u32; 256], parts: u32) -> u8 {
    let goal = counts.iter().sum::<u32>() / 100 * parts;
    let mut seen = 0;
    for (value, n) in counts.iter().enumerate() {
        seen += n;
        if seen > goal {
            return value as u8;
        }
    }
    255
}

fn histogram(luma: &[u8]) -> [u32; 256] {
    let mut counts = [0; 256];
    for &l in luma.iter().step_by(7) {
        counts[l as usize] += 1;
    }
    counts
}

/// A picture at a quarter of the size.
fn quarter(luma: &[u8]) -> Vec<u8> {
    let mut sums = vec![0u16; SMALL];
    for (y, row) in luma.chunks_exact(W).enumerate() {
        for (s, four) in sums[y / 4 * SW..][..SW].iter_mut().zip(row.chunks_exact(4)) {
            *s += four.iter().map(|&l| l as u16).sum::<u16>();
        }
    }
    sums.iter().map(|s| (s >> 4) as u8).collect()
}

/// The mean of a square of `block` pixels (1, 2 or 4).
#[inline(always)]
fn mean(plane: &[u8], width: usize, y: usize, x: usize, block: usize) -> i32 {
    if block == 1 {
        return plane[y * width + x] as i32;
    }
    let mut sum = 0;
    for row in 0..block {
        sum += plane[(y + row) * width + x..][..block].iter().map(|&l| l as i32).sum::<i32>();
    }
    sum >> if block == 2 { 2 } else { 4 }
}

/// The best of the nine moves around `from`, `step` pixels apart, for two planes cut at their brightness.
fn better(shot: (&[u8], u8), middle: (&[u8], u8), width: usize, from: (i32, i32), step: i32, block: usize, every: (usize, usize)) -> (i32, i32) {
    let height = middle.0.len() / width;
    let edge = width / 16; // more than the longest move
    let mut best = (u32::MAX, from);
    for (dy, dx) in [(0, 0), (-1, 0), (1, 0), (0, -1), (0, 1), (-1, -1), (-1, 1), (1, -1), (1, 1)] {
        let to = (from.0 + dy * step, from.1 + dx * step);
        let (mut differ, mut looked) = (0u32, 1u32);
        for y in (edge..height - edge - block).step_by(every.0) {
            for x in (edge + y % every.1..width - edge - block).step_by(every.1) {
                let q = mean(middle.0, width, y, x, block) - middle.1 as i32;
                if q.abs() <= 4 {
                    continue; // near the cut the noise decides
                }
                let p = mean(shot.0, width, (y as i32 - to.0) as usize, (x as i32 - to.1) as usize, block) - shot.1 as i32;
                if p.abs() > 4 {
                    looked += 1;
                    differ += ((p > 0) != (q > 0)) as u32;
                }
            }
        }
        let score = differ * 4096 / looked;
        if score < best.0 {
            best = (score, to);
        }
    }
    best.1
}

/// How far to move `shot` onto `middle` (`small`: the same at a quarter of the size). Both are cut at the brightness that as many of their
/// pixels are under, which marks the same places in both whatever the exposure (Ward 2003); then the move that makes most of the marks agree
/// is looked for, in steps of 16 down to 1.
fn align(shot: &[u8], middle: &[u8], small: &[u8]) -> (i32, i32) {
    let (a, b) = (histogram(shot), histogram(middle));
    let usable = |l: &u8| (16..=236).contains(l);
    let cut = [50, 40, 60, 30, 70, 20, 80, 12, 88].into_iter().map(|p| (level(&a, p), level(&b, p))).find(|(x, y)| usable(x) && usable(y));
    let Some((cut_a, cut_b)) = cut else { return (0, 0) };
    let tiny = quarter(shot);
    let mut to = (0, 0);
    for step in [4, 2, 1] {
        to = better((&tiny, cut_a), (small, cut_b), SW, to, step, step as usize, (2, 2));
    }
    to = (to.0 * 4, to.1 * 4);
    to = better((shot, cut_a), (middle, cut_b), W, to, 2, 2, (6, 5));
    better((shot, cut_a), (middle, cut_b), W, to, 1, 1, (4, 5))
}

/// Row `y` of a plane of `N`-byte pixels moved by `(down, right)`, its edge repeated.
fn moved_row<const N: usize>(plane: &[u8], width: usize, height: usize, y: usize, (down, right): (i32, i32), out: &mut [u8]) {
    let from = &plane[clamp(y as i32 - down, height) * width * N..][..width * N];
    let shift = right.unsigned_abs() as usize * N;
    let len = width * N;
    if right >= 0 {
        out[shift..len].copy_from_slice(&from[..len - shift]);
        for pixel in out[..shift].chunks_exact_mut(N) {
            pixel.copy_from_slice(&from[..N]);
        }
    } else {
        out[..len - shift].copy_from_slice(&from[shift..]);
        for pixel in out[len - shift..len].chunks_exact_mut(N) {
            pixel.copy_from_slice(&from[len - N..]);
        }
    }
}

/// The sums over squares of [`SIDE`] pixels of a small picture, its edge repeated.
fn sums<T: Copy>(from: &[T], to: &mut [u32], value: impl Fn(T) -> u32) {
    let row = |y: i32| &from[clamp(y, SH) * SW..][..SW];
    let r = RADIUS as i32;
    let mut columns = [0u32; SW];
    for y in -r..=r {
        for (c, v) in columns.iter_mut().zip(row(y)) {
            *c += value(*v);
        }
    }
    for (y, out) in to.chunks_exact_mut(SW).enumerate() {
        let y = y as i32;
        let mut sum: u32 = (-r..=r).map(|x| columns[clamp(x, SW)]).sum();
        for (x, o) in out.iter_mut().enumerate() {
            *o = sum;
            let x = x as i32;
            sum = sum + columns[clamp(x + r + 1, SW)] - columns[clamp(x - r, SW)];
        }
        for ((c, new), old) in columns.iter_mut().zip(row(y + r + 1)).zip(row(y - r)) {
            *c = *c + value(*new) - value(*old);
        }
    }
}

/// Where a line or column of the full picture falls between two of the small one: the first of the two, and eighths of the way.
fn between(at: usize, len: usize) -> (usize, i32) {
    let eighths = (at as i32 * 2 - 3).clamp(0, (len as i32 - 1) * 8);
    let first = ((eighths / 8) as usize).min(len - 2);
    (first, eighths - 8 * first as i32)
}

/// Merges the shots into the middle one. `waiting`: called now and then, for what a program must not leave waiting.
pub fn merge(luma: &mut [u8], chroma: &mut [u8], others: [Shot<'_>; 2], waiting: &mut dyn FnMut()) -> Merged {
    let tiny = quarter(luma);
    let moved = others.each_ref().map(|o| {
        waiting();
        align(o.luma, luma, &tiny)
    });
    drop(tiny);
    let [first, last] = &others;
    let (mut row_a, mut row_b) = ([0u8; W], [0u8; W]);

    // the sum of the shots, at a quarter of the size
    // (48 brightnesses at the most: 16 bits hold them. The heap has little room here)
    let mut small = vec![0u16; SMALL];
    for y in 0..H {
        moved_row::<1>(first.luma, W, H, y, moved[0], &mut row_a);
        moved_row::<1>(last.luma, W, H, y, moved[1], &mut row_b);
        let fours = luma[y * W..][..W].chunks_exact(4).zip(row_a.chunks_exact(4)).zip(row_b.chunks_exact(4));
        for (s, ((m, a), b)) in small[y / 4 * SW..][..SW].iter_mut().zip(fours) {
            *s += m.iter().chain(a).chain(b).map(|&l| l as u16).sum::<u16>();
        }
    }
    waiting();
    for s in &mut small {
        *s = (*s + 8) >> 4;
    }

    // base = slope * sum + offset, both smooth: slope near 1 at edges, near 0 elsewhere
    // (three buffers of 32 bits at a time would be 38 KB more than the heap can well spare)
    let (mut wide, mut offset) = (vec![0u32; SMALL], vec![0u32; SMALL]);
    sums(&small, &mut wide, |s| s as u32);
    sums(&small, &mut offset, |s| s as u32 * s as u32);
    waiting();
    let count = SIDE * SIDE;
    for (s, o) in wide.iter_mut().zip(offset.iter_mut()) {
        let mean = (*s * 16 + count / 2) / count; // in sixteenths
        let variance = (*o / count).saturating_sub((mean * mean) >> 8);
        *s = variance * 4096 / (variance + EDGE); // in 4096ths
        *o = (mean * (4096 - *s)) >> 8; // in 256ths
    }
    // 4096 at the most
    let mut slope: Vec<u16> = wide.iter().map(|&s| s as u16).collect();
    let mut work = wide;
    sums(&slope, &mut work, |s| s as u32);
    for (s, w) in slope.iter_mut().zip(&work) {
        *s = (w / count) as u16;
    }
    sums(&offset, &mut work, |o| o);
    for (o, w) in offset.iter_mut().zip(&work) {
        *o = w / count;
    }
    waiting();

    // the base is spread from what 2 % of the picture are under to what 2 % are over, but not a nearly even picture
    let mut counts = [0u32; 766];
    for &s in &small {
        counts[(s as usize).min(765)] += 1;
    }
    let quantile = |goal: u32| {
        let mut seen = 0;
        counts.iter().position(|n| { seen += n; seen > goal }).unwrap_or(765) as i32
    };
    // (NARROW, where the base is strengthened as much as the detail): that one is widened around its middle, so that a dim room, whose shots
    // are all short of light, does not come out darker than an ordinary photo
    let (low, high) = (quantile(SMALL as u32 / 50), quantile(SMALL as u32 * 49 / 50));
    let more = (NARROW - (high - low)).max(0);
    let low = (low - more / 2).clamp(0, 765 - NARROW);
    let high = high.max(low + NARROW);
    // for each base: the brightness given, in sixteenths. The base takes 65 % of the brightness, around the middle; but no more than the sum of
    // the shots, so that black stays black
    let mut spread = [0i32; 768];
    for (base, s) in spread.iter_mut().enumerate() {
        let part = ((base as i32 - low) * 1024 / (high - low)).clamp(-102, 1126); // in 1024ths
        *s = (2040 + (part - 512) * 2652 / 1024).min(base as i32 * 16);
    }
    // the ends are bent, not cut
    let mut bent = [0u8; 1024];
    for (at, b) in bent.iter_mut().enumerate() {
        let v = at as i32 - 384;
        *b = if v > 230 { 230 + 25 * (v - 230) / (v - 230 + 25) } else if v < 20 { 20 - 20 * (20 - v) / (20 - v + 20) } else { v } as u8;
    }

    let mut across = [(0usize, 0i32); W];
    for (x, a) in across.iter_mut().enumerate() {
        *a = between(x, SW);
    }
    let (mut slopes, mut offsets) = ([0i32; SW], [0i32; SW]);
    for y in 0..H {
        if y % 32 == 0 {
            waiting();
        }
        moved_row::<1>(first.luma, W, H, y, moved[0], &mut row_a);
        moved_row::<1>(last.luma, W, H, y, moved[1], &mut row_b);
        let (top, part) = between(y, SH);
        fn row<T: Copy>(plane: &[T], top: usize, part: i32, out: &mut [i32; SW], value: impl Fn(T) -> i32) {
            let rows = plane[top * SW..][..2 * SW].split_at(SW);
            for ((o, &t), &b) in out.iter_mut().zip(rows.0).zip(rows.1) {
                *o = (value(t) * (8 - part) + value(b) * part) >> 3;
            }
        }
        row(&slope, top, part, &mut slopes, |s| s as i32);
        row(&offset, top, part, &mut offsets, |o| o as i32);
        for (x, out) in luma[y * W..][..W].iter_mut().enumerate() {
            let sum = *out as i32 + row_a[x] as i32 + row_b[x] as i32;
            let (left, part) = across[x];
            let slope = slopes[left] * 8 + (slopes[left + 1] - slopes[left]) * part; // in 32768ths
            let offset = offsets[left] * 8 + (offsets[left + 1] - offsets[left]) * part; // in 2048ths
            let base = ((slope * sum >> 4) + offset) >> 9; // in quarters
            let base = base.clamp(0, 3060);
            // 2.2 times the detail; the sum is three times a brightness
            let v = (spread[(base >> 2) as usize] + ((sum * 4 - base) * 47 >> 4) + 8) >> 4;
            *out = bent[(v + 384).clamp(0, 1023) as usize];
        }
    }

    // the colour: the mean of the shots', half as strong again
    let halves = moved.map(|(down, right)| (down / 2, right / 2));
    for y in 0..H / 2 {
        moved_row::<2>(first.chroma, W / 2, H / 2, y, halves[0], &mut row_a);
        moved_row::<2>(last.chroma, W / 2, H / 2, y, halves[1], &mut row_b);
        for ((out, a), b) in chroma[y * W..][..W].iter_mut().zip(&row_a).zip(&row_b) {
            *out = (128 + ((*out as i32 + *a as i32 + *b as i32 - 384) >> 1)).clamp(0, 255) as u8;
        }
    }
    Merged { moved }
}

#[cfg(test)]
mod tests {
    use super::*;
    extern crate std;

    /// A room with a window 22 times brighter, texture in both, seen at an exposure (of 1000) and moved.
    fn shot(exposure: u32, down: i32, right: i32) -> Vec<u8> {
        let mut seed = 1u32 + exposure;
        let mut out = Vec::new();
        for y in 0..H as i32 {
            for x in 0..W as i32 {
                let (y, x) = (y - down + 50, x - right + 50);
                let window = (430..650).contains(&x) && (130..380).contains(&y);
                let texture = 1.0 + if (x / 23 + y / 19) % 2 == 0 { 0.35 } else { -0.35 } + 0.2 * f32::sin(x as f32 / 37.0 + y as f32 / 51.0);
                seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
                let light = if window { 13.0 } else { 0.6 } * texture * exposure as f32 / 1000.0;
                out.push((255.0 * light.min(1.0).powf(1.0 / 2.2) + (seed >> 24) as f32 / 64.0 - 2.0).clamp(0.0, 255.0) as u8);
            }
        }
        out
    }
    fn mean(luma: &[u8], x: core::ops::Range<usize>, y: core::ops::Range<usize>) -> f32 {
        let n = (x.len() * y.len()) as f32;
        y.map(|y| luma[y * W..][x.clone()].iter().map(|&l| l as f32).sum::<f32>()).sum::<f32>() / n
    }

    #[test]
    fn a_window_in_a_room() {
        for given in [[(0, 0), (0, 0)], [(6, -4), (-5, 7)], [(-23, 17), (28, -30)]] {
            let (long, short) = (shot(600, given[0].0, given[0].1), shot(38, given[1].0, given[1].1));
            let (mut luma, grey) = (shot(150, 0, 0), vec![128u8; W * H / 2]);
            let mut chroma = grey.clone();
            let done = merge(&mut luma, &mut chroma, [Shot { luma: &long, chroma: &grey }, Shot { luma: &short, chroma: &grey }], &mut || ());
            assert_eq!(done.moved, given.map(|(y, x)| (-y, -x)));
            let clipped = luma.iter().filter(|&&l| l < 5 || l > 250).count();
            assert!(clipped < W * H / 100, "{clipped} pixels cut");
            assert!(chroma.iter().all(|&c| c == 128));
            // the window stays the brighter, and its texture shows
            let (window, room) = (mean(&luma, 400..580, 100..310), mean(&luma, 60..320, 60..400));
            assert!(window > room + 40.0, "{window} {room}");
            // no rim: just inside the window as bright as further in, over whole periods of the texture
            let (rim, inside) = (mean(&luma, 382..405, 100..310), mean(&luma, 428..451, 100..310));
            assert!((rim - inside).abs() < 25.0, "rim {rim}, inside {inside}");
        }
    }

    /// A dim room with little contrast: the longest shot is an ordinary photo, the others are darker. The result is not darker than it.
    #[test]
    fn a_dim_room() {
        let shot = |less: f32| (0..W * H).map(|i| (255.0 * ((0.2 + 0.08 * f32::sin((i % W) as f32 / 90.0)) / less).powf(1.0 / 2.2)) as u8).collect::<Vec<u8>>();
        let (long, mut luma, short, grey) = (shot(1.0), shot(4.0), shot(16.0), vec![128u8; W * H / 2]);
        merge(&mut luma, &mut grey.clone(), [Shot { luma: &long, chroma: &grey }, Shot { luma: &short, chroma: &grey }], &mut || ());
        let (ordinary, merged) = (mean(&long, 0..W, 0..H), mean(&luma, 0..W, 0..H));
        assert!((ordinary - 10.0..ordinary + 45.0).contains(&merged), "{ordinary} {merged}");
    }

    #[test]
    fn dark_even_and_white_pictures() {
        for value in [0u8, 100, 255] {
            let same = vec![value; W * H];
            let (mut luma, mut chroma, grey) = (same.clone(), vec![128u8; W * H / 2], vec![128u8; W * H / 2]);
            let done = merge(&mut luma, &mut chroma, [Shot { luma: &same, chroma: &grey }, Shot { luma: &same, chroma: &grey }], &mut || ());
            assert_eq!(done.moved, [(0, 0); 2]);
            assert!(luma.iter().all(|&l| l == luma[0]));
            assert!(if value == 0 { luma[0] < 12 } else { luma[0] > 60 }, "{value} {}", luma[0]);
        }
    }

    /// `HDR_SHOTS=B001 HDR_OUT=out.yuv`: a burst of the bracket program, merged as on the camera; with `HDR_MAKE=1`, made up first.
    #[test]
    fn a_burst() {
        let (Ok(base), Ok(out)) = (std::env::var("HDR_SHOTS"), std::env::var("HDR_OUT")) else { return };
        if std::env::var("HDR_MAKE").is_ok() {
            for (n, exposure, down, right) in [(1, 600, 6, -4), (2, 150, 0, 0), (3, 38, -5, 7)] {
                let mut made = shot(exposure, down, right);
                made.resize(W * H * 3 / 2, 120);
                std::fs::write(std::format!("{base}_{n}.YUV"), made).unwrap();
            }
        }
        let read = |n: u32| std::fs::read(std::format!("{base}_{n}.YUV")).unwrap();
        let (long, mut middle, short) = (read(1), read(2), read(3));
        let (luma, chroma) = middle.split_at_mut(W * H);
        let part = |s: &'static [u8]| Shot { luma: &s[..W * H], chroma: &s[W * H..] };
        let started = std::time::Instant::now();
        let done = merge(luma, chroma, [part(long.leak()), part(short.leak())], &mut || ());
        std::println!("{done:?} in {:?}", started.elapsed());
        std::fs::write(out, &middle).unwrap();
    }
}
