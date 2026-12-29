//! The menu's and the settings' look: bright tiles and rows on cream, one colour an entry, smooth drawings ([`crate::icons`]).
use crate::font::{self, Font};
use crate::icons::{self, Picture};
use crate::ui::{self, Canvas, Style};
use apx::{Frame, display::{Idx, Palette, Rgb}};
use core::sync::atomic::{AtomicBool, Ordering::Relaxed};

const WHITE: Rgb = Rgb::new(255, 255, 255);
const INK: Rgb = Rgb::new(38, 34, 60);
const CREAM: Rgb = Rgb::new(255, 245, 224);
const GREY: Rgb = Rgb::new(190, 182, 170);
/// The New Year's: midnight blue in the place of cream, gold in the place of ink, and the white cards a lighter blue.
const MIDNIGHT: Rgb = Rgb::new(12, 16, 50);
const GOLD: Rgb = Rgb::new(255, 212, 104);
const NIGHT_CARD: Rgb = Rgb::new(42, 48, 104);
const NIGHT_GREY: Rgb = Rgb::new(92, 98, 140);
/// Whether [`background`] has fireworks: as the palette was last made.
static NEW_YEAR: AtomicBool = AtomicBool::new(false);
const HUE: [Rgb; 6] = [
    Rgb::new(238, 92, 72), Rgb::new(150, 96, 214), Rgb::new(34, 164, 116), Rgb::new(56, 130, 220), Rgb::new(232, 148, 20), Rgb::new(214, 72, 148),
];
pub const HUES: usize = HUE.len();

/// A foreground on a background, four palette entries (after [`Style`]'s).
#[derive(Clone, Copy)]
pub enum Pair {
    /// White on a colour, a colour on cream, a colour on white.
    OnHue(u8),
    HueOnCream(u8),
    HueOnWhite(u8),
    InkOnCream,
    InkOnWhite,
    WhiteOnCream,
    WhiteOnGrey,
    GreyOnCream,
}

const PAIRS: usize = 3 * HUES + 6;
/// The first palette entry of the pairs.
const BASE: u8 = 64;

impl Pair {
    fn number(self) -> u8 {
        let h = HUES as u8;
        match self {
            Pair::OnHue(n) => n % h,
            Pair::HueOnCream(n) => h + n % h,
            Pair::HueOnWhite(n) => 2 * h + n % h,
            Pair::InkOnCream => 3 * h,
            Pair::InkOnWhite => 3 * h + 1,
            Pair::WhiteOnCream => 3 * h + 2,
            Pair::WhiteOnGrey => 3 * h + 3,
            Pair::GreyOnCream => 3 * h + 4,
        }
    }
    pub fn entry(self, cover: u8) -> Idx {
        Idx(BASE + 4 * self.number() + cover)
    }
}

pub fn add_to(p: &mut Palette, new_year: bool) {
    NEW_YEAR.store(new_year, Relaxed);
    let (ink, cream, card, grey) = if new_year { (GOLD, MIDNIGHT, NIGHT_CARD, NIGHT_GREY) } else { (INK, CREAM, WHITE, GREY) };
    let mut pairs = [(WHITE, ink); PAIRS];
    for (i, &hue) in HUE.iter().enumerate() {
        let i = i as u8;
        pairs[Pair::OnHue(i).number() as usize] = (WHITE, hue);
        pairs[Pair::HueOnCream(i).number() as usize] = (hue, cream);
        pairs[Pair::HueOnWhite(i).number() as usize] = (hue, card);
    }
    for (pair, colours) in [
        (Pair::InkOnCream, (ink, cream)), (Pair::InkOnWhite, (ink, card)), (Pair::WhiteOnCream, (card, cream)),
        (Pair::WhiteOnGrey, (WHITE, grey)), (Pair::GreyOnCream, (grey, cream)),
    ] {
        pairs[pair.number() as usize] = colours;
    }
    for (i, (fg, bg)) in pairs.into_iter().enumerate() {
        for level in 0..4 {
            p.set(BASE + 4 * i as u8 + level, Rgb::mix(bg, fg, level as u32 * 256 / 3));
        }
    }
}

/// A frame as a canvas in one pair's colours.
struct Ink<'a>(&'a mut Frame, Pair);

impl Canvas for Ink<'_> {
    fn dot(&mut self, x: i32, y: i32, _: Style, cover: u8) {
        self.0.set(x, y, self.1.entry(cover));
    }
}

pub fn background(f: &mut Frame) {
    fill(f, Pair::InkOnCream, 0, 0, 320, 240);
    if NEW_YEAR.load(Relaxed) {
        // stars, and a firework on each side of the menu's second row
        for i in 0..60 {
            f.set(i * 97 % 320, i * 53 % 240, Pair::InkOnCream.entry(1 + (i % 3 == 0) as u8));
        }
        for (x, y, r, hue) in [(19, 160, 15, 4), (301, 152, 16, 5), (17, 210, 12, 2), (303, 206, 13, 3)] {
            crate::newyear::burst(r, |dx, dy| f.set(x + dx, y + dy, Pair::HueOnCream(hue).entry(3)));
        }
    }
}

/// Part of a row, all on the screen's side of the edges. (Filled as a run: a pixel at a time, a page takes a third of a second.)
fn run(f: &mut Frame, x: i32, y: i32, w: i32, c: Idx) {
    if (0..240).contains(&y) {
        let (from, to) = (x.clamp(0, 320) as usize, (x + w).clamp(0, 320) as usize);
        f.pixels_mut()[y as usize * 320..][from..to.max(from)].fill(c.0);
    }
}

/// A rectangle of the pair's background.
fn fill(f: &mut Frame, pair: Pair, x: i32, y: i32, w: i32, h: i32) {
    for y in y..y + h {
        run(f, x, y, w, pair.entry(0));
    }
}

/// A rounded rectangle of the pair's foreground, smooth against its background, `r` the corners' radius.
pub fn round(f: &mut Frame, pair: Pair, x: i32, y: i32, w: i32, h: i32, r: i32) {
    let full = pair.entry(3);
    // the corners' coverage once, for all four: how many of a pixel's four quarters are inside
    for cy in 0..r {
        for cx in 0..r {
            let mut n = 0;
            for (sx, sy) in [(1, 1), (3, 1), (1, 3), (3, 3)] {
                let (dx, dy) = (r * 4 - (cx * 4 + sx), r * 4 - (cy * 4 + sy));
                n += (dx * dx + dy * dy <= 16 * r * r) as u8;
            }
            if n > 0 {
                let c = pair.entry(n * 3 / 4);
                for px in [x + cx, x + w - 1 - cx] {
                    for py in [y + cy, y + h - 1 - cy] {
                        f.set(px, py, c);
                    }
                }
            }
        }
    }
    for py in 0..h {
        let inset = if py < r || py >= h - r { r } else { 0 };
        run(f, x + inset, y + py, w - 2 * inset, full);
    }
}

/// A drawing, 24 or 48 pixels square.
pub fn picture(f: &mut Frame, pair: Pair, which: Picture, size: i32, x: i32, y: i32) {
    let bits: &[u8] = if size == 24 { &icons::SIZE_24[which as usize] } else { &icons::SIZE_48[which as usize] };
    let stride = (size as usize).div_ceil(4);
    for row in 0..size {
        for col in 0..size {
            let cover = bits[row as usize * stride + col as usize / 4] >> (2 * (col % 4)) & 3;
            if cover != 0 {
                f.set(x + col, y + row, pair.entry(cover));
            }
        }
    }
}

pub fn text(f: &mut Frame, pair: Pair, font: &Font, s: &str, x: i32, y: i32) {
    ui::text(&mut Ink(f, pair), font, s, x, y, Style::Text);
}
pub fn centred(f: &mut Frame, pair: Pair, font: &Font, s: &str, x: i32, y: i32) {
    text(f, pair, font, s, x - ui::width(font, s) / 2, y);
}

/// A small drawing of [`ui`], in a pair's colours.
pub fn icon(f: &mut Frame, pair: Pair, which: ui::Icon, x: i32, y: i32) {
    ui::icon(&mut Ink(f, pair), which, x, y, 1, Style::Text);
}

/// A tile of the menu: a drawing and a name on a colour, ringed when chosen. `colour`: `None` for one that cannot be chosen.
pub struct Tile<'a> {
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
    pub picture: Picture,
    pub name: &'a str,
    pub colour: Option<u8>,
}

impl Tile<'_> {
    pub fn draw(&self, f: &mut Frame, chosen: bool) {
        let Tile { x, y, w, h, .. } = *self;
        if chosen {
            round(f, Pair::InkOnCream, x - 4, y - 4, w + 8, h + 8, 20);
            round(f, Pair::WhiteOnCream, x - 1, y - 1, w + 2, h + 2, 17);
        }
        let (on, inside) = match self.colour {
            Some(c) if chosen => (Pair::HueOnWhite(c), Pair::OnHue(c)),
            Some(c) => (Pair::HueOnCream(c), Pair::OnHue(c)),
            None => (Pair::GreyOnCream, Pair::WhiteOnGrey),
        };
        round(f, on, x, y, w, h, 16);
        picture(f, inside, self.picture, 48, x + (w - 48) / 2, y + (h - 48 - 28) / 2 + 2);
        // one size for the tiles of a row: smaller in the narrow ones of the menu; a long word is set a little closer
        let letters = self.name.chars().count() as i32 - 1;
        let font = if w < 90 { &font::SMALL } else { &font::TEXT };
        let width = ui::width(font, self.name);
        let ny = y + h - 30;
        if width <= w - 4 {
            centred(f, inside, font, self.name, x + w / 2, ny);
        } else {
            let mut at = x + (w - width + letters) / 2;
            for c in self.name.chars() {
                let mut one = [0; 4];
                let one = c.encode_utf8(&mut one);
                text(f, inside, font, one, at, ny);
                at += ui::width(font, one) - 1;
            }
        }
    }
}
