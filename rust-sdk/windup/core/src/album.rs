//! What is kept beside the game: the ground's tiles, the letters as rows of bits, and the player's pictures, small and in colour for the roofs of the town,
//! larger and grey for the paper. The image gives it its memory.
use crate::keyicon::{self, Icon, IconSize, Piece};
use crate::palette::{BLACK, CUBE, ICON_INKS, ICON_SHADES, RUG3, cube};
use crate::tiles::{Tile, Tiles, paint_all};
use crate::town::tile;
use crate::{HEIGHT, Pixels, WIDTH, hud};
use core::convert::Infallible;
use embedded_graphics::mono_font::MonoTextStyle;
use embedded_graphics::pixelcolor::Gray8;
use embedded_graphics::prelude::*;
use embedded_graphics::text::{Baseline, Text};

/// A picture for a roof, palette indices.
pub const SMALL_W: usize = 48;
pub const SMALL_H: usize = 36;
/// A picture for the paper, greys.
pub const PRINT_W: usize = 144;
pub const PRINT_H: usize = 108;
/// Pictures that can hang in the town at a time.
pub const HUNG: usize = 4;
/// The slot of the portrait, after those.
pub const PORTRAIT: usize = HUNG;

/// A key's icon: a disc in the letters' colour with a black symbol. Smoothed on a card, for the colours that have their shades.
fn key(b: &mut Pixels, icon: Icon, x: i32, y: i32, ink: u8) {
    let shades = ICON_INKS.iter().position(|&c| c == ink).map(|i| ICON_SHADES + 4 * i as u8);
    icon.pixels(IconSize::Small, x, y, |x, y, cover, light| {
        if (x as u32) < WIDTH as u32 && (y as u32) < HEIGHT as u32 {
            let p = &mut b[y as usize * WIDTH + x as usize];
            *p = match (shades, cover, light) {
                (_, 3, 3) => ink,
                (_, 3, 0) => BLACK,
                // the edges of the symbol
                (Some(first), 3, _) => first + 1 + light,
                // the edge of the disc
                (Some(first), _, _) if *p == RUG3 => first + cover - 1,
                (_, 2.., 2..) => ink,
                (_, 2.., _) => BLACK,
                _ => *p,
            };
        }
    });
}

/// From the space on: Latin 1, for the French accents.
const CHARS: usize = 224;
pub struct Album {
    bold: [[u16; 13]; CHARS],
    big: [[u16; 20]; CHARS],
    pub(crate) tiles: Tiles,
    pub small: [[u8; SMALL_W * SMALL_H]; HUNG + 1],
    pub print: [[u8; PRINT_W * PRINT_H]; HUNG + 1],
    /// Pictures hung since power-on; the last four are to be seen.
    pub hung: usize,
    pub portrait: bool,
}

struct Rows<'a>(&'a mut [u16]);
impl OriginDimensions for Rows<'_> {
    fn size(&self) -> Size {
        Size::new(16, 20)
    }
}
impl DrawTarget for Rows<'_> {
    type Color = Gray8;
    type Error = Infallible;
    fn draw_iter<I: IntoIterator<Item = Pixel<Gray8>>>(&mut self, pixels: I) -> Result<(), Infallible> {
        for Pixel(p, _) in pixels {
            if let Some(r) = self.0.get_mut(p.y as usize) {
                *r |= 0x8000 >> (p.x & 15);
            }
        }
        Ok(())
    }
}

impl Album {
    pub const fn new() -> Self {
        Album {
            bold: [[0; 13]; CHARS],
            big: [[0; 20]; CHARS],
            tiles: [const { Tile([0; 1028]) }; tile::COUNT],
            small: [[0; SMALL_W * SMALL_H]; HUNG + 1],
            print: [[255; PRINT_W * PRINT_H]; HUNG + 1],
            hung: 0,
            portrait: false,
        }
    }
    /// Empty, with its letters. To be called before anything else: its memory may hold anything.
    pub fn open(&mut self) {
        self.bold.as_flattened_mut().fill(0);
        self.big.as_flattened_mut().fill(0);
        (self.hung, self.portrait) = (0, false);
        paint_all(&mut self.tiles);
        for i in 0..CHARS {
            let mut c = [0; 4];
            let s = char::from(32 + i as u8).encode_utf8(&mut c);
            for (rows, font) in [(&mut self.bold[i][..], &hud::BOLD), (&mut self.big[i][..], &hud::BIG)] {
                let _ = Text::with_baseline(s, Point::zero(), MonoTextStyle::new(font, Gray8::new(1)), Baseline::Top).draw(&mut Rows(rows));
            }
        }
    }
    /// Latin 1 text, 7 x 13 or 10 x 20.
    /// A key's marker (`keyicon`) is drawn as the key's icon.
    pub fn text(&self, b: &mut Pixels, s: &str, x: i32, y: i32, big: bool, colour: u8) {
        let height = if big { 20 } else { 13 };
        keyicon::layout(s, x, if big { 10 } else { 7 }, IconSize::Small, |piece| match piece {
            Piece::Text(run, x) => self.letters(run, x, y, big, &mut |x, y| {
                if (x as u32) < WIDTH as u32 && (y as u32) < HEIGHT as u32 {
                    b[y as usize * WIDTH + x as usize] = colour;
                }
            }),
            // no shadow under an icon: it would muddy its edge
            Piece::Key(_, _) if colour == BLACK => {}
            Piece::Key(icon, x) => key(b, icon, x, keyicon::top(y, height, IconSize::Small), colour),
        });
    }
    /// The same, dot by dot.
    #[inline]
    pub fn letters(&self, s: &str, x: i32, y: i32, big: bool, dot: &mut impl FnMut(i32, i32)) {
        let mut x = x;
        for c in s.chars() {
            let i = Some((c as usize).wrapping_sub(32)).filter(|&i| i < CHARS).unwrap_or(0);
            let rows: &[u16] = if big { &self.big[i] } else { &self.bold[i] };
            for (r, &bits) in rows.iter().enumerate() {
                let (yy, mut bits, mut xx) = (y + r as i32, bits, x);
                while bits != 0 {
                    if bits & 0x8000 != 0 {
                        dot(xx, yy);
                    }
                    bits <<= 1;
                    xx += 1;
                }
            }
            x += if big { 10 } else { 7 };
        }
    }
    /// How many pictures are to be seen in the town.
    pub fn seen(&self) -> usize {
        self.hung.min(HUNG)
    }
    /// Keeps the middle, 288 x 216, of a 320 x 240 NV21 picture (brightness; V, U pairs) in a slot.
    pub fn keep(&mut self, slot: usize, luma: &[u8], chroma: &[u8]) {
        const X: usize = (WIDTH - 288) / 2;
        const Y: usize = (HEIGHT - 216) / 2;
        // the contrast: the darkest and the brightest 2 % are let go
        let mut count = [0u32; 256];
        for y in (Y..Y + 216).step_by(3) {
            for x in (X..X + 288).step_by(3) {
                count[luma[y * WIDTH + x] as usize] += 1;
            }
        }
        let cut = 96 * 72 / 50;
        let find = |back: bool| {
            let mut n = 0;
            for i in 0..256 {
                let v = if back { 255 - i } else { i };
                n += count[v];
                if n > cut {
                    return v as i32;
                }
            }
            0
        };
        let (low, high) = (find(false), find(true));
        // no more than three times the contrast: a dark room stays one
        let gain = (255 << 8) / (high - low).max(85);
        let clear = |v: i32| (((v - low) * gain) >> 8).clamp(0, 255);
        for y in 0..PRINT_H {
            for x in 0..PRINT_W {
                let i = (Y + 2 * y) * WIDTH + X + 2 * x;
                let v = luma[i] as i32 + luma[i + 1] as i32 + luma[i + WIDTH] as i32 + luma[i + WIDTH + 1] as i32;
                self.print[slot][y * PRINT_W + x] = clear(v >> 2) as u8;
            }
        }
        const DITHER: [i32; 16] = [0, 8, 2, 10, 12, 4, 14, 6, 3, 11, 1, 9, 15, 7, 13, 5];
        for y in 0..SMALL_H {
            for x in 0..SMALL_W {
                let mut l = 0;
                for r in 0..3 {
                    for c in 0..3 {
                        l += self.print[slot][(3 * y + r) * PRINT_W + 3 * x + c] as i32;
                    }
                }
                let i = (Y / 2 + 3 * y + 1) * WIDTH + (X + 6 * x + 2) / 2 * 2;
                let (v, u) = (chroma[i] as i32 - 128, chroma[i + 1] as i32 - 128);
                let l = l / 9 + DITHER[(y & 3) * 4 + (x & 3)] * 3 - 22;
                let rgb = [l + ((359 * v) >> 8), l - ((88 * u + 183 * v) >> 8), l + ((454 * u) >> 8)];
                self.small[slot][y * SMALL_W + x] = CUBE + cube(rgb);
            }
        }
    }
    /// Draws a small picture into the rectangle, cut off at row `bottom`.
    pub fn show(&self, b: &mut Pixels, slot: usize, l: i32, t: i32, r: i32, u: i32, bottom: i32) {
        if r - l < 8 || u - t < 6 {
            return;
        }
        let (dx, dy) = (((SMALL_W as i32) << 16) / (r - l), ((SMALL_H as i32) << 16) / (u - t));
        let (x0, x1) = (l.max(0), r.min(WIDTH as i32));
        for y in t.max(0)..u.min(bottom) {
            let row = &self.small[slot][(((y - t) * dy) >> 16) as usize * SMALL_W..][..SMALL_W];
            let mut fx = (x0 - l) * dx;
            for x in x0..x1 {
                b[y as usize * WIDTH + x as usize] = row[((fx >> 16) as usize).min(SMALL_W - 1)];
                fx += dx;
            }
        }
    }
}
impl Default for Album {
    fn default() -> Self {
        Self::new()
    }
}
