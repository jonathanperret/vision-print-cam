//! The viewfinder, ported from `core/lcd.h`: the false-colour picture, the two HUD bands (state and resonance), the 100-bin detail
//! analyser and the reticle, into a 320 x 240 RGB565 picture. The bands move away from the reticle. The developed photograph never
//! comes here: the screen reports resonance and never shows the being.
use crate::glyphs::GLYPHS;
use crate::hunt::palette;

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

/// lcd.h's `label`: 5 x 7 glyphs at twice their size, 12 pixels per character; `@` is an E with an acute accent.
pub fn label(d: &mut [u16], mut x: i32, y: i32, s: &str, ink: u16) {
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
}

impl Default for Lcd {
    fn default() -> Self {
        Self::new()
    }
}
