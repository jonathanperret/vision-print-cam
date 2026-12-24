//! Smoothed drawing in the indexed picture. The palette is 32 ramps of 8 shades, each from one colour to another, so the edge of a shape
//! is a shade of the right ramp. What lies below (the background or the highlight) is read from the picture, so shapes can slide.
use crate::font::{Font, SMALL};
use alloc::string::String;
use apx::display::{Frame, HEIGHT, Palette, Rgb, WIDTH};
use apx::keyicon::{Icon, IconSize};

const BG: Rgb = Rgb::new(16, 19, 30);
const SEL: Rgb = Rgb::new(44, 53, 84);
const TEXT: Rgb = Rgb::new(240, 243, 250);
const DIM: Rgb = Rgb::new(138, 148, 176);
const ACCENT: Rgb = Rgb::new(255, 176, 64);
const TILES: [Rgb; 8] = [
    Rgb::new(236, 88, 84), Rgb::new(240, 138, 48), Rgb::new(214, 168, 32), Rgb::new(70, 178, 98),
    Rgb::new(36, 168, 178), Rgb::new(72, 134, 240), Rgb::new(142, 104, 236), Rgb::new(222, 88, 168),
];

/// A colour to draw in: the ramp over the background, and the one over the highlight.
#[derive(Clone, Copy)]
pub struct Ink(u8, u8);
pub const HIGHLIGHT: Ink = Ink(0, 0);
pub const WHITE: Ink = Ink(1, 2);
pub const GREY: Ink = Ink(3, 4);
pub const ORANGE: Ink = Ink(29, 30);
pub const fn tile(n: u8) -> Ink {
    Ink(5 + n % 8, 13 + n % 8)
}
/// White on a tile.
pub const fn on_tile(n: u8) -> Ink {
    Ink(21 + n % 8, 21 + n % 8)
}

pub fn palette() -> Palette {
    let mut p = Palette::black();
    let mut ramp = |n: usize, a: Rgb, b: Rgb| {
        for i in 0..8 {
            p.set((n * 8 + i) as u8, Rgb::mix(a, b, i as u32 * 256 / 7));
        }
    };
    ramp(0, BG, SEL);
    for (n, c) in [(1, TEXT), (3, DIM), (29, ACCENT)] {
        ramp(n, BG, c);
        ramp(n + 1, SEL, c);
    }
    for (n, c) in TILES.into_iter().enumerate() {
        ramp(5 + n, BG, c);
        ramp(13 + n, SEL, c);
        ramp(21 + n, c, Rgb::new(255, 255, 255));
    }
    p
}

fn blend(px: &mut u8, ink: Ink, level: u8) {
    if level != 0 {
        *px = if (4..8).contains(px) { ink.1 } else { ink.0 } * 8 + level;
    }
}

pub fn clear(f: &mut Frame) {
    f.pixels_mut().fill(0);
}

/// A filled rectangle with round corners of radius `r`.
pub fn round_rect(f: &mut Frame, x: i32, y: i32, w: i32, h: i32, r: i32, ink: Ink) {
    let px = f.pixels_mut();
    for j in y.max(0)..(y + h).min(HEIGHT as i32) {
        // Twice the distance into the corner's square, from the middle of the pixel.
        let dy = (2 * (y + r - j) - 1).max(2 * (j - (y + h - r)) + 1).max(0);
        let row = &mut px[j as usize * WIDTH..][..WIDTH];
        // All but the corners at once (a full shade is the same colour over the background and over the highlight).
        let r = if dy == 0 { 0 } else { r };
        row[(x + r).max(0) as usize..(x + w - r).min(WIDTH as i32) as usize].fill(ink.0 * 8 + 7);
        for i in (x.max(0)..x + r).chain(x + w - r..(x + w).min(WIDTH as i32)) {
            let dx = (2 * (x + r - i) - 1).max(2 * (i - (x + w - r)) + 1).max(0);
            let level = if dx == 0 || dy == 0 {
                7
            } else {
                // Coverage from the distance to the arc: (r^2 - d^2) / 2r is close to r - d near the edge.
                ((4 * r * r - dx * dx - dy * dy) * 7 / (8 * r) + 3).clamp(0, 7)
            };
            blend(&mut row[i as usize], ink, level as u8);
        }
    }
}

/// The letters from À to ÿ, without what the font does not have.
static PLAIN: &[u8; 64] = b"AAAAAAACEEEEIIIIDNOOOOOxOUUUUYTsaaaaaaaceeeeiiiidnooooo/ouuuuyty";

/// The font has ASCII only: an accented letter loses its accent, anything else shows as `?`.
fn plain(c: char) -> u8 {
    match c as u32 {
        n @ 0..128 => n as u8,
        n @ 0xc0..0x100 => PLAIN[n as usize - 0xc0],
        0x152 => b'O',
        0x153 => b'o',
        0x2019 => b'\'',
        _ => b'?',
    }
}

/// The letter for a program's tile.
pub fn initial(name: &str) -> String {
    let c = plain(name.chars().next().unwrap_or('?')).to_ascii_uppercase();
    String::from(if c.is_ascii_alphanumeric() { c as char } else { '?' })
}

fn index(font: &Font, c: char) -> usize {
    let c = plain(c);
    (c.wrapping_sub(font.first) as usize).min(font.glyphs.len() - 1)
}

/// Without the accents that come as characters of their own, after the letter.
fn letters(s: &str) -> impl Iterator<Item = char> + '_ {
    s.chars().filter(|c| !('\u{300}'..='\u{36f}').contains(c))
}

pub fn width(font: &Font, s: &str) -> i32 {
    letters(s).map(|c| font.glyphs[index(font, c)].advance as i32).sum()
}

pub fn text(f: &mut Frame, font: &Font, s: &str, mut x: i32, y: i32, ink: Ink) {
    let px = f.pixels_mut();
    for c in letters(s) {
        let g = &font.glyphs[index(font, c)];
        let stride = (g.w as usize).div_ceil(2);
        let left = x + g.x as i32;
        // A letter that does not fit across is left out.
        if stride > 0 && left >= 0 && left + g.w as i32 <= WIDTH as i32 {
            let rows = font.bits[g.at as usize..][..stride * g.h as usize].chunks_exact(stride);
            for (j, bits) in rows.enumerate() {
                let yy = y + g.y as i32 + j as i32;
                if !(0..HEIGHT as i32).contains(&yy) {
                    continue;
                }
                let row = &mut px[yy as usize * WIDTH + left as usize..][..g.w as usize];
                for (two, &b) in row.chunks_mut(2).zip(bits) {
                    if b != 0 {
                        blend(&mut two[0], ink, b & 7);
                        if let Some(second) = two.get_mut(1) {
                            blend(second, ink, b >> 4);
                        }
                    }
                }
            }
        }
        x += g.advance as i32;
    }
}

/// Up to `right`: what does not fit is replaced by three dots.
pub fn text_within(f: &mut Frame, font: &Font, s: &str, x: i32, y: i32, right: i32, ink: Ink) {
    if x + width(font, s) <= right {
        return text(f, font, s, x, y, ink);
    }
    let room = right - x - width(font, "...");
    let mut end = s.len();
    while end > 0 && width(font, &s[..end]) > room {
        end = s[..end].char_indices().next_back().map_or(0, |(at, _)| at);
    }
    let start = s[..end].trim_end();
    text(f, font, start, x, y, ink);
    text(f, font, "...", x + width(font, start), y, ink);
}

pub fn centred(f: &mut Frame, font: &Font, s: &str, y: i32, ink: Ink) {
    text(f, font, s, (WIDTH as i32 - width(font, s)) / 2, y, ink);
}

/// A key's icon and the words that go with it, centred: "(SHUTTER) to start". The icon stands on the middle of the small letters.
pub fn key_hint(f: &mut Frame, icon: Icon, words: &str, y: i32, ink: Ink) {
    let size = IconSize::Small;
    let x = (WIDTH as i32 - size.advance() - width(&SMALL, words)) / 2;
    let px = f.pixels_mut();
    icon.shades(size, x, y + 1, |x, y, level| {
        blend(&mut px[y as usize * WIDTH + x as usize], ink, (level * 7 / 3) as u8);
    });
    text(f, &SMALL, words, x + size.advance(), y, ink);
}

/// Clears whole lines, to cut off what scrolled out of the list.
pub fn clear_lines(f: &mut Frame, from: usize, to: usize) {
    f.pixels_mut()[from * WIDTH..to * WIDTH].fill(0);
}
