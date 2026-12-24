//! The keys as icons, to use on screen and on paper instead of their names: see [`bits`](self) for the pictures and the markers.
//!
//! ```ignore
//! use apx::keyicon::{self, Icon, IconSize};
//! // A line with keys in it, its top left at (6, 200), in any mono font; returns where it ends.
//! keyicon::text(&mut board.frame, "📷 save   ⎙ print", Point::new(6, 200), &FONT_6X10, Idx(1));
//! keyicon::text_center(&mut board.frame, "↩ menu", 160, 200, &FONT_7X13, Idx(1));
//! // One icon by itself, its top left at (10, 10).
//! keyicon::draw(&mut board.frame, Icon::Back, IconSize::Large, Point::new(10, 10), Idx(1));
//! ```
//!
//! Nothing here is linked into a program that does not use it.
mod bits;

pub use bits::*;

use crate::keys::Key;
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

/// One icon, its top left at `at`. Only its lit pixels are drawn.
pub fn draw<D: DrawTarget>(target: &mut D, icon: Icon, size: IconSize, at: Point, colour: D::Color) {
    let pixels = icon.rows(size).iter().enumerate().flat_map(|(y, &row)| {
        (0..size.side()).filter(move |x| row >> x & 1 != 0).map(move |x| Pixel(at + Point::new(x, y as i32), colour))
    });
    let _ = target.draw_iter(pixels);
}

/// The width of a line with markers in it.
pub fn text_width(s: &str, font: &MonoFont) -> i32 {
    width(s, (font.character_size.width + font.character_spacing) as i32, size_for(font))
}

/// A line with markers in it, the top left of its letters at `at`. Returns the x where it ends.
pub fn text<D: DrawTarget>(target: &mut D, s: &str, at: Point, font: &MonoFont, colour: D::Color) -> i32 {
    let size = size_for(font);
    let advance = (font.character_size.width + font.character_spacing) as i32;
    let style = MonoTextStyle::new(font, colour);
    let icon_y = top(at.y, font.character_size.height as i32, size);
    layout(s, at.x, advance, size, |piece| match piece {
        Piece::Text(run, x) => {
            let _ = Text::with_baseline(run, Point::new(x, at.y), style, Baseline::Top).draw(target);
        }
        Piece::Key(icon, x) => draw(target, icon, size, Point::new(x, icon_y), colour),
    })
}

/// The same, centred on `cx`.
pub fn text_center<D: DrawTarget>(target: &mut D, s: &str, cx: i32, y: i32, font: &MonoFont, colour: D::Color) {
    text(target, s, Point::new(cx - text_width(s, font) / 2, y), font, colour);
}
