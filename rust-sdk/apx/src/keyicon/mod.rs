//! The keys as icons, to use on screen and on paper instead of their names: see [`bits`](self) for the pictures and the markers.
//!
//! ```ignore
//! use apx::keyicon::{self, Icon, IconSize};
//! // A line with keys in it, its top left at (6, 200), in any mono font; returns where it ends.
//! keyicon::text(&mut board.frame, "📷 save   ⎙ print", Point::new(6, 200), &FONT_6X10, Idx(1));
//! keyicon::text_center(&mut board.frame, "↩ menu", 160, 200, &FONT_7X13, Idx(1));
//! // Smoothed, with two palette entries for the shades between the icon's colour and what is behind it.
//! let shades = keyicon::palette_shades(&mut palette, 240, BACKGROUND, TEXT);
//! keyicon::text_shaded(&mut board.frame, "↩ menu", Point::new(6, 220), &FONT_6X10, shades);
//! // One icon by itself, its top left at (10, 10).
//! keyicon::draw(&mut board.frame, Icon::Back, IconSize::Large, Point::new(10, 10), Idx(1));
//! ```
//!
//! Nothing here is linked into a program that does not use it.
mod bits;

pub use bits::*;

use crate::{
    display::{Idx, Palette, Rgb},
    keys::Key,
};
use embedded_graphics::{
    mono_font::{MonoFont, MonoTextStyle},
    prelude::*,
    text::{Baseline, Text},
};

impl From<Key> for Icon {
    fn from(key: Key) -> Icon {
        match key {
            Key::Up => Icon::Up,
            Key::Down => Icon::Down,
            Key::Back => Icon::Back,
            Key::M => Icon::M,
            Key::Shutter => Icon::Shutter,
            Key::Print => Icon::Print,
            Key::Power => Icon::Power,
        }
    }
}

/// The size that goes with a font: large from 10x20 up.
pub fn size_for(font: &MonoFont) -> IconSize {
    if font.character_size.height >= 20 { IconSize::Large } else { IconSize::Small }
}

/// Colours for the levels 1, 2 and 3 of [`Icon::shades`].
pub type Shades<C> = [C; 3];

/// Sets the palette's entries `first` and `first + 1` to the two shades between `behind` and the colour of entry `colour`.
pub fn palette_shades(palette: &mut Palette, first: u8, behind: u8, colour: u8) -> Shades<Idx> {
    let (a, b) = (palette.get(behind), palette.get(colour));
    palette.set(first, Rgb::mix(a, b, 85));
    palette.set(first + 1, Rgb::mix(a, b, 171));
    [Idx(first), Idx(first + 1), Idx(colour)]
}

/// One icon, its top left at `at`, smoothed: `shades` are its colour and the two between it and what lies behind.
pub fn draw_shaded<D: DrawTarget>(target: &mut D, icon: Icon, size: IconSize, at: Point, shades: Shades<D::Color>) {
    let side = size.side();
    let mut picture = [0u8; 21 * 21];
    icon.shades(size, 0, 0, |x, y, level| picture[(y * side + x) as usize] = level);
    let pixels = (0..side * side).filter_map(|i| {
        let level = picture[i as usize];
        (level != 0).then(|| Pixel(at + Point::new(i % side, i / side), shades[level as usize - 1]))
    });
    let _ = target.draw_iter(pixels);
}

/// One icon for over a picture: the disc opaque and the symbol solid on it. `ramp` goes from the symbol's colour to the disc's,
/// with the two in between. The disc's edge is not smoothed here (a program that can read its picture blends it: [`Icon::pixels`]).
pub fn draw_solid<D: DrawTarget>(target: &mut D, icon: Icon, size: IconSize, at: Point, ramp: [D::Color; 4]) {
    let side = size.side();
    let mut picture = [0u8; 21 * 21];
    icon.pixels(size, 0, 0, |x, y, cover, light| {
        if cover >= 2 {
            picture[(y * side + x) as usize] = 1 + if cover == 3 { light } else { 3 };
        }
    });
    let pixels = (0..side * side).filter_map(|i| {
        let level = picture[i as usize];
        (level != 0).then(|| Pixel(at + Point::new(i % side, i / side), ramp[level as usize - 1]))
    });
    let _ = target.draw_iter(pixels);
}

/// One icon in one colour, without smoothing: for paper, and where the palette has no room.
pub fn draw<D: DrawTarget>(target: &mut D, icon: Icon, size: IconSize, at: Point, colour: D::Color) {
    let side = size.side();
    let mut picture = [false; 21 * 21];
    icon.dots(size, 0, 0, |x, y| picture[(y * side + x) as usize] = true);
    let pixels = (0..side * side).filter(|&i| picture[i as usize]).map(|i| Pixel(at + Point::new(i % side, i / side), colour));
    let _ = target.draw_iter(pixels);
}

/// The width of a line with markers in it.
pub fn text_width(s: &str, font: &MonoFont) -> i32 {
    width(s, (font.character_size.width + font.character_spacing) as i32, size_for(font))
}

fn line<D: DrawTarget>(target: &mut D, s: &str, at: Point, font: &MonoFont, colour: D::Color, shades: Option<Shades<D::Color>>) -> i32 {
    let size = size_for(font);
    let advance = (font.character_size.width + font.character_spacing) as i32;
    let style = MonoTextStyle::new(font, colour);
    let icon_y = top(at.y, font.character_size.height as i32, size);
    layout(s, at.x, advance, size, |piece| match piece {
        Piece::Text(run, x) => {
            let _ = Text::with_baseline(run, Point::new(x, at.y), style, Baseline::Top).draw(target);
        }
        Piece::Key(icon, x) => match shades {
            Some(shades) => draw_shaded(target, icon, size, Point::new(x, icon_y), shades),
            None => draw(target, icon, size, Point::new(x, icon_y), colour),
        },
    })
}

/// A line with markers in it, the top left of its letters at `at`. Returns the x where it ends.
pub fn text<D: DrawTarget>(target: &mut D, s: &str, at: Point, font: &MonoFont, colour: D::Color) -> i32 {
    line(target, s, at, font, colour, None)
}

/// The same, centred on `cx`.
pub fn text_center<D: DrawTarget>(target: &mut D, s: &str, cx: i32, y: i32, font: &MonoFont, colour: D::Color) {
    text(target, s, Point::new(cx - text_width(s, font) / 2, y), font, colour);
}

/// [`text`] with smoothed icons; the letters are in the last of the shades.
pub fn text_shaded<D: DrawTarget>(target: &mut D, s: &str, at: Point, font: &MonoFont, shades: Shades<D::Color>) -> i32 {
    line(target, s, at, font, shades[2], Some(shades))
}

/// The same, centred on `cx`.
pub fn text_center_shaded<D: DrawTarget>(target: &mut D, s: &str, cx: i32, y: i32, font: &MonoFont, shades: Shades<D::Color>) {
    text_shaded(target, s, Point::new(cx - text_width(s, font) / 2, y), font, shades);
}
