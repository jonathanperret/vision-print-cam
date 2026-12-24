//! The shared look: sixteen fixed palette entries (16..255 belong to each screen), text helpers, the header and footer bands.
use apx::display::{Frame, HEIGHT, Idx, Palette, Rgb, WIDTH};
use apx::keyicon::{self, Shades};
use embedded_graphics::{
    mono_font::{MonoFont, MonoTextStyle, MonoTextStyleBuilder},
    prelude::*,
    primitives::{PrimitiveStyle, Rectangle},
    text::{Alignment, Baseline, Text, TextStyleBuilder},
};

pub const BLACK: Idx = Idx(0);
pub const WHITE: Idx = Idx(1);
pub const INK: Idx = Idx(2);
pub const PANEL: Idx = Idx(3);
pub const LINE: Idx = Idx(4);
pub const DIM: Idx = Idx(5);
pub const TEXT: Idx = Idx(6);
pub const ACCENT: Idx = Idx(7);
pub const ACCENT_DARK: Idx = Idx(8);
#[allow(dead_code)]
pub const GREEN: Idx = Idx(9);
pub const RED: Idx = Idx(10);
pub const YELLOW: Idx = Idx(11);
pub const BLUE: Idx = Idx(12);
#[allow(dead_code)]
pub const CYAN: Idx = Idx(13);
#[allow(dead_code)]
pub const MAGENTA: Idx = Idx(14);
pub const SHADOW: Idx = Idx(15);

// Shades of the keys' icons, a colour over a background: two entries each, from 240, set by `base_palette`.
pub const DIM_ON_SHADOW: Shades<Idx> = [Idx(240), Idx(241), DIM];
pub const TEXT_ON_SHADOW: Shades<Idx> = [Idx(242), Idx(243), TEXT];
pub const ACCENT_ON_SHADOW: Shades<Idx> = [Idx(244), Idx(245), ACCENT];
pub const TEXT_ON_BLACK: Shades<Idx> = [Idx(246), Idx(247), TEXT];
pub const TEXT_ON_PANEL: Shades<Idx> = [Idx(248), Idx(249), TEXT];
pub const BLACK_ON_ACCENT: Shades<Idx> = [Idx(250), Idx(251), BLACK];
pub const DIM_ON_INK: Shades<Idx> = [Idx(252), Idx(253), DIM];

/// The fixed entries; a screen adds its own from 16 up (240 and above are the icons').
pub fn base_palette() -> Palette {
    let mut p = Palette::black();
    let c = [
        (0, 0, 0),
        (255, 255, 255),
        (14, 18, 28),
        (30, 36, 52),
        (70, 80, 104),
        (140, 150, 170),
        (232, 236, 242),
        (236, 110, 40),
        (110, 44, 14),
        (90, 214, 120),
        (232, 64, 60),
        (250, 212, 72),
        (84, 150, 250),
        (80, 222, 232),
        (222, 96, 222),
        (6, 8, 12),
    ];
    for (i, (r, g, b)) in c.into_iter().enumerate() {
        p.set(i as u8, Rgb::new(r, g, b));
    }
    for (shades, behind) in [
        (DIM_ON_SHADOW, SHADOW),
        (TEXT_ON_SHADOW, SHADOW),
        (ACCENT_ON_SHADOW, SHADOW),
        (TEXT_ON_BLACK, BLACK),
        (TEXT_ON_PANEL, PANEL),
        (BLACK_ON_ACCENT, ACCENT),
        (DIM_ON_INK, INK),
    ] {
        keyicon::palette_shades(&mut p, shades[0].0, behind.0, shades[2].0);
    }
    p
}

fn style(font: &'static MonoFont<'static>, c: Idx) -> MonoTextStyle<'static, Idx> {
    MonoTextStyle::new(font, c)
}

/// Text with its top left at (x, y).
pub fn text(f: &mut Frame, s: &str, x: i32, y: i32, font: &'static MonoFont<'static>, c: Idx) {
    let _ = Text::with_baseline(s, Point::new(x, y), style(font, c), Baseline::Top).draw(f);
}

/// Text on a filled background.
pub fn text_bg(f: &mut Frame, s: &str, x: i32, y: i32, font: &'static MonoFont<'static>, c: Idx, bg: Idx) {
    let st = MonoTextStyleBuilder::new().font(font).text_color(c).background_color(bg).build();
    let _ = Text::with_baseline(s, Point::new(x, y), st, Baseline::Top).draw(f);
}

/// Text centred on `cx`, top at `y`.
pub fn text_center(f: &mut Frame, s: &str, cx: i32, y: i32, font: &'static MonoFont<'static>, c: Idx) {
    let ts = TextStyleBuilder::new().alignment(Alignment::Center).baseline(Baseline::Top).build();
    let _ = Text::with_text_style(s, Point::new(cx, y), style(font, c), ts).draw(f);
}

/// Text with keys in it (keyicon's markers), its top left at (x, y).
pub fn keys(f: &mut Frame, s: &str, x: i32, y: i32, font: &'static MonoFont<'static>, shades: Shades<Idx>) {
    keyicon::text_shaded(f, s, Point::new(x, y), font, shades);
}

/// The same, centred on `cx`.
pub fn keys_center(f: &mut Frame, s: &str, cx: i32, y: i32, font: &'static MonoFont<'static>, shades: Shades<Idx>) {
    keyicon::text_center_shaded(f, s, cx, y, font, shades);
}

/// Text ending at `rx`, top at `y`.
pub fn text_right(f: &mut Frame, s: &str, rx: i32, y: i32, font: &'static MonoFont<'static>, c: Idx) {
    let ts = TextStyleBuilder::new().alignment(Alignment::Right).baseline(Baseline::Top).build();
    let _ = Text::with_text_style(s, Point::new(rx, y), style(font, c), ts).draw(f);
}

pub fn fill(f: &mut Frame, x: i32, y: i32, w: u32, h: u32, c: Idx) {
    let _ = Rectangle::new(Point::new(x, y), Size::new(w, h)).into_styled(PrimitiveStyle::with_fill(c)).draw(f);
}

pub fn frame_rect(f: &mut Frame, x: i32, y: i32, w: u32, h: u32, c: Idx) {
    let _ = Rectangle::new(Point::new(x, y), Size::new(w, h)).into_styled(PrimitiveStyle::with_stroke(c, 1)).draw(f);
}

pub const HEADER_H: i32 = 20;
pub const FOOTER_Y: i32 = HEIGHT as i32 - 16;

/// The top band: the screen's name in the accent colour, something on the right (frame rate, score).
pub fn header(f: &mut Frame, title: &str, right: &str) {
    use embedded_graphics::mono_font::ascii::{FONT_7X13, FONT_9X15_BOLD};
    fill(f, 0, 0, WIDTH as u32, HEADER_H as u32, SHADOW);
    fill(f, 0, HEADER_H, WIDTH as u32, 1, ACCENT_DARK);
    text(f, title, 8, 3, &FONT_9X15_BOLD, ACCENT);
    text_right(f, right, WIDTH as i32 - 8, 4, &FONT_7X13, DIM);
}

/// The bottom band: what the keys do here.
pub fn footer(f: &mut Frame, hint: &str) {
    use embedded_graphics::mono_font::ascii::FONT_6X10;
    fill(f, 0, FOOTER_Y, WIDTH as u32, 16, SHADOW);
    keys(f, hint, 6, FOOTER_Y + 3, &FONT_6X10, DIM_ON_SHADOW);
}

/// "Hold POWER to leave", with progress, while POWER is held.
pub fn power_overlay(f: &mut Frame, held_ms: u32) {
    use embedded_graphics::mono_font::ascii::FONT_7X13;
    let (x, y, w, h) = (60, 96, 200u32, 48u32);
    fill(f, x, y, w, h, SHADOW);
    frame_rect(f, x, y, w, h, ACCENT);
    keys_center(f, "HOLD ⏻ TO LEAVE", 160, y + 8, &FONT_7X13, TEXT_ON_SHADOW);
    let done = (held_ms.min(3000) * 176 / 3000) as u32;
    fill(f, x + 12, y + 28, 176, 8, PANEL);
    fill(f, x + 12, y + 28, done, 8, ACCENT);
}
