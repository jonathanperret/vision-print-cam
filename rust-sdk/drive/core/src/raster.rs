//! Filling convex polygons in one colour.
use crate::{HEIGHT, Pixels, WIDTH};

/// Rows of the 3D view.
pub const ROWS: usize = HEIGHT;

/// Screen point, 1/16 pixel.
pub type P2 = (i32, i32);

/// Fills columns x0..x1 of one row.
#[inline(always)]
pub fn span(buf: &mut Pixels, y: usize, x0: usize, x1: usize, colour: u8) {
    if x0 >= x1 || x1 > WIDTH || y >= HEIGHT {
        return;
    }
    // Bytes to a word boundary, words, bytes: the CPU has no byte burst, and a call of memset for three bytes costs more than they do,
    // hence the volatile writes, which the compiler leaves alone.
    // SAFETY: x0 < x1 <= WIDTH and y < HEIGHT were checked; every write stays between p and end.
    unsafe {
        let start = buf.as_mut_ptr().add(y * WIDTH);
        let (mut p, end) = (start.add(x0), start.add(x1));
        while p.addr() & 3 != 0 && p < end {
            p.write_volatile(colour);
            p = p.add(1);
        }
        let c = colour as u32;
        let c = c | c << 8;
        let c = c | c << 16;
        let mut words = (end.addr() - p.addr()) >> 2;
        let mut w = p.cast::<u32>();
        while words >= 8 {
            for i in 0..8 {
                w.add(i).write_volatile(c);
            }
            w = w.add(8);
            words -= 8;
        }
        while words > 0 {
            w.write_volatile(c);
            w = w.add(1);
            words -= 1;
        }
        p = w.cast::<u8>();
        while p < end {
            p.write_volatile(colour);
            p = p.add(1);
        }
    }
}

/// A rectangle, clipped.
pub fn rect(buf: &mut Pixels, x: i32, y: i32, w: i32, h: i32, colour: u8) {
    let (x0, x1) = (x.clamp(0, WIDTH as i32), (x + w).clamp(0, WIDTH as i32));
    for r in y.max(0)..(y + h).min(HEIGHT as i32) {
        span(buf, r as usize, x0 as usize, x1 as usize, colour);
    }
}

/// A line one pixel wide.
pub fn line(buf: &mut Pixels, x0: i32, y0: i32, x1: i32, y1: i32, colour: u8) {
    let (dx, dy) = (x1 - x0, y1 - y0);
    let n = dx.abs().max(dy.abs()).max(1);
    let (sx, sy) = ((dx << 16) / n, (dy << 16) / n);
    let (mut x, mut y) = ((x0 << 16) + 0x8000, (y0 << 16) + 0x8000);
    for _ in 0..=n {
        let (px, py) = (x >> 16, y >> 16);
        if (px as u32) < WIDTH as u32 && (py as u32) < HEIGHT as u32 {
            buf[py as usize * WIDTH + px as usize] = colour;
        }
        x += sx;
        y += sy;
    }
}

/// The two borders of the polygon being filled, one entry per row. Kept between calls so that it is not cleared.
pub struct Raster {
    down: [i16; HEIGHT],
    up: [i16; HEIGHT],
    /// Figures for the last picture.
    pub polygons: u32,
}

impl Raster {
    pub const fn new() -> Self {
        Raster { down: [0; HEIGHT], up: [0; HEIGHT], polygons: 0 }
    }

    /// Twice the area with its sign: positive when the corners go clockwise on the screen.
    #[inline]
    pub fn winding(p: &[P2]) -> i64 {
        let (a, b, c) = (p[0], p[1], p[2]);
        let w = (b.0 - a.0) as i64 * (c.1 - a.1) as i64 - (b.1 - a.1) as i64 * (c.0 - a.0) as i64;
        if w != 0 || p.len() < 4 {
            return w;
        }
        let d = p[3];
        (c.0 - a.0) as i64 * (d.1 - a.1) as i64 - (c.1 - a.1) as i64 * (d.0 - a.0) as i64
    }

    /// Fills a convex polygon. `sparse`: every second pixel only, for light and glass.
    pub fn fill(&mut self, buf: &mut Pixels, p: &[P2], colour: u8, sparse: bool) {
        let (mut lo, mut hi, mut l, mut r) = (i32::MAX, i32::MIN, i32::MAX, i32::MIN);
        for v in p {
            lo = lo.min(v.1);
            hi = hi.max(v.1);
            l = l.min(v.0);
            r = r.max(v.0);
        }
        // a row belongs to the polygon if its middle does
        let (top, bottom) = (((lo + 7) >> 4).max(0), ((hi + 7) >> 4).min(ROWS as i32));
        if top >= bottom || r <= 0 || l >= WIDTH as i32 * 16 {
            return;
        }
        self.polygons += 1;
        // going round a convex polygon, the edges that go down make one border and those that go up the other
        let mut a = p[p.len() - 1];
        for &b in p {
            if a.1 < b.1 {
                edge(&mut self.down, a, b, top, bottom);
            } else if a.1 > b.1 {
                edge(&mut self.up, b, a, top, bottom);
            }
            a = b;
        }
        let rows = top as usize..bottom as usize;
        let mut y = top as usize;
        for (&d, &u) in self.down[rows.clone()].iter().zip(&self.up[rows]) {
            let (x0, x1) = if d < u { (d, u) } else { (u, d) };
            let (x0, x1) = (x0.max(0) as usize, x1.clamp(0, WIDTH as i16) as usize);
            if x0 < x1 {
                if sparse {
                    let mut x = x0 + ((x0 + y) & 1);
                    while x < x1 {
                        buf[y * WIDTH + x] = colour;
                        x += 2;
                    }
                } else {
                    span(buf, y, x0, x1, colour);
                }
            }
            y += 1;
        }
    }
}

/// Where the line from a down to b crosses the middles of the rows.
fn edge(side: &mut [i16; HEIGHT], a: P2, b: P2, top: i32, bottom: i32) {
    let (y0, y1) = (((a.1 + 7) >> 4).max(top), ((b.1 + 7) >> 4).min(bottom));
    if y0 >= y1 {
        return;
    }
    let (dx, dy) = (b.0 - a.0, b.1 - a.1);
    let down = y0 * 16 + 8 - a.1; // from a to the middle of the first row, 1/16 pixel
    let rows = &mut side[y0 as usize..y1 as usize];
    if a.0.abs() < 0x4000 && b.0.abs() < 0x4000 && dx.abs() < 0x7fff && dy >= 16 {
        // position and slope in 1/65536 pixel, slope per row
        let slope = (dx << 16) / dy;
        let mut x = ((a.0 << 12) + 0x7fff) + (((slope >> 4) * down) + (((slope & 15) * down) >> 4));
        for p in rows {
            *p = (x >> 16) as i16;
            x = x.wrapping_add(slope);
        }
    } else {
        let slope = ((dx as i64) << 16) / dy as i64;
        let mut x = ((a.0 as i64) << 12) + ((slope * down as i64) >> 4) + 0x7fff;
        for p in rows {
            *p = (x >> 16).clamp(-20_000, 20_000) as i16;
            x += slope;
        }
    }
}
