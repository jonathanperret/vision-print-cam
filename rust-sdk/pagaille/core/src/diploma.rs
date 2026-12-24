//! The diploma for the printer: 384 dots across, greys, 0 black to 255 white.
use crate::game::{Game, Mode, Screen};
use crate::hud::{clock, nth};
use crate::palette::Rgb;
use crate::vehicles::KINDS;
use core::convert::Infallible;
use drive_core::hud::Line;
use drive_core::{HEIGHT, Pixels, WIDTH};
use core::fmt::Write;
use embedded_graphics::mono_font::iso_8859_1::{FONT_9X15, FONT_9X18_BOLD, FONT_10X20};
use embedded_graphics::mono_font::{MonoFont, MonoTextStyle};
use embedded_graphics::pixelcolor::Gray8;
use embedded_graphics::prelude::*;
use embedded_graphics::text::{Alignment, Text};

pub const DOTS: i32 = 384;
/// All that `apx`'s page holds.
pub const LINES: usize = 512;

struct Paper<'a> {
    set: &'a mut dyn FnMut(i32, i32, u8),
    /// Twice the size, from this row on.
    double: Option<(i32, i32)>,
}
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
            match self.double {
                None => (self.set)(p.x, p.y, c.luma()),
                Some((x, y)) => {
                    for (dx, dy) in [(0, 0), (1, 0), (0, 1), (1, 1)] {
                        (self.set)(x + p.x * 2 + dx, y + p.y * 2 + dy, c.luma());
                    }
                }
            }
        }
        Ok(())
    }
}
fn text(p: &mut Paper, s: &str, y: i32, font: &MonoFont) {
    let _ = Text::with_alignment(s, Point::new(DOTS / 2, y), MonoTextStyle::new(font, Gray8::BLACK), Alignment::Center).draw(p);
}
fn twice(p: &mut Paper, s: &str, y: i32) {
    p.double = Some((DOTS / 2, y));
    let _ = Text::with_alignment(s, Point::zero(), MonoTextStyle::new(&FONT_10X20, Gray8::BLACK), Alignment::Center).draw(p);
    p.double = None;
}

/// Composes the diploma on white paper; `picture`: the view, with its palette. `set(x, y, grey)`.
pub fn compose(g: &Game, picture: &Pixels, palette: &[Rgb; 256], set: &mut dyn FnMut(i32, i32, u8)) {
    let mut grey = [0u8; 256];
    for (g, c) in grey.iter_mut().zip(palette) {
        let y = (77 * c.0 as i32 + 150 * c.1 as i32 + 29 * c.2 as i32) >> 8;
        *g = (46 + y * 209 / 255) as u8; // light enough for a print head
    }
    // a frame of flags
    let last = LINES as i32 - 1;
    for y in 0..=last {
        for x in 0..DOTS {
            let edge = x.min(DOTS - 1 - x).min(y).min(last - y);
            if edge < 12 && (x / 6 + y / 6) % 2 == 0 || (15..17).contains(&edge) {
                set(x, y, 0);
            }
        }
    }
    let p = &mut Paper { set, double: None };
    twice(p, "DIPLÔME", 50);
    text(p, "de LA GRANDE PAGAILLE", 76, &FONT_9X18_BOLD);
    let (w, h, x0, y0) = (304, 228, 40, 88);
    for y in -2..h + 2 {
        for x in -2..w + 2 {
            let inside = (0..w).contains(&x) && (0..h).contains(&y);
            let c = if inside { grey[picture[(y * HEIGHT as i32 / h * WIDTH as i32 + x * WIDTH as i32 / w) as usize] as usize] } else { 0 };
            (p.set)(x0 + x, y0 + y, c);
        }
    }
    let r = &g.race.racers[0];
    let cup = g.mode == Mode::Cup && g.table;
    let place = if cup { g.standing().iter().position(|&i| i == 0).unwrap_or(0) } else { g.order.iter().position(|&i| i == 0).unwrap_or(0) };
    // from the pause: one for giving up
    let gone = g.screen == Screen::Pause;
    let mut l = Line::new();
    if gone {
        let _ = write!(l, "D'ABANDON");
    } else if g.race.count == 1 {
        let _ = write!(l, "{}", clock(r.finish.unwrap_or(0)).str());
    } else {
        let _ = write!(l, "{} SUR 6", nth(place));
    }
    twice(p, l.str(), 360);
    if cup {
        let mut l = Line::new();
        let _ = write!(l, "à la Coupe du Jambon, {} points", g.points[0]);
        text(p, l.str(), 386, &FONT_9X15);
    } else {
        text(p, g.now().name, 386, &FONT_10X20);
        let mut l = Line::new();
        let _ = write!(l, "dans {}", KINDS[r.kind as usize].name);
        text(p, l.str(), 406, &FONT_9X15);
        let mut l = Line::new();
        if gone {
            let _ = write!(l, "après {} s d'efforts", g.race.time / 64);
        } else {
            let _ = write!(l, "meilleur tour {}", clock(r.best).str());
        }
        text(p, l.str(), 424, &FONT_9X15);
    }
    let remark = if gone {
        ["Avait oublié quelque chose", "sur le feu."]
    } else if g.race.count == 1 {
        ["Premier sur un seul.", "Le jury a vérifié deux fois."]
    } else {
        [
            ["Vaut un jambon", "chez les commerçants distraits."], ["Presque un jambon.", "Une belle tranche."], ["Le podium ! La marche du bas,", "mais le podium."],
            ["Au pied du podium,", "où il y a de l'ombre."], ["Pilote prudent, voire", "touriste."], ["A tenu à voir", "tout le paysage."],
        ][place]
    };
    text(p, remark[0], 448, &FONT_9X15);
    text(p, remark[1], 464, &FONT_9X15);
    text(p, "signé : Gégé et Monique", 487, &FONT_9X15);
}
