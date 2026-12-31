//! Levelling a face, and mixing two (`web/exquis.h`).
use crate::Poll;
use crate::tracker::{Eyes, HEIGHT, Picture, WIDTH};

/// A levelled portrait is a square of this many pixels, the eyes at (72, 86) and (152, 86).
pub const PORTRAIT: usize = 224;
pub type Portrait = [u8; PORTRAIT * PORTRAIT];
/// A printed mix is a square of this many dots, as wide as the paper.
pub const SIZE: usize = 384;
pub type Square = [u8; SIZE * SIZE];

/// How two faces are mixed; each has three variations, 0 to 2.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Mode {
    #[default]
    Slices,
    Mosaic,
    Halves,
}
impl Mode {
    pub fn next(self) -> Mode {
        match self {
            Mode::Slices => Mode::Mosaic,
            Mode::Mosaic => Mode::Halves,
            Mode::Halves => Mode::Slices,
        }
    }
}

/// A 640 x 480 photo at half size, each pixel the mean of four.
pub fn halve(photo: &[u8; 4 * WIDTH * HEIGHT], out: &mut Picture, poll: Poll) {
    for (y, (two, line)) in photo
        .chunks_exact(4 * WIDTH)
        .zip(out.chunks_exact_mut(WIDTH))
        .enumerate()
    {
        let (upper, lower) = two.split_at(2 * WIDTH);
        for ((o, a), b) in line
            .iter_mut()
            .zip(upper.as_chunks::<2>().0)
            .zip(lower.as_chunks::<2>().0)
        {
            *o = ((a[0] as u32 + a[1] as u32 + b[0] as u32 + b[1] as u32 + 2) >> 2) as u8;
        }
        if y % 16 == 0 {
            poll();
        }
    }
}

/// Turns, scales and moves a picture so that the eyes come to their places. False if they cannot be
/// eyes.
pub fn align(from: &Picture, e: &Eyes, out: &mut Portrait, poll: Poll) -> bool {
    let (width, height) = (WIDTH as i32, HEIGHT as i32);
    let inside = |x: i32, y: i32| (0..width).contains(&x) && (0..height).contains(&y);
    let (dx, dy) = (e.rx - e.lx, e.ry - e.ly);
    if !inside(e.lx, e.ly) || !inside(e.rx, e.ry) || !(30..=150).contains(&dx) || dy.abs() * 2 > dx
    {
        return false;
    }
    // for one pixel of the portrait, in 256ths of a pixel
    let (u, v) = (dx * 256 / 80, dy * 256 / 80);
    for (y, line) in out.chunks_exact_mut(PORTRAIT).enumerate() {
        let down = y as i32 - 86;
        let mut a = e.lx * 256 - 72 * u - down * v;
        let mut b = e.ly * 256 - 72 * v + down * u;
        for o in line {
            let (x, y) = (
                a.clamp(0, (width - 1) * 256 - 1),
                b.clamp(0, (height - 1) * 256 - 1),
            );
            let at = ((y >> 8) * width + (x >> 8)) as usize;
            let (i, j) = (x & 255, y & 255);
            let p = |n: usize| from[at + n] as i32;
            let top = p(0) * (256 - i) + p(1) * i;
            let bottom = p(WIDTH) * (256 - i) + p(WIDTH + 1) * i;
            *o = ((top * (256 - j) + bottom * j + 32768) >> 16) as u8;
            a += u;
            b += v;
        }
        if y % 8 == 0 {
            poll();
        }
    }
    true
}

/// The dot (x, y) of variation `n`: 10 (dark) to 209, or 255 on a cut. Each face is enlarged by
/// itself, so that a seam never blends two people.
pub fn sample(faces: &[Portrait; 2], mode: Mode, n: u32, dot_x: i32, dot_y: i32) -> u8 {
    let (x, y) = ((2 * dot_x + 1) * 7 / 24, (2 * dot_y + 1) * 7 / 24);
    let mut from_x = dot_x;
    let second = match mode {
        Mode::Mosaic => {
            let cell = 56 >> n;
            (x / cell + y / cell + n as i32) & 1 != 0
        }
        Mode::Halves => {
            if n == 2 {
                from_x = SIZE as i32 - 1 - dot_x;
            }
            (x >= 112) ^ (n == 1)
        }
        Mode::Slices => {
            let (cut, second) = match n {
                0 => {
                    let m = y - 117 - (x - 112) / 18;
                    (m == 0, m >= 0)
                }
                1 => {
                    let a = y - 61 + (x - 112) / 24;
                    let b = y - 112;
                    let c = y - 152 - (x - 112) / 16;
                    (a == 0 || b == 0 || c == 0, a < 0 || (b >= 0 && c < 0))
                }
                _ => {
                    let m = x - 112 + (y - 112) / 10;
                    (m == 0, m < 0)
                }
            };
            if cut {
                return 255;
            }
            second
        }
    };
    // 224 / 384 is 7 / 12: in 24ths of a pixel
    let last = PORTRAIT as i32 - 1;
    let u = ((2 * from_x + 1) * 7 - 12).clamp(0, last * 24);
    let v = ((2 * dot_y + 1) * 7 - 12).clamp(0, last * 24);
    let (ix, iy) = ((u / 24).min(last - 1), (v / 24).min(last - 1));
    let (i, j) = (u - ix * 24, v - iy * 24);
    let at = (iy * PORTRAIT as i32 + ix) as usize;
    let p = |n: usize| faces[second as usize][at + n] as i32;
    let top = p(0) * (24 - i) + p(1) * i;
    let bottom = p(PORTRAIT) * (24 - i) + p(PORTRAIT + 1) * i;
    let tone = (top * (24 - j) + bottom * j + 288) / 576;
    let light = ((tone - 128) * 9 / 8 + 128).clamp(0, 255);
    (10 + ((light * 200) >> 8)) as u8
}

/// One variation as it is printed. A row of the square is a dot of the head, a column a line of the
/// paper.
pub fn render(faces: &[Portrait; 2], out: &mut Square, mode: Mode, n: u32, poll: Poll) {
    for (y, line) in out.chunks_exact_mut(SIZE).enumerate() {
        for (x, o) in line.iter_mut().enumerate() {
            *o = sample(faces, mode, n, x as i32, y as i32);
        }
        if y % 8 == 0 {
            poll();
        }
    }
}
