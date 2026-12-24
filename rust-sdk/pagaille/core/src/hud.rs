//! Letters, instruments, menus and the commentators' box, drawn over the land.
use crate::game::{COUNTDOWN, Game, ITEMS, Item, Mode, PAUSE_ITEMS, Screen};
use crate::palette::{BODY, hud::*};
use crate::talk::Who;
use crate::tracks::TRACKS;
use crate::vehicles::KINDS;
use alloc::{vec, vec::Vec};
use core::convert::Infallible;
use core::fmt::Write;
use drive_core::fixed::sqrt;
use drive_core::hud::{BIG, BOLD, Line, SMALL};
use drive_core::keyicon::{self, Icon, IconSize, Piece};
use drive_core::raster::{line, rect, span};
use drive_core::{HEIGHT, Pixels, WIDTH};
use embedded_graphics::mono_font::{MonoFont, MonoTextStyle};
use embedded_graphics::pixelcolor::Gray8;
use embedded_graphics::prelude::*;
use embedded_graphics::text::{Baseline, Text};

/// Letters kept, from the space on: Latin 1.
const CHARS: usize = 224;
/// One size of letters as rows of bits, read once from embedded-graphics' pictures: drawing those pixel by pixel is slow here.
struct Face {
    w: i32,
    h: i32,
    rows: Vec<[u16; 20]>,
}
struct Rows<'a>(&'a mut [u16; 20]);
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
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Letters {
    Small,
    Bold,
    Big,
}
use Letters::*;
pub struct Fonts([Face; 3]);
impl Fonts {
    pub fn blank() -> Self {
        Fonts(core::array::from_fn(|_| Face { w: 0, h: 0, rows: vec![[0; 20]; CHARS] }))
    }
    pub fn load(&mut self) {
        for (f, font) in self.0.iter_mut().zip([&SMALL, &BOLD, &BIG] as [&MonoFont; 3]) {
            (f.w, f.h) = (font.character_size.width as i32, font.character_size.height as i32);
            for i in 0..CHARS as u8 {
                let mut c = [0; 2];
                let s = char::from(32 + i).encode_utf8(&mut c);
                let _ = Text::with_baseline(s, Point::zero(), MonoTextStyle::new(font, Gray8::new(1)), Baseline::Top).draw(&mut Rows(&mut f.rows[i as usize]));
            }
        }
    }
    pub fn width(&self, s: &str, l: Letters) -> i32 {
        keyicon::width(s, self.0[l as usize].w, IconSize::Small)
    }
    pub fn put(&self, buf: &mut Pixels, s: &str, x: i32, y: i32, l: Letters, colour: u8) {
        let f = &self.0[l as usize];
        keyicon::layout(s, x, f.w, IconSize::Small, |piece| match piece {
            Piece::Text(run, mut x) => {
                for c in run.chars() {
                    let i = Some((c as usize).wrapping_sub(32)).filter(|&i| i < CHARS).unwrap_or(0);
                    for (r, &bits) in f.rows[i][..f.h as usize].iter().enumerate() {
                        let (yy, mut b, mut xx) = (y + r as i32, bits, x);
                        while b != 0 {
                            if b & 0x8000 != 0 && (xx as u32) < WIDTH as u32 && (yy as u32) < HEIGHT as u32 {
                                buf[yy as usize * WIDTH + xx as usize] = colour;
                            }
                            b <<= 1;
                            xx += 1;
                        }
                    }
                    x += f.w;
                }
            }
            Piece::Key(icon, x) => key(buf, icon, x, keyicon::top(y, f.h, IconSize::Small), colour),
        });
    }
    pub fn centred(&self, buf: &mut Pixels, s: &str, x: i32, y: i32, l: Letters, colour: u8) {
        self.put(buf, s, x - self.width(s, l) / 2, y, l, colour);
    }
    /// The dark edge of a text: every letter moved by each step of `edge`, all in one go. Keys have their own.
    fn around(&self, buf: &mut Pixels, s: &str, x: i32, y: i32, l: Letters, edge: &[(i32, i32)]) {
        let f = &self.0[l as usize];
        keyicon::layout(s, x, f.w, IconSize::Small, |piece| {
            let Piece::Text(run, mut x) = piece else { return };
            for c in run.chars() {
                let i = Some((c as usize).wrapping_sub(32)).filter(|&i| i < CHARS).unwrap_or(0);
                let mut rows = [0u32; 24];
                for (r, &bits) in f.rows[i][..f.h as usize].iter().enumerate().filter(|b| *b.1 != 0) {
                    for &(dx, dy) in edge {
                        rows[(r as i32 + dy + 1) as usize] |= (bits as u32) << (8 - dx);
                    }
                }
                for (r, &bits) in rows.iter().enumerate() {
                    let yy = y + r as i32 - 1;
                    let mut b = bits;
                    while b != 0 {
                        let k = b.leading_zeros() as i32;
                        b &= !(0x8000_0000 >> k);
                        // bit 23 is the letter's first column
                        let xx = x + k - 8;
                        if (xx as u32) < WIDTH as u32 && (yy as u32) < HEIGHT as u32 {
                            buf[yy as usize * WIDTH + xx as usize] = BLACK;
                        }
                    }
                }
                x += f.w;
            }
        });
    }
    /// With a dark edge, to be read over anything.
    pub fn edged(&self, buf: &mut Pixels, s: &str, x: i32, y: i32, l: Letters, colour: u8) {
        // small letters would be drowned by an edge all around
        let edge: &[(i32, i32)] = if l == Small { &[(1, 1), (1, 0), (0, 1)] } else { &[(-1, 0), (1, 0), (0, -1), (0, 1), (1, 1), (2, 2)] };
        self.around(buf, s, x, y, l, edge);
        self.put(buf, s, x, y, l, colour);
    }
    pub fn edged_centred(&self, buf: &mut Pixels, s: &str, x: i32, y: i32, l: Letters, colour: u8) {
        self.edged(buf, s, x - self.width(s, l) / 2, y, l, colour);
    }
}
fn key(buf: &mut Pixels, icon: Icon, x: i32, y: i32, colour: u8) {
    icon.pixels(IconSize::Small, x, y, |x, y, cover, light| {
        if cover >= 2 && (x as u32) < WIDTH as u32 && (y as u32) < HEIGHT as u32 {
            buf[y as usize * WIDTH + x as usize] = if light >= 2 { if colour == BLACK { BLACK } else { WHITE } } else { BLACK };
        }
    });
}
/// The keys named on the screen, as the markers of their icons.
mod keys {
    pub const LEFT_RIGHT: &str = "↩Ⓜ";
    pub const GO: char = '📷';
    pub const PRINT: &str = "TENIR ⎙";
}

macro_rules! line_of {
    ($($a:tt)*) => {{ let mut l = Line::new(); let _ = write!(l, $($a)*); l }};
}
/// Steps as minutes, seconds, hundredths.
pub fn clock(steps: u32) -> Line {
    let c = steps * 100 / 64;
    line_of!("{}:{:02}.{:02}", c / 6000, c / 100 % 60, c % 100)
}
pub fn nth(p: usize) -> &'static str {
    ["1er", "2e", "3e", "4e", "5e", "6e"][p.min(5)]
}

fn disc(buf: &mut Pixels, x: i32, y: i32, r: i32, colour: u8) {
    for dy in -r..=r {
        let w = sqrt(((r * r - dy * dy) * 4) as u64) as i32 / 2;
        if (0..HEIGHT as i32).contains(&(y + dy)) {
            span(buf, (y + dy) as usize, (x - w).clamp(0, 320) as usize, (x + w + 1).clamp(0, 320) as usize, colour);
        }
    }
}

pub fn draw(g: &Game, buf: &mut Pixels) {
    match g.screen {
        Screen::Title => title(g, buf),
        Screen::Menu => menu(g, buf),
        Screen::Race => {
            race(g, buf);
            speech(g, buf);
        }
        Screen::Pause => {
            race(g, buf);
            pause(g, buf);
        }
        Screen::Results => results(g, buf),
    }
}

fn title(g: &Game, buf: &mut Pixels) {
    // the name on two tilted planks
    for (s, x, y, w, c, t) in [("LA GRANDE", 44, 26, 122, YELLOW, BLACK), ("PAGAILLE", 92, 52, 176, RED, WHITE)] {
        for i in 0..w {
            let up = i / 16;
            let h = if s.len() == 8 { 40 } else { 26 };
            rect(buf, x + i + 3, y - up + 4, 1, h, BLACK);
            rect(buf, x + i, y - up, 1, h, c);
        }
        if s.len() == 8 {
            // twice the size, letter by letter up the plank
            for (i, ch) in s.char_indices() {
                big_letter(g, buf, ch, x + 9 + i as i32 * 20, y - (9 + i as i32 * 20) / 16 + 1, t);
            }
        } else {
            for (i, ch) in s.char_indices() {
                let mut b = [0; 2];
                g.fonts.put(buf, ch.encode_utf8(&mut b), x + 16 + i as i32 * 10, y + 4 - (16 + i as i32 * 10) / 16, Big, t);
            }
        }
    }
    g.fonts.edged_centred(buf, "courses idiotes en tous genres", 160, 106, Bold, WHITE);
    if g.time / 40 % 3 != 0 {
        g.fonts.edged_centred(buf, "APPUIE SUR UNE TOUCHE", 160, 212, Bold, YELLOW);
    }
}
fn big_letter(g: &Game, buf: &mut Pixels, c: char, x: i32, y: i32, colour: u8) {
    let f = &g.fonts.0[2];
    for (r, bits) in f.rows[c as usize - 32].iter().enumerate() {
        for b in 0..10 {
            if bits & (0x8000 >> b) != 0 {
                rect(buf, x + b * 2, y + r as i32 * 2, 2, 2, colour);
            }
        }
    }
}

fn menu(g: &Game, buf: &mut Pixels) {
    let f = &g.fonts;
    let t = g.now();
    let cup = g.mode == Mode::Cup;
    rect(buf, 0, 0, 320, 21, PANEL);
    f.put(buf, "LA GRANDE PAGAILLE", 8, 5, Bold, YELLOW);
    if g.records[g.track] > 0 && !cup {
        let l = line_of!("tour record {}", clock(g.records[g.track]).str());
        f.put(buf, l.str(), 314 - f.width(l.str(), Small), 6, Small, LIGHT);
    }
    let (top, step) = (134, 17);
    rect(buf, 0, top - 5, 320, 240, PANEL);
    let kind = &KINDS[g.vehicle as usize];
    if !cup {
        // what the vehicle can do
        let marks = ["VITESSE", "PATATE", "TENUE"];
        for i in 0..3 {
            let y = 27 + i as i32 * 12;
            f.edged(buf, marks[i], 212, y, Small, WHITE);
            for b in 0..5 {
                rect(buf, 260 + b * 11, y + 1, 9, 7, BLACK);
                rect(buf, 261 + b * 11, y + 2, 7, 5, if b < kind.bars[i] as i32 { GREEN } else { GREY });
            }
        }
        f.edged_centred(buf, kind.remark, 160, 114, Small, WHITE);
    } else {
        f.edged_centred(buf, "huit circuits, huit engins, un jambon", 160, 114, Small, WHITE);
    }
    for (i, item) in ITEMS.iter().enumerate() {
        let y = top + i as i32 * step;
        let on = i == g.item;
        if on {
            rect(buf, 4, y - 2, 312, step - 1, BLUE);
        }
        let (name, value) = match item {
            Item::Go => ("DÉMARRER", line_of!("{}", if on { "" } else { " " })),
            Item::Mode => ("ÉPREUVE", line_of!("{}", ["COURSE SIMPLE", "COUPE DU JAMBON", "CONTRE LA MONTRE"][g.mode as usize])),
            Item::Track => ("CIRCUIT", if cup { line_of!("LES HUIT, DANS L'ORDRE") } else { line_of!("{}", t.name) }),
            Item::Vehicle => ("ENGIN", if cup { line_of!("CELUI DU CIRCUIT") } else { line_of!("{}", kind.name) }),
            Item::Level => ("NIVEAU", line_of!("{}", ["PÉPÈRE", "NORMAL", "FURIEUX"][g.level as usize])),
            Item::Gas => ("GAZ", if g.auto { line_of!("TOUT SEUL (△ : TURBO)") } else { line_of!("△ (📷 : TURBO)") }),
        };
        let c = if on { WHITE } else { LIGHT };
        f.put(buf, name, 12, y, Bold, if on { YELLOW } else { c });
        if *item == Item::Go {
            let l = line_of!("{}", keys::GO);
            f.put(buf, l.str(), 90, y, Bold, WHITE);
        } else {
            f.put(buf, value.str(), 90, y, Bold, c);
            if on {
                f.put(buf, keys::LEFT_RIGHT, 276, y, Bold, WHITE);
            }
        }
    }
}

fn race(g: &Game, buf: &mut Pixels) {
    let f = &g.fonts;
    let r = &g.race.racers[0];
    if g.countdown > 0 {
        let t = g.now();
        rect(buf, 0, 196, 320, 44, PANEL);
        f.centred(buf, t.name, 160, 200, Big, YELLOW);
        f.centred(buf, t.place, 160, 222, Bold, WHITE);
        if g.countdown <= COUNTDOWN - 64 {
            // the lights
            let lit = 3 - (g.countdown as i32 - 1) / 64;
            for i in 0..3 {
                disc(buf, 120 + i * 40, 108, 16, BLACK);
                disc(buf, 120 + i * 40, 108, 13, if i < lit { RED } else { GREY });
            }
        }
        return;
    }
    let since = g.race.time;
    if since < 70 {
        f.edged_centred(buf, "C'EST PARTI !", 160, 92, Big, GREEN);
    }
    // place and lap
    if g.race.count > 1 {
        f.edged(buf, nth(r.place), 6, 4, Big, if r.place == 0 { YELLOW } else { WHITE });
        f.edged(buf, "/6", if r.place == 0 { 38 } else { 28 }, 11, Bold, LIGHT);
    }
    let l = line_of!("TOUR {}/{}", (r.lap + 1).clamp(1, g.race.laps), g.race.laps);
    f.edged(buf, l.str(), 314 - f.width(l.str(), Bold), 4, Bold, WHITE);
    let l = clock(r.finish.unwrap_or(since));
    f.edged(buf, l.str(), 314 - f.width(l.str(), Small), 19, Small, LIGHT);

    // speed, and what is left of the turbo
    let l = line_of!("{}", r.kmh());
    f.edged(buf, l.str(), 282 - f.width(l.str(), Big), 206, Big, WHITE);
    f.edged(buf, "km/h", 288, 214, Small, LIGHT);
    rect(buf, 235, 227, 80, 8, BLACK);
    rect(buf, 236, 228, 78 * g.turbo() / 100, 6, if r.boosting { YELLOW } else { ORANGE });

    plan(g, buf);
    if r.finish.is_some() {
        f.edged_centred(buf, "ARRIVÉE !", 160, 84, Big, YELLOW);
        if g.race.count > 1 {
            f.edged_centred(buf, nth(r.place), 160, 108, Big, WHITE);
        }
    } else if g.wrong > 60 && g.time / 16 % 2 == 0 {
        f.edged_centred(buf, "DEMI-TOUR !", 160, 92, Big, RED);
    } else if r.stuck > 40 || g.away() > 45 {
        f.edged_centred(buf, "LA PISTE N'EST PAS ICI", 160, 96, Bold, YELLOW);
    }
}

/// The circuit seen from above, with everybody on it.
fn plan(g: &Game, buf: &mut Pixels) {
    let (x0, y0) = (5, 172);
    // 1/256 m to pixels: 640 m on 64 pixels
    let at = |x: i32, z: i32| (x0 + x / 2560, y0 + 63 - z / 2560);
    let road = &g.world.road;
    for pass in 0..2 {
        let mut a = at(road[road.len() - 1].x, road[road.len() - 1].z);
        for s in road {
            let b = at(s.x, s.z);
            if pass == 0 {
                line(buf, a.0 + 1, a.1 + 1, b.0 + 1, b.1 + 1, BLACK);
            } else {
                line(buf, a.0, a.1, b.0, b.1, WHITE);
            }
            a = b;
        }
    }
    let s = at(road[0].x, road[0].z);
    rect(buf, s.0 - 2, s.1, 5, 1, RED);
    for i in (0..g.race.count).rev() {
        let r = &g.race.racers[i];
        let (x, y) = at(r.x >> 8, r.z >> 8);
        rect(buf, x - 2, y - 2, 5, 5, if i == 0 { WHITE } else { BLACK });
        rect(buf, x - 1, y - 1, 3, 3, BODY + i as u8 * 3);
    }
}

fn speech(g: &Game, buf: &mut Pixels) {
    let Some(s) = g.speech.as_ref().filter(|s| g.time < s.until) else { return };
    let y = 34;
    let w = s.text.lines().map(|l| g.fonts.width(l, Small)).max().unwrap_or(0);
    let two = s.text.contains('\n');
    let x = 160 - (w + 46) / 2;
    rect(buf, x - 1, y - 1, w + 48, 38, BLACK);
    rect(buf, x, y, w + 46, 36, PANEL);
    let talking = g.time < s.from + 100 && (g.time / 7) % 2 == 0;
    face(buf, x + 18, y + 18, s.who, talking);
    let (name, c) = match s.who {
        Who::Gege => ("GÉGÉ", ORANGE),
        Who::Monique => ("MONIQUE", GREEN),
    };
    let top = if two { y + 2 } else { y + 6 };
    g.fonts.put(buf, name, x + 39, top, Small, c);
    for (i, l) in s.text.lines().enumerate() {
        g.fonts.put(buf, l, x + 39, top + 11 + i as i32 * 11, Small, WHITE);
    }
}
/// A commentator, 32 pixels high.
fn face(buf: &mut Pixels, x: i32, y: i32, who: Who, open: bool) {
    match who {
        Who::Gege => {
            disc(buf, x, y + 1, 13, SKIN);
            disc(buf, x - 13, y + 1, 3, SKIN);
            disc(buf, x + 13, y + 1, 3, SKIN);
            // cap, eyebrows, eyes, nose, moustache
            for i in 0..9 {
                let w = 5 + i;
                rect(buf, x - w, y - 15 + i, 2 * w + 1, 1, RED);
            }
            rect(buf, x - 13, y - 7, 31, 2, RED);
            for s in [-5, 5] {
                rect(buf, x + s - 2, y - 3, 4, 4, WHITE);
                rect(buf, x + s - 1, y - 2, 2, 3, BLACK);
            }
            disc(buf, x, y + 3, 2, ORANGE);
            rect(buf, x - 8, y + 6, 17, 3, BROWN);
            rect(buf, x - 9, y + 5, 3, 2, BROWN);
            rect(buf, x + 7, y + 5, 3, 2, BROWN);
            rect(buf, x - 3, y + 10, 7, if open { 4 } else { 1 }, if open { BLACK } else { BROWN });
        }
        Who::Monique => {
            disc(buf, x, y - 13, 5, HAIR);
            disc(buf, x, y - 1, 14, HAIR);
            disc(buf, x, y + 3, 11, SKIN);
            rect(buf, x - 9, y - 7, 19, 4, HAIR);
            for s in [-5, 5] {
                disc(buf, x + s, y + 1, 4, BLUE);
                disc(buf, x + s, y + 1, 3, WHITE);
                rect(buf, x + s, y, 2, 3, BLACK);
            }
            rect(buf, x - 1, y + 1, 3, 1, BLUE);
            rect(buf, x - 3, y + 8, 7, if open { 5 } else { 2 }, RED);
            if open {
                rect(buf, x - 2, y + 9, 5, 3, BLACK);
            }
        }
    }
}

fn pause(g: &Game, buf: &mut Pixels) {
    let h = if g.can_print { 108 } else { 88 };
    rect(buf, 84, 78, 152, h + 4, BLACK);
    rect(buf, 86, 80, 148, h, PANEL);
    if g.can_print {
        let l = line_of!("{} DIPLÔME", keys::PRINT);
        g.fonts.centred(buf, l.str(), 160, 168, Bold, GREEN);
    }
    g.fonts.centred(buf, "PAUSE", 160, 84, Big, YELLOW);
    for (i, s) in PAUSE_ITEMS.iter().enumerate() {
        let y = 110 + i as i32 * 18;
        if i == g.pause_item {
            rect(buf, 92, y - 2, 136, 17, BLUE);
        }
        g.fonts.centred(buf, s, 160, y, Bold, if i == g.pause_item { WHITE } else { LIGHT });
    }
}

fn results(g: &Game, buf: &mut Pixels) {
    let f = &g.fonts;
    rect(buf, 20, 8, 280, 188, PANEL);
    let t = g.now();
    if g.table {
        f.centred(buf, if g.last_round() { "LA COUPE EST FINIE !" } else { "COUPE DU JAMBON" }, 160, 12, Big, YELLOW);
        let l = line_of!("après {} circuit{} sur {}", g.round + 1, if g.round > 0 { "s" } else { "" }, TRACKS.len());
        f.centred(buf, l.str(), 160, 34, Small, LIGHT);
    } else {
        f.centred(buf, t.name, 160, 12, Big, YELLOW);
        f.centred(buf, if g.record { "NOUVEAU TOUR RECORD !" } else { t.place }, 160, 34, Small, if g.record { GREEN } else { LIGHT });
    }
    let order = if g.table { g.standing() } else { g.order };
    for (p, &i) in order[..g.race.count].iter().enumerate() {
        let y = 50 + p as i32 * 18;
        let r = &g.race.racers[i as usize];
        if i == 0 {
            rect(buf, 26, y - 2, 268, 17, BLUE);
        }
        rect(buf, 32, y + 1, 10, 10, BODY + i * 3);
        f.put(buf, nth(p), 48, y, Bold, WHITE);
        f.put(buf, g.who(i), 76, y, Bold, if i == 0 { YELLOW } else { WHITE });
        if g.table {
            let l = line_of!("{} pt{}", g.points[i as usize], if g.points[i as usize] > 1 { "s" } else { "" });
            f.put(buf, l.str(), 286 - f.width(l.str(), Bold), y, Bold, WHITE);
        } else {
            let l = match r.finish {
                Some(s) => clock(s),
                None => line_of!("encore en route"),
            };
            f.put(buf, l.str(), 286 - f.width(l.str(), Small), y + 2, Small, LIGHT);
        }
    }
    if !g.table {
        let l = line_of!("ton meilleur tour : {}", clock(g.race.racers[0].best).str());
        f.centred(buf, l.str(), 160, if g.race.count == 1 { 90 } else { 162 }, Small, WHITE);
    } else if g.last_round() {
        f.centred(buf, if g.standing()[0] == 0 { "Le jambon est à toi. Bon appétit !" } else { "Pas de jambon. Une tranche, peut-être ?" }, 160, 162, Small, GREEN);
    }
    let l = line_of!("{} SUITE", keys::GO);
    f.centred(buf, l.str(), if g.can_print { 88 } else { 160 }, 178, Bold, WHITE);
    if g.can_print {
        let l = line_of!("{} DIPLÔME", keys::PRINT);
        f.centred(buf, l.str(), 206, 178, Bold, WHITE);
    }
}
