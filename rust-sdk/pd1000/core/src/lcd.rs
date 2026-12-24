//! The viewfinder, ported from `core/lcd.h`: the false-colour picture, the two HUD bands (state and resonance), the 100-bin detail
//! analyser and the reticle, into a 320 x 240 RGB565 picture. The bands move away from the reticle. The developed photograph never
//! comes here: the screen reports resonance and never shows the being.
use crate::glyphs::GLYPHS;
use crate::hunt::palette;
use crate::keyicon::{self, Icon, IconSize, Piece};

pub const LCD_W: usize = 320;
pub const LCD_H: usize = 240;

pub fn rgb565(v: u32) -> u16 {
    (((v >> 8) & 0xf800) | ((v >> 5) & 0x7e0) | ((v >> 3) & 31)) as u16
}

pub fn fill(d: &mut [u16], x: i32, y: i32, w: i32, h: i32, ink: u16) {
    for j in y..y + h {
        for i in x..x + w {
            if (i as u32) < 320 && (j as u32) < 240 {
                d[(j * 320 + i) as usize] = ink;
            }
        }
    }
}

/// lcd.h's `label`: 5 x 7 glyphs at twice their size, 12 pixels per character; `@` is an E with an acute accent. Added for this
/// camera: a key's marker (`keyicon`) is drawn as the key's icon.
pub fn label(d: &mut [u16], x: i32, y: i32, s: &str, ink: u16) {
    keyicon::layout(s, x, 12, IconSize::Small, |piece| match piece {
        Piece::Text(run, x) => letters(d, x, y, run, ink),
        // on the middle of the letters, which are 14 rows high
        Piece::Key(icon, x) => key(d, icon, x, keyicon::top(y, 14, IconSize::Small), ink),
    });
}

/// How wide `label` draws `s`.
pub fn label_width(s: &str) -> i32 {
    keyicon::width(s, 12, IconSize::Small)
}

/// An icon, its edges blended into what is already there.
fn key(d: &mut [u16], icon: Icon, x: i32, y: i32, ink: u16) {
    icon.shades(IconSize::Small, x, y, |x, y, level| {
        if (x as u32) < 320 && (y as u32) < 240 {
            let p = &mut d[(y * 320 + x) as usize];
            let mix = |shift: u32, mask: u32| {
                let (a, b) = ((*p as u32 >> shift) & mask, (ink as u32 >> shift) & mask);
                ((a * (3 - level as u32) + b * level as u32) / 3) << shift
            };
            *p = (mix(11, 31) | mix(5, 63) | mix(0, 31)) as u16;
        }
    });
}

fn letters(d: &mut [u16], mut x: i32, y: i32, s: &str, ink: u16) {
    for ch in s.bytes() {
        let mut c = ch as i32;
        if c == b'@' as i32 {
            fill(d, x + 4, y - 2, 4, 1, ink);
            fill(d, x + 6, y - 3, 4, 1, ink);
            c = b'E' as i32;
        }
        if (32..=90).contains(&c) {
            let g = &GLYPHS[(c - 32) as usize];
            for i in 0..5 {
                for j in 0..7 {
                    if (g[i as usize] >> j) & 1 != 0 {
                        fill(d, x + 2 * i, y + 2 * j, 2, 2, ink);
                    }
                }
            }
        }
        x += 12;
    }
}

fn reticle(d: &mut [u16], x: i32, y: i32, pad: i32, ink: u16) {
    let mut a = -1;
    while a <= 1 {
        let mut b = -1;
        while b <= 1 {
            let u = x + if a < 0 { -32 } else { 29 };
            let v = y + if b < 0 { -32 } else { 29 };
            fill(d, u - (if a > 0 { 10 } else { 0 }) - pad, v - pad, 13 + 2 * pad, 3 + 2 * pad, ink);
            fill(d, u - pad, v - (if b > 0 { 10 } else { 0 }) - pad, 3 + 2 * pad, 13 + 2 * pad, ink);
            b += 2;
        }
        a += 2;
    }
    fill(d, x - 6 - pad, y - 1 - pad, 12 + 2 * pad, 2 + 2 * pad, ink);
    fill(d, x - 1 - pad, y - 6 - pad, 2 + 2 * pad, 12 + 2 * pad, ink);
}

/// The viewfinder renderer with its palette table (lcd.h builds it on first use).
pub struct Lcd {
    lut: [u16; 256],
}

impl Lcd {
    pub fn new() -> Self {
        let mut lut = [0u16; 256];
        for (i, v) in lut.iter_mut().enumerate() {
            *v = rgb565(palette(i as u32));
        }
        Lcd { lut }
    }

    /// lcd.h's `lcd_draw`: `p` is the 320 x 240 luma, (x, y) the reticle, `code` what `scan` returned, `fr` French.
    pub fn draw(&self, out: &mut [u16], p: &[u8], x: i32, y: i32, code: u32, fr: bool) {
        for i in 0..LCD_W * LCD_H {
            out[i] = self.lut[p[i] as usize];
        }
        let x = if x < 33 { 33 } else if x > 286 { 286 } else { x };
        let y = if y < 33 { 33 } else if y > 206 { 206 } else { y };
        let found = code >> 8 != 0;
        let n = (code & 255) as i32;
        let (dark, bright, cyan) = (0x0044u16, if found { 0xbfe9u16 } else { 0xffffu16 }, 0x5fffu16);
        let top = if y < 64 { 158 } else { 0 };
        let base = if y > 154 { 30 } else { 188 };
        fill(out, 0, top, 320, 30, dark);
        fill(out, 0, base, 320, 52, dark);
        label(
            out,
            12,
            top + 8,
            if found {
                if fr { "PR@SENCE D@TECT@E" } else { "PRESENCE DETECTED" }
            } else if fr {
                "RECHERCHE"
            } else {
                "SCANNING"
            },
            bright,
        );
        let pct = [
            if n == 100 { b'1' } else { b' ' },
            if n >= 10 { b'0' + (n / 10 % 10) as u8 } else { b' ' },
            b'0' + (n % 10) as u8,
            b'%',
        ];
        label(out, 262, top + 8, core::str::from_utf8(&pct).unwrap_or(""), bright);
        label(out, if fr { 17 } else { 35 }, base + 31, if fr { "R@SONANCE DIMENSIONNELLE" } else { "DIMENSIONAL RESONANCE" }, 0xffff);
        // 100 bins, each two physical pixels wide: the same two-axis gradient as scan() over the 64-pixel window's height.
        for i in 0..100 {
            let col = 2 + i * 316 / 100;
            let (mut sum, mut local) = (0, 0);
            for j in y - 32..y + 32 {
                for k in col..col + 3 {
                    let q = (320 * j + k) as usize;
                    let a = p[q + 1] as i32 - p[q - 1] as i32;
                    let b = p[q + 320] as i32 - p[q - 320] as i32;
                    let hit = ((if a < 0 { -a } else { a }) + (if b < 0 { -b } else { b }) >= 38) as i32;
                    sum += hit;
                    if j >= y - 4 && j < y + 4 {
                        local += hit;
                    }
                }
            }
            // Half the weight goes to the central eight scanlines.
            let mut h = 1 + (sum + 8 * local + 16) / 36;
            if h > 11 {
                h = 11;
            }
            let inside = col >= x - 32 && col < x + 32;
            fill(out, 11 + 3 * i, base + 13 - h, 2, h * 2, if inside { bright } else { cyan });
            if inside {
                fill(out, 11 + 3 * i, base + 25, 3, 2, bright);
            }
        }
        reticle(out, x, y, 1, 0);
        reticle(out, x, y, 0, bright);
    }

    /// Not in the game (added for this camera): the right-hand row analyser, the bottom-right corner and the lock gauge, drawn over
    /// `draw`'s picture. Written for the fixed reticle: bands at 0..30 and 188..240. The corner (x 290..320, y 188..217) covers the
    /// last seven bottom bins, so the two analysers no longer cross, and holds the gauge: its fill is `lock` (0..=1000), cyan while it
    /// charges and the HUD's colour when full; its outline is dim while the spot does not stand out (`standing`); the dot inside is
    /// where the strongest column and the strongest row cross, relative to the reticle, the centre of the box.
    pub fn draw_side(&self, out: &mut [u16], pr: &Profiles, x: i32, y: i32, code: u32, standing: bool, lock: i32) {
        let found = code >> 8 != 0;
        let (dark, bright, cyan, dim) = (0x0044u16, if found { 0xbfe9u16 } else { 0xffffu16 }, 0x5fffu16, 0x2967u16);
        const LEFT: i32 = 290; // band x 290..320; bars centred on x 303, marks at 316
        // Both analysers autoscale (owner, 2026-12-21): each bar's half-height is 1 + 10 * v / top, top being that analyser's
        // strongest bin, but at least a quarter of the full count (384 / 4), so that an empty picture's few edges stay small.
        fn scale(v: &[i32]) -> i32 {
            v.iter().copied().max().unwrap_or(0).max(FULL / 4)
        }
        fn half(v: i32, top: i32) -> i32 {
            (1 + 10 * v / top).clamp(1, 11)
        }
        // the bottom analyser, redrawn over draw()'s fixed-scale one (same places and colours, x 11..289; the corner has the rest)
        let base = 188;
        fill(out, 0, base + 1, LEFT, 27, dark); // not row base + 28: the French label's accents reach it
        let top = scale(&pr.cols);
        for (i, &v) in pr.cols.iter().enumerate().take(93) {
            let col = col_of(i as i32);
            let h = half(v, top);
            let inside = col >= x - 32 && col < x + 32;
            fill(out, 11 + 3 * i as i32, base + 13 - h, 2, h * 2, if inside { bright } else { cyan });
            if inside {
                fill(out, 11 + 3 * i as i32, base + 25, 3, 2, bright);
            }
        }
        fill(out, LEFT, 30, 30, 187, dark);
        let top = scale(&pr.rows);
        for (i, &v) in pr.rows.iter().enumerate() {
            let row = ROW0 + 3 * i as i32;
            let h = half(v, top);
            let inside = row >= y - 32 && row < y + 32;
            fill(out, LEFT + 13 - h, row, h * 2, 2, if inside { bright } else { cyan });
            if inside {
                fill(out, LEFT + 26, row, 2, 3, bright);
            }
        }
        // the gauge: box x 292..318, y 190..214
        let (bx, by, bw, bh) = (LEFT + 2, 190, 26, 24);
        let edge = if found { bright } else if standing { cyan } else { dim };
        fill(out, bx, by, bw, 1, edge);
        fill(out, bx, by + bh - 1, bw, 1, edge);
        fill(out, bx, by, 1, bh, edge);
        fill(out, bx + bw - 1, by, 1, bh, edge);
        let level = (bh - 4) * lock.clamp(0, 1000) / 1000;
        fill(out, bx + 2, by + bh - 2 - level, bw - 4, level, if found { bright } else { 0x2b9fu16 });
        // the centre of the strongest bins (those within 3/4 of the top one), so that a plateau gives its middle
        fn peak(v: &[i32], pos: impl Fn(i32) -> i32) -> i32 {
            let top = v.iter().copied().max().unwrap_or(0);
            let (mut s, mut n) = (0, 0);
            for (i, &a) in v.iter().enumerate() {
                if top > 0 && a * 4 >= top * 3 {
                    s += pos(i as i32);
                    n += 1;
                }
            }
            if n > 0 { s / n } else { -1 }
        }
        let pc = peak(&pr.cols, |i| col_of(i) + 1);
        let pw = peak(&pr.rows, |i| ROW0 + 3 * i + 1);
        let dx = if pc < 0 { 0 } else { ((pc - x) * 11 / 160).clamp(-11, 10) };
        let dy = if pw < 0 { 0 } else { ((pw - y) * 10 / 90).clamp(-10, 9) };
        fill(out, bx + 12 + dx, by + 11 + dy, 3, 3, 0xffff);
    }
}

/// The largest bin value: 3 x 64 hits plus 8 times the 3 x 8 central ones.
const FULL: i32 = 384;
/// First picture row of the right-hand analyser's bins (3 rows each).
pub const ROW0: i32 = 31;
/// Bins of the right-hand analyser: rows 31..187.
pub const ROW_BINS: usize = 52;

fn col_of(i: i32) -> i32 {
    2 + i * 316 / 100
}

/// The two detail profiles, not in the game: per bin, `sum + 8 * local` as in `draw`'s bottom analyser (before its 1 + (v + 16) / 36,
/// capped at 11). `cols` are the bottom analyser's 100 bins (3 columns over the reticle's 64 rows); `rows` the right-hand analyser's
/// 52 (3 rows over the reticle's 64 columns).
pub struct Profiles {
    pub cols: [i32; 100],
    pub rows: [i32; ROW_BINS],
}

fn hit(p: &[u8], q: usize) -> i32 {
    let a = p[q + 1] as i32 - p[q - 1] as i32;
    let b = p[q + 320] as i32 - p[q - 320] as i32;
    ((if a < 0 { -a } else { a }) + (if b < 0 { -b } else { b }) >= 38) as i32
}

impl Profiles {
    pub fn measure(p: &[u8], x: i32, y: i32) -> Self {
        let x = x.clamp(33, 286);
        let y = y.clamp(33, 206);
        let mut pr = Profiles { cols: [0; 100], rows: [0; ROW_BINS] };
        for (i, v) in pr.cols.iter_mut().enumerate() {
            let col = col_of(i as i32);
            let (mut sum, mut local) = (0, 0);
            for j in y - 32..y + 32 {
                for k in col..col + 3 {
                    let h = hit(p, (320 * j + k) as usize);
                    sum += h;
                    if j >= y - 4 && j < y + 4 {
                        local += h;
                    }
                }
            }
            *v = sum + 8 * local;
        }
        for (i, v) in pr.rows.iter_mut().enumerate() {
            let row = ROW0 + 3 * i as i32;
            let (mut sum, mut local) = (0, 0);
            for j in row..row + 3 {
                for k in x - 32..x + 32 {
                    let h = hit(p, (320 * j + k) as usize);
                    sum += h;
                    if k >= x - 4 && k < x + 4 {
                        local += h;
                    }
                }
            }
            *v = sum + 8 * local;
        }
        pr
    }

    /// How much the reticle's bins stand above the others, in percent, for the columns and for the rows: 100 * (mean inside) /
    /// (mean outside), the outside mean taken as at least 8 (a few edges) so that a bare background does not divide by zero.
    pub fn standout(&self, x: i32, y: i32) -> (i32, i32) {
        fn ratio(v: &[i32], inside: impl Fn(usize) -> bool) -> i32 {
            let (mut si, mut ni, mut so, mut no) = (0, 0, 0, 0);
            for (i, &a) in v.iter().enumerate() {
                if inside(i) {
                    si += a;
                    ni += 1;
                } else {
                    so += a;
                    no += 1;
                }
            }
            let mi = if ni > 0 { si * 100 / ni } else { 0 };
            let mo = if no > 0 { so * 100 / no } else { 0 };
            mi / (mo.max(800) / 100)
        }
        let x = x.clamp(33, 286);
        let y = y.clamp(64, 154);
        (
            ratio(&self.cols, |i| {
                let c = col_of(i as i32);
                c >= x - 32 && c < x + 32
            }),
            ratio(&self.rows, |i| {
                let r = ROW0 + 3 * i as i32;
                r >= y - 32 && r < y + 32
            }),
        )
    }
}

impl Default for Lcd {
    fn default() -> Self {
        Self::new()
    }
}
