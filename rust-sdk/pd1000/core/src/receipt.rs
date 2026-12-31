//! The dimensional receipt: the four readings, and the paper, ported from `core/slip.h` and the layout `slip_layout.h` of the 211646's game
//! (made with Julien Dorra's receipt studio). It is read along the paper: 736 dots wide, 384 high, the title and what it is on the left,
//! turned, then the developed photograph, the two graphs, and the species with its readings on the right.
//!
//! The buffer is the print loop's: a row of [`LINES`] bytes for each of the head's 384 dots, byte t being printed line t; 0 = black, 255 =
//! white. So it is the picture as one looks at the paper, a quarter turn from the way it comes out.
use crate::collection::Discovery;
use crate::glyphs::GLYPHS;
use crate::lcd::Profiles;
use crate::species::NAMES;
use core::fmt::Write;

pub const DOTS: usize = 384;
/// Lines of the whole receipt.
pub const LINES: usize = 736;

/// A short text.
#[derive(Clone, Copy)]
pub struct Line {
    text: [u8; 24],
    len: usize,
}
impl Line {
    pub const fn new() -> Self {
        Line { text: [0; 24], len: 0 }
    }
}
impl Default for Line {
    fn default() -> Self {
        Self::new()
    }
}
impl Write for Line {
    fn write_str(&mut self, s: &str) -> core::fmt::Result {
        let to = self.text.get_mut(self.len..self.len + s.len()).ok_or(core::fmt::Error)?;
        to.copy_from_slice(s.as_bytes());
        self.len += s.len();
        Ok(())
    }
}
impl core::ops::Deref for Line {
    type Target = str;
    fn deref(&self) -> &str {
        core::str::from_utf8(&self.text[..self.len]).unwrap_or("")
    }
}

/// The four fictional readings, rounded to one decimal.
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

/// The name of a species, 1 to 237. `@` is an E with an acute accent, as in all the texts here.
pub fn name(species: i32, fr: bool) -> &'static str {
    NAMES.get((species - 1) as usize).map_or("", |n| n[fr as usize])
}
/// The name of reading `i`, 0 to 3.
pub fn property(i: usize, fr: bool) -> &'static str {
    [["TETHER", "DRIFT", "PULSE", "UBIQUITY"], ["ANCRAGE", "D@RIVE", "POULS", "UBIQUIT@"]][fr as usize][i]
}
/// Its value, as it is written.
pub fn reading(r: &Readings, i: usize, fr: bool) -> Line {
    let mut s = Line::new();
    let (tenths, unit) = match i {
        0 => (r.anchor as i32, "%"),
        1 => (r.drift, "S"),
        2 => (r.pulse as i32, "HZ"),
        _ => {
            let _ = write!(s, "{}", r.planes);
            return s;
        }
    };
    let sign = if tenths < 0 { "-" } else if i == 1 && tenths > 0 { "+" } else { "" };
    let v = tenths.unsigned_abs();
    let _ = write!(s, "{sign}{}{}{} {unit}", v / 10, if fr { ',' } else { '.' }, v % 10);
    s
}

/// A character's glyph; the comma and the plus sign are not in the game's table.
pub(crate) fn glyph(c: u8) -> &'static [u8; 5] {
    match c {
        b'+' => &[8, 8, 62, 8, 8],
        b',' => &[0, 64, 48, 0, 0],
        b'@' => &GLYPHS[b'E' as usize - 32],
        b'[' => &GLYPHS[b'C' as usize - 32],
        32..=90 => &GLYPHS[c as usize - 32],
        _ => &[0; 5],
    }
}

/// A place on the receipt. `turn`: quarter turns clockwise. `align`: 0 left, 1 middle.
#[derive(Clone, Copy)]
struct Area {
    x: i32,
    y: i32,
    w: i32,
    h: i32,
    turn: i32,
    scale: i32,
    align: i32,
}
const fn area(x: i32, y: i32, w: i32, h: i32, turn: i32, scale: i32, align: i32) -> Area {
    Area { x, y, w, h, turn, scale, align }
}

impl Area {
    /// Its width and height, as what is in it is turned.
    fn size(&self) -> (i32, i32) {
        if self.turn & 1 != 0 { (self.h, self.w) } else { (self.w, self.h) }
    }
    fn dot(&self, out: &mut [u8], u: i32, v: i32) {
        let (x, y) = match self.turn {
            1 => (self.w - 1 - v, u),
            2 => (self.w - 1 - u, self.h - 1 - v),
            3 => (v, self.h - 1 - u),
            _ => (u, v),
        };
        if (0..self.w).contains(&x) && (0..self.h).contains(&y) {
            out[(self.y + y) as usize * LINES + (self.x + x) as usize] = 0;
        }
    }

    /// `slip_text`: as large as `scale` and the place allow, on two lines if `wrap` and it has a space.
    fn text(&self, out: &mut [u8], s: &str, wrap: bool) {
        let s = s.as_bytes();
        let (w, h) = self.size();
        let n = s.len() as i32;
        if n == 0 {
            return;
        }
        let space = s.iter().rposition(|&c| c == b' ').unwrap_or(0) as i32;
        let split = wrap && space != 0 && n * 6 * self.scale > w && h >= 22 * self.scale;
        let rows = 1 + split as i32;
        let longest = if split { space.max(n - space - 1) } else { n };
        let mut scale = self.scale;
        while scale > 1 && (longest * 6 * (scale - 1) >= w || scale * 11 * rows > h) {
            scale -= 1;
        }
        let mut pitch = scale * 6;
        if pitch * longest > w {
            pitch = w / longest;
        }
        let line = 11 * scale;
        for k in 0..rows {
            let start = if k != 0 { space + 1 } else { 0 };
            let count = if split && k == 0 { space } else { n - start };
            let x0 = (w - count * pitch) * self.align / 2;
            let y0 = (h - line * rows) / 2 + k * line + 2 * scale;
            for j in 0..count {
                let c = s[(start + j) as usize];
                for (i, &bits) in glyph(c).iter().enumerate() {
                    let mut bits = bits as u32;
                    if c == b'@' && (i == 2 || i == 3) {
                        bits |= 1 << 8;
                    }
                    if c == b'[' && (1..=3).contains(&i) {
                        bits |= 1 << 9;
                    }
                    let column = i as i32;
                    for r in (0..10).filter(|r| bits & (1 << r) != 0) {
                        // the acute accent above, the cedilla below
                        let yy = match r {
                            8 => if i == 2 { -1 } else { -2 },
                            9 => if i == 1 { 8 } else { 7 },
                            _ => r,
                        };
                        for dx in column * pitch / 6..(column + 1) * pitch / 6 {
                            for dy in 0..scale {
                                self.dot(out, x0 + j * pitch + dx, y0 + yy * scale + dy);
                            }
                        }
                    }
                }
            }
        }
    }

    /// `slip_badge`: a text, white on black if `fresh`.
    fn badge(&self, out: &mut [u8], s: &str, fresh: bool) {
        self.text(out, s, false);
        if fresh {
            for row in out.chunks_exact_mut(LINES).skip(self.y as usize).take(self.h as usize) {
                for v in &mut row[self.x as usize..(self.x + self.w) as usize] {
                    *v = if *v != 0 { 0 } else { 255 };
                }
            }
        }
    }

    /// `slip_rule`: dashes.
    fn rule(&self, out: &mut [u8]) {
        let (w, h) = self.size();
        for i in (0..w).filter(|i| i % 10 < 5) {
            self.dot(out, i, h / 2);
        }
    }

    /// `slip_profiles`: the viewfinder's two graphs, one after the other.
    fn profiles(&self, out: &mut [u8], pr: &Profiles) {
        let (w, h) = self.size();
        let first = (h - 28) * 200 / 356;
        for v in 0..2 {
            let bins: &[u32] = if v != 0 { &pr.rows } else { &pr.cols };
            let n = bins.len() as i32;
            let (start, length) = if v != 0 { (14 + first, h - 28 - first) } else { (0, first) };
            let top = pr.top[v] as i32;
            for (i, column) in GLYPHS[b'X' as usize + v - 32].iter().enumerate() {
                for j in (0..7).filter(|j| column & (1 << j) != 0) {
                    for dx in 0..2 {
                        for dy in 0..2 {
                            self.dot(out, (w - 10) / 2 + 2 * i as i32 + dx, start + 2 * j + dy);
                        }
                    }
                }
            }
            for (i, &bin) in bins.iter().enumerate() {
                let i = i as i32;
                let y = i * length / n;
                let dy = (i + 1) * length / n - y;
                let r = (bin as i32 * ((w - 1) / 2) + top / 2) / top;
                for j in 0..if dy > 1 { dy - 1 } else { dy } {
                    for x in -r..=r {
                        self.dot(out, w / 2 + x, start + 14 + y + j);
                    }
                }
            }
        }
    }

    /// `slip_photo`: the 640 x 480 photograph, cropped in its middle to this place's shape, in the print's greys (10 to 209).
    fn photo(&self, out: &mut [u8], src: &[u8], poll: fn()) {
        let (w, h) = (self.w, self.h);
        let wide = w * 3 >= h * 4;
        let (sw, sh) = if wide { (640, 640 * h / w) } else { (480 * w / h, 480) };
        let (left, top) = ((640 - sw) / 2, (480 - sh) / 2);
        for y in 0..h {
            let sy = ((2 * y + 1) * sh * 128 / h - 128).clamp(0, 479 * 256 - 1);
            let fy = (sy & 255) as u32;
            let row = ((top + (sy >> 8)) * 640 + left) as usize;
            let to = ((self.y + y) as usize * LINES) + self.x as usize;
            for (x, o) in out[to..to + w as usize].iter_mut().enumerate() {
                let sx = ((2 * x as i32 + 1) * sw * 128 / w - 128).clamp(0, 639 * 256 - 1);
                let fx = (sx & 255) as u32;
                let i = row + (sx >> 8) as usize;
                let mix = |i: usize| src[i] as u32 * (256 - fx) + src[i + 1] as u32 * fx;
                let l = (mix(i) * (256 - fy) + mix(i + 640) * fy + 32768) >> 16;
                *o = 10 + ((l * 200) >> 8) as u8;
            }
            if y & 7 == 0 {
                poll();
            }
        }
    }
}

/// The whole receipt into `out` ([`DOTS`] x [`LINES`]). `photo` is the developed 640 x 480 luma; `poll` is called now and then.
#[allow(clippy::too_many_arguments)]
pub fn compose(
    out: &mut [u8],
    photo: &[u8],
    pr: &Profiles,
    r: &Readings,
    species: i32,
    found: Discovery,
    fr: bool,
    poll: fn(),
) {
    out.fill(255);
    area(56, 0, 560, 384, 0, 1, 0).photo(out, photo, poll);
    area(0, 0, 22, 384, 3, 2, 1).text(out, "POCKET DIMENSIONAL 1000", false);
    area(31, 0, 23, 384, 3, 2, 1).text(out, if fr { "RE[U DIMENSIONNEL" } else { "DIMENSIONAL RECEIPT" }, false);
    let mut id = Line::new();
    let _ = write!(id, "DID {species}");
    area(643, 0, 93, 22, 0, 2, 1).text(out, &id, false);
    area(643, 23, 93, 46, 0, 2, 1).text(out, name(species, fr), true);
    area(647, 98, 87, 3, 0, 1, 1).rule(out);
    for i in 0..4 {
        let y = 108 + 74 * i as i32;
        area(647, y, 89, 24, 0, 2, 0).text(out, property(i, fr), false);
        area(643, y + 26, 93, 24, 0, 2, 1).text(out, &reading(r, i, fr), false);
    }
    area(643, 70, 93, 24, 0, 2, 1).badge(out, found.text(fr), found.is_new());
    area(619, 0, 21, 384, 0, 1, 1).profiles(out, pr);
}
