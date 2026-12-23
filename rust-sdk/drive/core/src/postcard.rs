//! A postcard of the drive for the printer: 384 dots across, greys, 0 black to 255 white.
use crate::city::{GROUND, MASK, NAMES};
use crate::game::{Game, TRAIL};
use crate::map;
use crate::palette::Rgb;
use crate::{HEIGHT, Pixels, WIDTH};
use core::convert::Infallible;
use core::fmt::Write;
use embedded_graphics::mono_font::ascii::{FONT_9X15, FONT_10X20};
use embedded_graphics::mono_font::{MonoFont, MonoTextStyle};
use embedded_graphics::pixelcolor::Gray8;
use embedded_graphics::prelude::*;
use embedded_graphics::text::{Alignment, Text};

pub const DOTS: i32 = 384;
pub const LINES: usize = 500;

struct Paper<'a>(&'a mut dyn FnMut(i32, i32, u8));
impl OriginDimensions for Paper<'_> {
    fn size(&self) -> Size {
        Size::new(DOTS as u32, LINES as u32)
    }
}
impl DrawTarget for Paper<'_> {
    type Color = Gray8;
    type Error = Infallible;
    fn draw_iter<I: IntoIterator<Item = Pixel<Gray8>>>(&mut self, pixels: I) -> Result<(), Infallible> {
        for Pixel(p, c) in pixels {
            (self.0)(p.x, p.y, c.luma());
        }
        Ok(())
    }
}
fn text(p: &mut Paper, s: &str, x: i32, y: i32, font: &MonoFont, a: Alignment) {
    let _ = Text::with_alignment(s, Point::new(x, y), MonoTextStyle::new(font, Gray8::BLACK), a).draw(p);
}

/// Composes the card on white paper: the view in `picture` with its palette, the way driven, and how far. `set(x, y, grey)`.
pub fn compose(g: &Game, picture: &Pixels, palette: &[Rgb; 256], set: &mut dyn FnMut(i32, i32, u8)) {
    // the picture, 6/5 of its size but for the borders, light enough for a print head
    let mut grey = [0u8; 256];
    for (g, c) in grey.iter_mut().zip(palette) {
        let y = (77 * c.0 as i32 + 150 * c.1 as i32 + 29 * c.2 as i32) >> 8;
        *g = (50 + y * 205 / 255) as u8;
    }
    let (w, h) = (364, 276);
    let (x0, y0) = (10, 8);
    for y in -2..h + 2 {
        for x in -2..w + 2 {
            let inside = (0..w).contains(&x) && (0..h).contains(&y);
            let c = if inside {
                let (px, py) = (x * WIDTH as i32 / w, y * HEIGHT as i32 / h);
                grey[picture[(py * WIDTH as i32 + px) as usize] as usize]
            } else {
                0
            };
            set(x0 + x, y0 + y, c);
        }
    }
    let p = &mut Paper(set);
    text(p, "GREETINGS FROM MY", 200, 318, &FONT_10X20, Alignment::Left);
    text(p, "SUNDAY DRIVE", 200, 340, &FONT_10X20, Alignment::Left);
    let mut l = crate::hud::Line::new();
    let _ = write!(l, "{}.{} km", g.car.driven / 1000, g.car.driven / 100 % 10);
    text(p, l.str(), 200, 372, &FONT_10X20, Alignment::Left);
    if g.delivered > 0 {
        let mut l = crate::hud::Line::new();
        let _ = write!(l, "{} parcel{}", g.delivered, if g.delivered == 1 { "" } else { "s" });
        text(p, l.str(), 200, 394, &FONT_10X20, Alignment::Left);
    }
    let mut l = crate::hud::Line::new();
    let m = g.minutes();
    let _ = write!(l, "at {:02}:{:02}", m / 60, m % 60);
    text(p, l.str(), 200, 430, &FONT_9X15, Alignment::Left);
    text(p, NAMES[g.sign.0 as usize], 200, 448, &FONT_9X15, Alignment::Left);

    // the town, five dots to the tile, and the way driven
    let (mx, my) = (14, 304);
    let set = &mut *p.0;
    for t in 0..map::TILES * map::TILES {
        let (tx, tz) = (t % 32, t / 32);
        let (x, y) = (mx + tx * 5, my + (31 - tz) * 5);
        for dy in 0..5 {
            for dx in 0..5 {
                if GROUND[t as usize] == 3 {
                    set(x + dx, y + dy, 215);
                }
                let m = MASK[t as usize] & 15;
                let road = m != 0 && (dx == 2 && dy == 2 || dx == 2 && (dy < 2 && m & 1 != 0 || dy > 2 && m & 4 != 0) || dy == 2 && (dx > 2 && m & 2 != 0 || dx < 2 && m & 8 != 0));
                if road {
                    set(x + dx, y + dy, 150);
                }
            }
        }
    }
    let mut dot = |x: i32, y: i32, r: i32| {
        for dy in -r..=r {
            for dx in -r..=r {
                set(x + dx, y + dy, 0);
            }
        }
    };
    let n = g.trail_len.min(TRAIL);
    let first = g.trail_len - n;
    // points are 4 m; 32 m are 5 dots
    let at = |i: usize| (mx + g.trail[i % TRAIL][0] as i32 * 5 / 8, my + 159 - g.trail[i % TRAIL][1] as i32 * 5 / 8);
    for i in first..g.trail_len {
        let (x, y) = at(i);
        dot(x, y, 1);
        if i > first {
            let (px, py) = at(i - 1);
            dot((x + px) / 2, (y + py) / 2, 1);
        }
    }
    dot(mx + (g.car.x >> 16) * 5 / 32, my + 159 - (g.car.z >> 16) * 5 / 32, 3);
    for i in -2..162 {
        for (x, y) in [(mx + i, my - 2), (mx + i, my + 161), (mx - 2, my + i), (mx + 161, my + i)] {
            set(x, y, 0);
        }
    }
}
