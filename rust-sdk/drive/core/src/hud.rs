//! Instruments, little map, signs, title and menu, drawn over the town.
use crate::city::{GROUND, MASK, NAMES};
use crate::fixed::{cos, heading, hypot, sin, sqrt};
use crate::game::{Game, ITEMS, Item, Screen};
use crate::keyicon::{self, Icon, IconSize, Piece};
use crate::map::{self, TILE};
use crate::palette::hud::*;
use crate::palette::{ICON_PAIRS, ICON_SHADES};
use crate::raster::{Raster, line, rect, span};
use crate::{HEIGHT, Pixels, WIDTH};
use core::convert::Infallible;
use core::fmt::Write;
use embedded_graphics::mono_font::iso_8859_1::{FONT_6X10, FONT_7X13_BOLD, FONT_10X20};
use embedded_graphics::mono_font::{MonoFont, MonoTextStyle};
use embedded_graphics::pixelcolor::Gray8;
use embedded_graphics::prelude::*;
use embedded_graphics::text::{Baseline, Text};

struct Canvas<'a>(&'a mut Pixels);
impl OriginDimensions for Canvas<'_> {
    fn size(&self) -> Size {
        Size::new(WIDTH as u32, HEIGHT as u32)
    }
}
impl DrawTarget for Canvas<'_> {
    type Color = Gray8;
    type Error = Infallible;
    fn draw_iter<I: IntoIterator<Item = Pixel<Gray8>>>(&mut self, pixels: I) -> Result<(), Infallible> {
        for Pixel(p, c) in pixels {
            if (p.x as u32) < WIDTH as u32 && (p.y as u32) < HEIGHT as u32 {
                self.0[p.y as usize * WIDTH + p.x as usize] = c.luma();
            }
        }
        Ok(())
    }
}

pub static SMALL: MonoFont = FONT_6X10;
pub static BOLD: MonoFont = FONT_7X13_BOLD;
pub static BIG: MonoFont = FONT_10X20;

/// Characters kept, from the space on: Latin 1, for the French accents.
const CHARS: usize = 224;
/// The two small fonts as rows of bits, read once from embedded-graphics' pictures: its way of drawing them pixel by pixel took a
/// twentieth of the frame.
pub struct Glyphs {
    small: [[u8; 10]; CHARS],
    bold: [[u8; 13]; CHARS],
}
struct Rows<'a>(&'a mut [u8]);
impl OriginDimensions for Rows<'_> {
    fn size(&self) -> Size {
        Size::new(8, 16)
    }
}
impl DrawTarget for Rows<'_> {
    type Color = Gray8;
    type Error = Infallible;
    fn draw_iter<I: IntoIterator<Item = Pixel<Gray8>>>(&mut self, pixels: I) -> Result<(), Infallible> {
        for Pixel(p, _) in pixels {
            if let Some(r) = self.0.get_mut(p.y as usize) {
                *r |= 0x80 >> (p.x & 7);
            }
        }
        Ok(())
    }
}
impl Glyphs {
    pub const fn blank() -> Self {
        Glyphs { small: [[0; 10]; CHARS], bold: [[0; 13]; CHARS] }
    }
    pub fn load(&mut self) {
        for i in 0..CHARS as u8 {
            let mut c = [0; 2];
            let s = char::from(32 + i).encode_utf8(&mut c);
            for (rows, font) in [(&mut self.small[i as usize][..], &SMALL), (&mut self.bold[i as usize][..], &BOLD)] {
                let _ = Text::with_baseline(s, Point::zero(), MonoTextStyle::new(font, Gray8::new(1)), Baseline::Top).draw(&mut Rows(rows));
            }
        }
    }
    fn draw(&self, buf: &mut Pixels, s: &str, x: i32, y: i32, bold: bool, colour: u8) {
        let mut x = x;
        for c in s.chars() {
            let i = Some((c as usize).wrapping_sub(32)).filter(|&i| i < CHARS).unwrap_or(0);
            let rows: &[u8] = if bold { &self.bold[i] } else { &self.small[i] };
            for (r, &bits) in rows.iter().enumerate() {
                let (yy, mut b, mut xx) = (y + r as i32, bits, x);
                while b != 0 {
                    if b & 0x80 != 0 && (xx as u32) < WIDTH as u32 && (yy as u32) < HEIGHT as u32 {
                        buf[yy as usize * WIDTH + xx as usize] = colour;
                    }
                    b <<= 1;
                    xx += 1;
                }
            }
            x += if bold { 7 } else { 6 };
        }
    }
}

/// Text through embedded-graphics, any font.
pub fn text(buf: &mut Pixels, s: &str, x: i32, y: i32, font: &'static MonoFont, colour: u8) {
    let style = MonoTextStyle::new(font, Gray8::new(colour));
    let _ = Text::with_baseline(s, Point::new(x, y), style, Baseline::Top).draw(&mut Canvas(buf));
}
pub fn width(s: &str, font: &MonoFont) -> i32 {
    keyicon::width(s, font.character_size.width as i32, IconSize::Small)
}

/// The keys named on the screen, as the markers of their icons: each help line takes its keys from here.
mod keys {
    pub const FORWARD: char = '△';
    pub const BRAKE: char = '▽';
    pub const LEFT: char = '↩';
    pub const RIGHT: char = 'Ⓜ';
    pub const VIEW: char = '⎙';
    pub const HORN: char = '📷';
    /// Held in the menu: the postcard.
    pub const POSTCARD: &str = "TENIR ⎙";
    /// The accelerator, when VITESSE is by hand.
    pub const PEDAL: &str = "△ ENFONCÉ";
}

/// A key's icon. Smoothed where what is behind it has its shades in the palette; else a solid disc with a black symbol.
fn key(buf: &mut Pixels, icon: Icon, x: i32, y: i32, colour: u8) {
    let size = IconSize::Small;
    let inside = |x: i32, y: i32| (x as u32) < WIDTH as u32 && (y as u32) < HEIGHT as u32;
    // the corner of the icon's square is outside the disc: what is behind
    let behind = if inside(x, y) { buf[y as usize * WIDTH + x as usize] } else { BLACK };
    // on the menu's selected line a yellow disc is hard to see: white there, with a black symbol
    let selected = behind == BLUE;
    let colour = if selected { WHITE } else { colour };
    match ICON_PAIRS.iter().position(|&p| p == (colour, behind)) {
        Some(pair) => {
            let first = ICON_SHADES + 2 * pair as u8;
            icon.shades(size, x, y, |x, y, level| {
                if inside(x, y) {
                    buf[y as usize * WIDTH + x as usize] = [first, first + 1, colour][level as usize - 1];
                }
            });
        }
        None => icon.pixels(size, x, y, |x, y, cover, light| {
            if cover >= 2 && inside(x, y) {
                buf[y as usize * WIDTH + x as usize] = if light >= 2 { colour } else { BLACK };
            }
        }),
    }
    if selected {
        icon.pixels(size, x, y, |x, y, cover, light| {
            if cover == 3 && inside(x, y) {
                buf[y as usize * WIDTH + x as usize] = if light >= 2 { colour } else { BLACK };
            }
        });
    }
}
fn put(g: &Game, buf: &mut Pixels, s: &str, x: i32, y: i32, font: &'static MonoFont, colour: u8) {
    let (advance, height) = (font.character_size.width as i32, font.character_size.height as i32);
    keyicon::layout(s, x, advance, IconSize::Small, |piece| match piece {
        Piece::Text(run, x) => match advance {
            6 => g.glyphs.draw(buf, run, x, y, false, colour),
            7 => g.glyphs.draw(buf, run, x, y, true, colour),
            _ => text(buf, run, x, y, font, colour),
        },
        Piece::Key(icon, x) => key(buf, icon, x, keyicon::top(y, height, IconSize::Small), colour),
    });
}
fn centred(g: &Game, buf: &mut Pixels, s: &str, x: i32, y: i32, font: &'static MonoFont, colour: u8) {
    put(g, buf, s, x - width(s, font) / 2, y, font, colour);
}
fn shadowed(g: &Game, buf: &mut Pixels, s: &str, x: i32, y: i32, font: &'static MonoFont, colour: u8) {
    centred(g, buf, s, x + 1, y + 1, font, BLACK);
    centred(g, buf, s, x, y, font, colour);
}
fn disc(buf: &mut Pixels, x: i32, y: i32, r: i32, colour: u8) {
    for dy in -r..=r {
        let w = sqrt(((r * r - dy * dy) * 4) as u64) as i32 / 2;
        if (0..HEIGHT as i32).contains(&(y + dy)) {
            span(buf, (y + dy) as usize, (x - w).clamp(0, 320) as usize, (x + w + 1).clamp(0, 320) as usize, colour);
        }
    }
}

/// A short line of text put together without allocating.
pub struct Line {
    b: [u8; 40],
    n: usize,
}
impl Line {
    pub const fn new() -> Self {
        Line { b: [0; 40], n: 0 }
    }
    pub fn str(&self) -> &str {
        core::str::from_utf8(&self.b[..self.n]).unwrap_or("")
    }
}
impl Write for Line {
    fn write_str(&mut self, s: &str) -> core::fmt::Result {
        for c in s.bytes().take(40 - self.n) {
            self.b[self.n] = c;
            self.n += 1;
        }
        Ok(())
    }
}
macro_rules! line_of {
    ($($a:tt)*) => {{ let mut l = Line::new(); let _ = write!(l, $($a)*); l }};
}

pub fn draw(g: &Game, buf: &mut Pixels) {
    match g.screen {
        Screen::Title => {
            shadowed(g, buf, "BALADE DU DIMANCHE", 160, 34, &BIG, WHITE);
            shadowed(g, buf, "petite ville, petite voiture, rien ne presse", 160, 56, &SMALL, LIGHT);
            if g.time / 40 % 3 != 0 {
                shadowed(g, buf, "APPUIE SUR UNE TOUCHE", 160, 214, &BOLD, YELLOW);
            }
        }
        Screen::Menu => {
            instruments(g, buf);
            menu(g, buf);
        }
        Screen::Drive => {
            if g.view == 1 {
                cockpit(g, buf);
            }
            instruments(g, buf);
            notes(g, buf);
        }
    }
}

fn notes(g: &Game, buf: &mut Pixels) {
    // a street sign when the street changes
    if g.sign.1 > g.time {
        let s = NAMES[g.sign.0 as usize];
        let w = width(s, &BOLD) + 14;
        // French names are long: beside the errand's panel, the sign sits between it and the clock
        let x = if g.errand.is_some() && g.settings.errands { 195 } else { 160 };
        rect(buf, x - w / 2 - 1, 5, w + 2, 19, WHITE);
        rect(buf, x - w / 2, 6, w, 17, BLUE);
        centred(g, buf, s, x, 8, &BOLD, WHITE);
    }
    if let Some((s, _)) = g.message.filter(|m| m.1 > g.time) {
        shadowed(g, buf, s, 160, 46, &BOLD, YELLOW);
    }
    // where the lane goes at the junction
    if let (Some((d, turn)), true) = (g.junction, g.settings.help > 0) {
        if d < 60 {
            let on = g.turn == 0 || g.time / 16 % 2 == 0;
            arrow(buf, 160, 34, [0, 0x4000, 0x8000, 0xC000][turn as usize & 3], 9, if on { WHITE } else { GREEN });
        }
    }
    if let Some(e) = g.errand.filter(|_| g.settings.errands) {
        let (x, z) = (g.car.x >> 8, g.car.z >> 8);
        let d = hypot(e.x - x, e.z - z) >> 8;
        rect(buf, 4, 4, 104, 27, PANEL);
        put(g, buf, if e.loaded { "À LIVRER" } else { "À PRENDRE" }, 8, 7, &SMALL, YELLOW);
        put(g, buf, NAMES[e.name as usize], 8, 18, &SMALL, WHITE);
        let l = if d < 14 { line_of!("STOP") } else { line_of!("{}m", d / 10 * 10) };
        put(g, buf, l.str(), 104 - width(l.str(), &SMALL), 7, &SMALL, GREEN);
        arrow(buf, 18, 46, heading(e.x - x, e.z - z) - g.car.angle(), 12, YELLOW);
        let l = line_of!("{}", g.delivered);
        put(g, buf, l.str(), 34, 41, &SMALL, WHITE);
    }
}

/// An arrow pointing to `a` (0 up, clockwise), `r` pixels from the middle.
fn arrow(buf: &mut Pixels, x: i32, y: i32, a: i32, r: i32, colour: u8) {
    let (s, c) = (sin(a), cos(a));
    let p = |f: i32, w: i32| (x * 16 + (s * f + c * w) / 1024, y * 16 + (s * w - c * f) / 1024);
    let mut ras = Raster::new();
    for (grow, colour) in [(2, BLACK), (0, colour)] {
        let r = r + grow;
        ras.fill(buf, &[p(r, 0), p(-grow / 2, r * 3 / 4), p(-grow / 2, -r * 3 / 4)], colour, false);
        ras.fill(buf, &[p(0, -r / 4 - grow / 2), p(0, r / 4 + grow / 2), p(-r, r / 4 + grow / 2), p(-r, -r / 4 - grow / 2)], colour, false);
    }
}

fn instruments(g: &Game, buf: &mut Pixels) {
    // the clock
    let m = g.minutes();
    let l = line_of!("{:02}:{:02}", m / 60, m % 60);
    rect(buf, 282, 4, 34, 13, PANEL);
    put(g, buf, l.str(), 284, 6, &SMALL, WHITE);
    minimap(g, buf);
    // the dial: 0 at half past seven, 120 at half past four
    let (x, y, r) = (288, 206, 29);
    disc(buf, x, y, r + 1, LIGHT);
    disc(buf, x, y, r, PANEL);
    let place = |kmh: i32, r: i32| {
        let a = -0x6000 + kmh * 0xC000 / 120;
        (x + ((sin(a) * r) >> 14), y - ((cos(a) * r) >> 14))
    };
    for k in 0..=6 {
        let (a, b) = (place(k * 20, r - 1), place(k * 20, r - 6));
        line(buf, a.0, a.1, b.0, b.1, WHITE);
    }
    if !g.settings.pedals && g.settings.help < 2 {
        let c = place(g.cruise, r - 4);
        disc(buf, c.0, c.1, 2, GREEN);
    }
    let v = g.car.kmh().abs();
    let (a, b) = (place(v.min(125), r - 5), place(v.min(125), 9));
    line(buf, b.0, b.1, a.0, a.1, RED);
    line(buf, b.0 + 1, b.1, a.0, a.1, ORANGE);
    let l = line_of!("{v}");
    centred(g, buf, l.str(), x, y - 7, &BOLD, WHITE);
    let gear = if g.car.gear == 0 { line_of!("R") } else if g.cruise == 0 && g.car.stopped() { line_of!("P") } else { line_of!("{}", g.car.gear) };
    centred(g, buf, l_or(&gear), x, y + 14, &SMALL, YELLOW);
    // indicators
    let (l, r) = g.blinking();
    if g.time / 22 % 2 == 0 {
        if l {
            arrow(buf, 252, 186, 0xC000, 6, GREEN);
        }
        if r {
            arrow(buf, 268, 176, 0x4000, 6, GREEN);
        }
    }
}
fn l_or(l: &Line) -> &str {
    l.str()
}

/// The streets around, north up.
fn minimap(g: &Game, buf: &mut Pixels) {
    const S: i32 = 58;
    let (x0, y0) = (6, HEIGHT as i32 - S - 6);
    let (cx, cz) = (g.car.x >> 8, g.car.z >> 8);
    rect(buf, x0 - 1, y0 - 1, S + 2, S + 2, LIGHT);
    rect(buf, x0, y0, S, S, DARK);
    // 6 pixels to the tile
    let (px, pz) = (cx * 6 / TILE, cz * 6 / TILE);
    let clip = |buf: &mut Pixels, x: i32, y: i32, w: i32, h: i32, c: u8| {
        let (a, b) = (x.max(x0), y.max(y0));
        rect(buf, a, b, (x + w).min(x0 + S) - a, (y + h).min(y0 + S) - b, c);
    };
    for tz in pz / 6 - 6..=pz / 6 + 6 {
        for tx in px / 6 - 6..=px / 6 + 6 {
            let Some(t) = map::tile(tx, tz) else { continue };
            let (x, y) = (x0 + S / 2 + tx * 6 - px, y0 + S / 2 - 6 - tz * 6 + pz);
            if GROUND[t] == 3 {
                clip(buf, x, y, 6, 6, BLUE);
            }
            let m = MASK[t];
            if m & 15 != 0 {
                for (bit, a, b, w, h) in [(1, 2, 0, 2, 4), (2, 2, 2, 4, 2), (4, 2, 2, 2, 4), (8, 0, 2, 4, 2)] {
                    if m & bit != 0 {
                        clip(buf, x + a, y + b, w, h, GREY);
                    }
                }
            }
        }
    }
    let at = |x: i32, z: i32| (x0 + S / 2 + (x - cx) * 6 / TILE, y0 + S / 2 - (z - cz) * 6 / TILE);
    for c in &g.traffic.cars {
        let p = at(c.x, c.z);
        clip(buf, p.0, p.1, 1, 1, WHITE);
    }
    if let Some(e) = g.errand.filter(|_| g.settings.errands) {
        let p = at(e.x, e.z);
        let p = (p.0.clamp(x0 + 2, x0 + S - 3), p.1.clamp(y0 + 2, y0 + S - 3));
        clip(buf, p.0 - 2, p.1 - 2, 5, 5, BLACK);
        clip(buf, p.0 - 1, p.1 - 1, 3, 3, YELLOW);
    }
    let (s, c) = (sin(g.car.angle()), cos(g.car.angle()));
    let p = |f: i32, w: i32| ((x0 + S / 2) * 16 + (s * f + c * w) / 1024, (y0 + S / 2) * 16 + (s * w - c * f) / 1024);
    Raster::new().fill(buf, &[p(6, 0), p(-4, 4), p(-4, -4)], RED, false);
}

fn cockpit(g: &Game, buf: &mut Pixels) {
    let mut r = Raster::new();
    let mut f = |b: &mut Pixels, p: &[(i32, i32)], c: u8| {
        let mut q = [(0, 0); 8];
        for (q, p) in q.iter_mut().zip(p) {
            *q = (p.0 * 16, p.1 * 16);
        }
        r.fill(b, &q[..p.len()], c, false);
    };
    // bonnet, window frame, dashboard, wheel
    f(buf, &[(30, 186), (90, 172), (300, 172), (320, 178), (320, 200), (0, 200)], crate::palette::CAR as u8 + 2);
    f(buf, &[(0, 0), (22, 0), (0, 60)], DARK);
    f(buf, &[(298, 0), (320, 0), (320, 60)], DARK);
    f(buf, &[(0, 196), (40, 188), (290, 188), (320, 194), (320, 240), (0, 240)], PANEL);
    f(buf, &[(0, 196), (40, 188), (290, 188), (320, 194), (320, 197), (290, 191), (40, 191), (0, 199)], GREY);
    let (x, y) = (124, 240);
    let a = g.car.steer / 2;
    for i in 0..24 {
        let (s, c) = (sin(i * 0x0AAA), cos(i * 0x0AAA));
        let (s2, c2) = (sin((i + 1) * 0x0AAA), cos((i + 1) * 0x0AAA));
        f(buf, &[(x + ((s * 46) >> 14), y - ((c * 46) >> 14)), (x + ((s2 * 46) >> 14), y - ((c2 * 46) >> 14)), (x + ((s2 * 39) >> 14), y - ((c2 * 39) >> 14)), (x + ((s * 39) >> 14), y - ((c * 39) >> 14))], BLACK);
    }
    for spoke in [a - 0x3800, a + 0x3800] {
        let (s, c) = (sin(spoke), cos(spoke));
        f(buf, &[(x, y - 7), (x + ((s * 41) >> 14), y - ((c * 41) >> 14) - 4), (x + ((s * 41) >> 14), y - ((c * 41) >> 14) + 5), (x, y + 7)], BLACK);
    }
    disc(buf, x, y, 13, BLACK);
}

fn menu(g: &Game, buf: &mut Pixels) {
    let n = g.items() as i32;
    let (x, y, w) = (52, 24, 216);
    rect(buf, x - 1, y - 1, w + 2, n * 17 + 84, LIGHT);
    rect(buf, x, y, w, n * 17 + 82, PANEL);
    centred(g, buf, "BALADE DU DIMANCHE", 160, y + 5, &BIG, WHITE);
    let s = &g.settings;
    for (i, item) in ITEMS[..n as usize].iter().enumerate() {
        let yy = y + 30 + i as i32 * 17;
        let here = i == g.item;
        if here {
            rect(buf, x + 6, yy - 1, w - 12, 15, BLUE);
        }
        let (a, b) = match item {
            Item::Go => (if g.car.driven > 0 && g.time > 0 { "REPRENDRE" } else { "ROULER" }, ""),
            Item::Trip => ("TRAJET", if s.errands { "LIVRAISONS" } else { "BALADE" }),
            Item::Help => ("CONDUITE", ["SANS AIDE", "AIDE DE VOIE", "AUTOMATIQUE"][s.help as usize]),
            Item::Light => ("LUMIÈRE", ["JOUR", "CRÉPUSCULE", "NUIT", "24 H EN 12 MIN"][s.light as usize]),
            Item::Pedals => ("VITESSE", if s.pedals { keys::PEDAL } else { "RÉGULATEUR" }),
            Item::Tow => ("REMORQUAGE", "SUR LA ROUTE"),
            Item::Postcard => ("CARTE POSTALE", keys::POSTCARD),
        };
        put(g, buf, a, x + 12, yy, &BOLD, if here { WHITE } else { LIGHT });
        put(g, buf, b, x + w - 12 - width(b, &BOLD), yy, &BOLD, if here { YELLOW } else { WHITE });
    }
    let yy = y + 34 + n * 17;
    let drive = line_of!("{} avancer   {} freiner, reculer", keys::FORWARD, keys::BRAKE);
    let turn = line_of!("{} {} tourner   {} vue", keys::LEFT, keys::RIGHT, keys::VIEW);
    let horn = line_of!("{} klaxon ou choisir", keys::HORN);
    for (i, help) in [drive, turn, horn].iter().enumerate() {
        centred(g, buf, help.str(), 160, yy + 16 * i as i32, &SMALL, LIGHT);
    }
}
