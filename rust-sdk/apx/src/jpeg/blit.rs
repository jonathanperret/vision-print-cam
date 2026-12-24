//! Puts a decoded picture, or one strip of it, into place: scaled, turned by quarter turns, centred.
use super::{Rect, parse::Header};

/// Where the picture goes: a luma plane, and for a screen picture the V,U plane under it.
pub(super) struct Dest<'a> {
    pub luma: &'a mut [u8],
    pub chroma: Option<&'a mut [u8]>,
    pub pitch: usize,
    pub rect: Rect,
}

impl Dest<'_> {
    /// Fills what of `self.rect` is outside `inner`.
    pub fn surround(&mut self, inner: Rect, grey: u8) {
        let r = self.rect;
        for y in r.y..r.y + r.h {
            let row = &mut self.luma[y * self.pitch..][r.x..r.x + r.w];
            if y < inner.y || y >= inner.y + inner.h {
                row.fill(grey);
            } else {
                row[..inner.x - r.x].fill(grey);
                row[inner.x + inner.w - r.x..].fill(grey);
            }
        }
        if let Some(c) = self.chroma.as_deref_mut() {
            for y in r.y / 2..(r.y + r.h) / 2 {
                c[y * self.pitch..][r.x..r.x + r.w].fill(128);
            }
        }
    }
}

/// Rows `v0 .. v0 + rows` of a decoded picture. Chroma sample (u, v) of the luma grid is at
/// `[(v - v0) >> vshift][(u >> hshift) * step]`.
pub(super) struct Strip<'a> {
    pub luma: &'a [u8],
    pub pitch: usize,
    pub cb: &'a [u8],
    pub cr: &'a [u8],
    pub cpitch: usize,
    pub step: usize,
    pub hshift: u32,
    pub vshift: u32,
    pub v0: usize,
    pub rows: usize,
}

/// Longest side of a target.
const MOST: usize = 512;

pub(super) struct Plan {
    /// Where the picture lands.
    pub rect: Rect,
    /// Quarter turns clockwise.
    turns: u32,
    /// Its size there, before the turn: across and down the stored picture.
    pub across: usize,
    pub down: usize,
}

impl Plan {
    pub fn new(width: usize, height: usize, turns: u32, into: Rect) -> Plan {
        let (w, h) = if turns & 1 == 1 { (height, width) } else { (width, height) };
        // As large as fits with the shape kept, in whole pairs.
        let (mut fw, mut fh) = if w * into.h >= h * into.w { (into.w, (into.w * h + w / 2) / w) } else { ((into.h * w + h / 2) / h, into.h) };
        fw = (fw.min(into.w).max(2)) & !1;
        fh = (fh.min(into.h).max(2)) & !1;
        let rect = Rect { x: into.x + ((into.w - fw) / 2 & !1), y: into.y + ((into.h - fh) / 2 & !1), w: fw, h: fh };
        let (across, down) = if turns & 1 == 1 { (fh, fw) } else { (fw, fh) };
        Plan { rect, turns, across, down }
    }

    /// The size to have the hardware decode to: the target's, or the source's where that is smaller (it only scales down).
    pub fn decoded(&self, h: &Header) -> (usize, usize) {
        (self.across.min(h.width as usize & !1).max(2), self.down.min(h.height as usize & !1).max(2))
    }

    /// The samples of `strip` that fall into the target. `size` is the whole decoded picture's.
    pub fn draw(&self, dest: &mut Dest<'_>, strip: &Strip<'_>, size: (usize, usize)) {
        let (dw, dh) = size;
        // Index i runs along the stored picture's rows (u), j down its columns (v).
        let mut u_of = [0u16; MOST];
        let mut v_of = [0u16; MOST];
        let (na, nd) = (self.across.min(MOST), self.down.min(MOST));
        for (i, u) in u_of[..na].iter_mut().enumerate() {
            *u = (i * dw / na) as u16;
        }
        for (j, v) in v_of[..nd].iter_mut().enumerate() {
            *v = (j * dh / nd) as u16;
        }
        // Halfway averaging when shrinking.
        let du = (dw > na + na / 8) as usize;
        let dv = (dh > nd + nd / 8) as usize;
        let end = strip.v0 + strip.rows;
        let r = self.rect;
        let pitch = dest.pitch as isize;
        let origin = (r.y * dest.pitch + r.x) as isize;
        // In the target: the step for one along the picture (i), and for one down it (j), and where (0, 0) goes.
        let (start, step_i, step_j): (isize, isize, isize) = match self.turns {
            0 => (0, 1, pitch),
            1 => (r.w as isize - 1, pitch, -1),
            2 => ((r.h as isize - 1) * pitch + r.w as isize - 1, -1, -pitch),
            _ => ((r.h as isize - 1) * pitch, -pitch, 1),
        };
        for (j, &v) in v_of[..nd].iter().enumerate() {
            let v = v as usize;
            if v < strip.v0 || v >= end {
                continue;
            }
            let row = &strip.luma[(v - strip.v0) * strip.pitch..];
            let below = &strip.luma[(v + dv).min(end - 1).wrapping_sub(strip.v0) * strip.pitch..];
            let mut at = origin + start + j as isize * step_j;
            for &u in &u_of[..na] {
                let u = u as usize;
                let u1 = (u + du).min(dw - 1);
                dest.luma[at as usize] = if du | dv == 0 { row[u] } else { ((row[u] as u32 + row[u1] as u32 + below[u] as u32 + below[u1] as u32 + 2) / 4) as u8 };
                at += step_i;
            }
        }
        let Some(out) = dest.chroma.as_deref_mut() else { return };
        // One V,U pair for each 2 x 2 of the target; the sample is the one of its first pixel in target order.
        for y in (0..r.h).step_by(2) {
            let line = &mut out[(r.y + y) / 2 * dest.pitch + r.x..][..r.w];
            for (x, pair) in line.as_chunks_mut::<2>().0.iter_mut().enumerate() {
                let x = 2 * x;
                let (i, j) = match self.turns {
                    0 => (x, y),
                    1 => (y, r.w - 1 - x),
                    2 => (r.w - 1 - x, r.h - 1 - y),
                    _ => (r.h - 1 - y, x),
                };
                let (u, v) = (u_of[i] as usize, v_of[j] as usize);
                if v < strip.v0 || v >= end {
                    continue;
                }
                let c = ((v - strip.v0) >> strip.vshift) * strip.cpitch + (u >> strip.hshift) * strip.step;
                *pair = [strip.cr[c], strip.cb[c]];
            }
        }
    }
}
