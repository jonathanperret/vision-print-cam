//! The dimensional receipt: the readings (as the browser game computes and rounds them, `web/game.js` `measure`/`signature`/`stats`)
//! and the paper itself, laid out like the browser's ticket (`shoot()`): title, "DIMENSIONAL RECEIPT", serial number, the developed
//! photograph, the four readings, a dashed rule and the echo. The browser draws that ticket in HTML; here it is drawn into the
//! printer's buffer.
//!
//! Paper geometry (c-programs/photo-print/NOTES.md, owner's prints): 384 head dots across, lines down the feed. Read with the first printed line at the
//! top, dot 383 is at the left. The buffer is the stock print loop's: row k = dot k, `lines` bytes per row, byte t = printed line t;
//! 0 = black (all 32 passes heat), 255 = white (none).
use crate::glyphs::GLYPHS;

pub const DOTS: usize = 384;
/// Lines of the whole ticket: under photo-print's 512-line cap (its time caps are derived from it).
pub const LINES: usize = 500;
pub const PHOTO_W: usize = 384;
pub const PHOTO_H: usize = 288;
const PHOTO_Y: i32 = 82;

/// The four fictional readings, as the browser shows them (one decimal, rounded as JavaScript's toFixed(1) rounds).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Readings {
    /// Earth tether, tenths of a percent: 10 * sqrt(100 * edges / 4096 * 100).
    pub anchor: u32,
    /// Temporal drift, tenths of a second: round((mean / 255 - 0.5) * 240).
    pub drift: i32,
    /// Tachyon pulse, tenths of a hertz: 10 * 2 * sigma.
    pub pulse: u32,
    /// Ubiquity: 1 + the anchor points the development found.
    pub planes: u32,
}

/// The browser's `measure()` over the 64 x 64 square around (x, y) of the 320 x 240 luma: edge pixels, sum and sum of squares.
pub fn measure(y8: &[u8], x: i32, y: i32) -> (u32, u32, u64) {
    let (mut edges, mut sum, mut squares) = (0u32, 0u32, 0u64);
    for j in y - 32..y + 32 {
        for i in x - 32..x + 32 {
            let k = (j * 320 + i) as usize;
            let v = y8[k] as u32;
            sum += v;
            squares += (v * v) as u64;
            let a = y8[k + 1] as i32 - y8[k - 1] as i32;
            let b = y8[k + 320] as i32 - y8[k - 320] as i32;
            if a.abs() + b.abs() >= 38 {
                edges += 1;
            }
        }
    }
    (edges, sum, squares)
}

/// round(sqrt(num / den)), exactly (round half up).
fn round_sqrt(num: u64, den: u64) -> u32 {
    let q = num / den;
    let mut r = 0u64;
    let mut bit = 1u64 << 30;
    while bit > 0 {
        if (r + bit) * (r + bit) <= q {
            r += bit;
        }
        bit >>= 1;
    }
    // r = floor(sqrt(num / den)); one more if (r + 1/2)^2 <= num / den, i.e. (2r + 1)^2 * den <= 4 num
    if (2 * r + 1) * (2 * r + 1) * den <= 4 * num { r as u32 + 1 } else { r as u32 }
}

pub fn readings(edges: u32, sum: u32, squares: u64, links: u32) -> Readings {
    // anchor = sqrt(100 * density), density = edges * 100 / 4096; tenths: sqrt(edges * 10^6 / 4096)
    let anchor = round_sqrt(edges as u64 * 1_000_000, 4096);
    // shift = Math.round((mean / 255 - 0.5) * 240) / 10, mean = sum / 4096: floor(sum * 240 / (4096 * 255) + 0.5) - 120
    let drift = ((sum as i64 * 240 + 522_240) / 1_044_480 - 120) as i32;
    // pulse = 2 * sigma, sigma^2 = squares / 4096 - (sum / 4096)^2; tenths: sqrt(400 * (4096 squares - sum^2) / 4096^2)
    let var_num = (4096 * squares).saturating_sub(sum as u64 * sum as u64);
    let pulse = round_sqrt(400 * var_num, 4096 * 4096);
    Readings { anchor, drift, pulse, planes: 1 + links }
}

/// The browser's `shift < 0 ? past : shift > 0 ? future : in sync`.
pub fn echo(r: &Readings, fr: bool) -> &'static str {
    match (r.drift.signum(), fr) {
        (-1, false) => "ECHO FROM THE PAST",
        (-1, true) => "@CHO DU PASS@",
        (1, false) => "ECHO FROM THE FUTURE",
        (1, true) => "@CHO DU FUTUR",
        (_, false) => "IN SYNC",
        (_, true) => "SYNCHRONE",
    }
}

/// Glyphs the receipt needs beyond the game's table: the comma (French decimals) and the plus sign (drift).
fn glyph(c: u8) -> [u8; 5] {
    match c {
        b',' => [0, 80, 48, 0, 0],
        b'+' => [8, 8, 62, 8, 8],
        32..=90 => GLYPHS[(c - 32) as usize],
        _ => [0; 5],
    }
}

/// The ticket being drawn, in reading coordinates: x across (0..384, left to right), y down the feed (0 = first printed line).
pub struct Ticket<'a> {
    buf: &'a mut [u8],
}

impl<'a> Ticket<'a> {
    /// `buf` holds DOTS x LINES bytes. Cleared to white.
    pub fn new(buf: &'a mut [u8]) -> Self {
        buf[..DOTS * LINES].fill(255);
        Ticket { buf }
    }
    pub fn set(&mut self, x: i32, y: i32, v: u8) {
        if (x as u32) < DOTS as u32 && (y as u32) < LINES as u32 {
            // dot 383 is the left edge as the strip is read
            self.buf[(DOTS - 1 - x as usize) * LINES + y as usize] = v;
        }
    }
    pub fn get(&self, x: i32, y: i32) -> u8 {
        self.buf[(DOTS - 1 - x as usize) * LINES + y as usize]
    }
    fn block(&mut self, x: i32, y: i32, w: i32, h: i32, v: u8) {
        for j in y..y + h {
            for i in x..x + w {
                self.set(i, j, v);
            }
        }
    }
    /// Text with the game's glyphs at `scale`, advance 6 * scale; `@` is an E with an acute accent and `[` a C with a cedilla, as
    /// lcd.h marks the accent. `bold` doubles each stroke one dot to the right.
    pub fn text(&mut self, mut x: i32, y: i32, s: &str, scale: i32, bold: bool) {
        for ch in s.bytes() {
            let mut c = ch;
            if c == b'@' {
                self.block(x + 2 * scale, y - 2 * scale + scale / 2, 2 * scale, scale.max(1) / 2 + 1, 0);
                self.block(x + 3 * scale, y - 3 * scale + scale / 2, 2 * scale, scale.max(1) / 2 + 1, 0);
                c = b'E';
            }
            if c == b'[' {
                self.block(x + 2 * scale, y + 7 * scale, scale, scale, 0);
                self.block(x + 3 * scale, y + 8 * scale, scale, scale, 0);
                self.block(x + scale, y + 9 * scale, 2 * scale, scale, 0);
                c = b'C';
            }
            let g = glyph(c);
            for (i, col) in g.iter().enumerate() {
                for j in 0..7 {
                    if (col >> j) & 1 != 0 {
                        self.block(x + i as i32 * scale, y + j * scale, scale + bold as i32, scale, 0);
                    }
                }
            }
            x += 6 * scale;
        }
    }
    pub fn width(s: &str, scale: i32) -> i32 {
        s.len() as i32 * 6 * scale - scale
    }
    pub fn centered(&mut self, y: i32, s: &str, scale: i32, bold: bool) {
        let x = (DOTS as i32 - Self::width(s, scale)) / 2;
        self.text(x, y, s, scale, bold);
    }
}

/// One reading's value as the browser writes it: one decimal, a comma in French, the sign for the drift.
fn decimal(out: &mut [u8; 16], tenths: i32, signed: bool, fr: bool, unit: &str) -> usize {
    let mut n = 0;
    let mut push = |b: u8, out: &mut [u8; 16]| {
        if n < out.len() {
            out[n] = b;
            n += 1;
        }
    };
    if signed && tenths != 0 {
        push(if tenths < 0 { b'-' } else { b'+' }, out);
    }
    let v = tenths.unsigned_abs();
    let whole = v / 10;
    let mut digits = [0u8; 10];
    let mut k = 0;
    let mut w = whole;
    loop {
        digits[k] = b'0' + (w % 10) as u8;
        k += 1;
        w /= 10;
        if w == 0 {
            break;
        }
    }
    while k > 0 {
        k -= 1;
        push(digits[k], out);
    }
    push(if fr { b',' } else { b'.' }, out);
    push(b'0' + (v % 10) as u8, out);
    push(b' ', out);
    for b in unit.bytes() {
        push(b, out);
    }
    n
}

/// Area-average resampling of the developed 640 x 480 luma to 384 x 288 (3/5), then the browser's grey print curve
/// (`thermal.js`, gray mode: photo = l * 200 / 256 + 10, so the paper never goes fully white or black inside the picture).
fn photo(t: &mut Ticket, luma: &[u8]) {
    // one output pixel covers 5/3 input pixels: in thirds, output u covers [5u, 5u + 5), input i covers [3i, 3i + 3)
    let span = |u: usize| -> [(usize, u32); 3] {
        let (a, b) = (5 * u, 5 * u + 5);
        let mut w = [(0usize, 0u32); 3];
        let first = a / 3;
        for (k, slot) in w.iter_mut().enumerate() {
            let i = first + k;
            let (lo, hi) = ((3 * i).max(a), (3 * i + 3).min(b));
            *slot = (i, if hi > lo { (hi - lo) as u32 } else { 0 });
        }
        w
    };
    for oy in 0..PHOTO_H {
        let wy = span(oy);
        for ox in 0..PHOTO_W {
            let wx = span(ox);
            let mut sum = 0u32;
            for &(sy, ky) in wy.iter() {
                if ky == 0 || sy >= 480 {
                    continue;
                }
                for &(sx, kx) in wx.iter() {
                    if kx == 0 || sx >= 640 {
                        continue;
                    }
                    sum += luma[sy * 640 + sx] as u32 * ky * kx;
                }
            }
            let l = (sum + 12) / 25; // weights total 5 x 5
            let v = ((l * 200) >> 8) + 10;
            t.set(ox as i32, PHOTO_Y + oy as i32, v as u8);
        }
    }
}

/// The whole ticket into `buf` (DOTS x LINES, the printer's order). `luma` is the developed 640 x 480 photograph.
pub fn compose(buf: &mut [u8], luma: &[u8], r: &Readings, serial: u32, fr: bool) {
    let mut t = Ticket::new(buf);
    t.centered(12, "POCKET DIMENSIONAL 1000", 2, true);
    t.centered(36, if fr { "RE[U DIMENSIONNEL" } else { "DIMENSIONAL RECEIPT" }, 2, false);
    let mut no = *b"NO. 000";
    no[4] = b'0' + (serial / 100 % 10) as u8;
    no[5] = b'0' + (serial / 10 % 10) as u8;
    no[6] = b'0' + (serial % 10) as u8;
    t.text(12, 60, core::str::from_utf8(&no).unwrap_or(""), 2, false);
    photo(&mut t, luma);
    let rows: [(&str, &str, i32, bool, &str); 3] = [
        (if fr { "ANCRAGE TERRESTRE" } else { "EARTH TETHER" }, "", r.anchor as i32, false, "%"),
        (if fr { "D@RIVE TEMPORELLE" } else { "TEMPORAL DRIFT" }, "", r.drift, true, "S"),
        (if fr { "POULS TACHYONIQUE" } else { "TACHYON PULSE" }, "", r.pulse as i32, false, "HZ"),
    ];
    let mut y = PHOTO_Y + PHOTO_H as i32 + 12;
    for (name, _, tenths, signed, unit) in rows {
        t.text(12, y, name, 2, false);
        let mut v = [0u8; 16];
        let n = decimal(&mut v, tenths, signed, fr, unit);
        let s = core::str::from_utf8(&v[..n]).unwrap_or("");
        t.text(DOTS as i32 - 12 - Ticket::width(s, 2), y, s, 2, true);
        y += 20;
    }
    t.text(12, y, if fr { "UBIQUIT@" } else { "UBIQUITY" }, 2, false);
    let mut v = [0u8; 16];
    let mut n = 0;
    let mut digits = [0u8; 10];
    let (mut k, mut p) = (0, r.planes);
    loop {
        digits[k] = b'0' + (p % 10) as u8;
        k += 1;
        p /= 10;
        if p == 0 {
            break;
        }
    }
    while k > 0 {
        k -= 1;
        v[n] = digits[k];
        n += 1;
    }
    let unit: &[u8] = match (r.planes == 1, fr) {
        (true, false) => b" PLANE",
        (false, false) => b" PLANES",
        (true, true) => b" PLAN",
        (false, true) => b" PLANS",
    };
    v[n..n + unit.len()].copy_from_slice(unit);
    n += unit.len();
    let s = core::str::from_utf8(&v[..n]).unwrap_or("");
    t.text(DOTS as i32 - 12 - Ticket::width(s, 2), y, s, 2, true);
    y += 26;
    // the browser's footer: a dashed rule, then the echo
    let mut x = 12;
    while x < DOTS as i32 - 12 {
        t.block(x, y, 6, 2, 0);
        x += 10;
    }
    t.centered(y + 12, echo(r, fr), 2, false);
}
