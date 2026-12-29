//! Colours, text and icons. Everything is drawn on a [`Canvas`]: the indexed screen picture of the menus, or straight onto a live
//! picture of the sensors, so that the overlay goes out with it and nothing tears.
use apx::keyicon::{Icon as Key, IconSize};
use crate::font::{Font, Glyph};
use apx::{
    Frame,
    camera::{LiveFrame, WIDTH},
    display::{Idx, Palette, Rgb, Turned},
};

/// A foreground on a background. On a live picture only the foreground counts.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Style {
    Text,
    Dim,
    Title,
    Bar,
    Selected,
    Card,
    Bad,
    Good,
}

const BACK: Rgb = Rgb::new(16, 24, 56);
const WHITE: Rgb = Rgb::new(255, 255, 255);
const YELLOW: Rgb = Rgb::new(255, 208, 48);
const PANEL: Rgb = Rgb::new(40, 54, 104);
const DARK: Rgb = Rgb::new(20, 20, 32);

impl Style {
    pub const ALL: [Style; 8] = [Style::Text, Style::Dim, Style::Title, Style::Bar, Style::Selected, Style::Card, Style::Bad, Style::Good];
    /// Foreground, background.
    const fn colours(self) -> (Rgb, Rgb) {
        match self {
            Style::Text => (WHITE, BACK),
            Style::Dim => (Rgb::new(150, 162, 200), BACK),
            Style::Title => (YELLOW, BACK),
            Style::Bar => (WHITE, PANEL),
            Style::Selected => (DARK, YELLOW),
            Style::Card => (WHITE, PANEL),
            Style::Bad => (Rgb::new(255, 90, 80), BACK),
            Style::Good => (Rgb::new(120, 230, 130), BACK),
        }
    }
    /// The foreground as a picture has it. From a table: it is asked for at every dot.
    pub fn yuv(self) -> (u8, u8, u8) {
        const YUV: [(u8, u8, u8); 8] = {
            let mut all = [(0, 0, 0); 8];
            let mut n = 0;
            while n < 8 {
                all[Style::ALL[n] as usize] = Style::ALL[n].colours().0.yuv();
                n += 1;
            }
            all
        };
        YUV[self as usize]
    }
}

/// Four palette entries a style, from the background to the foreground.
pub fn palette(new_year: bool) -> Palette {
    let mut p = Palette::black();
    for s in Style::ALL {
        let (fg, bg) = s.colours();
        for level in 0..4 {
            p.set(s as u8 * 4 + level, Rgb::mix(bg, fg, level as u32 * 256 / 3));
        }
    }
    crate::theme::add_to(&mut p, new_year);
    p
}

pub trait Canvas {
    /// One pixel: `cover` 0 (background) to 3 (all foreground).
    fn dot(&mut self, x: i32, y: i32, s: Style, cover: u8);
    /// A key's picture, its top left at (x, y). On a plain page: a disc of the style's colour with the symbol cut out of it.
    fn key(&mut self, key: Key, size: IconSize, x: i32, y: i32, s: Style) {
        key.shades(size, x, y, |x, y, level| self.dot(x, y, s, level));
    }
    fn rect(&mut self, x: i32, y: i32, w: i32, h: i32, s: Style) {
        for y in y..y + h {
            for x in x..x + w {
                self.dot(x, y, s, 3);
            }
        }
    }
}

impl Canvas for Frame {
    fn dot(&mut self, x: i32, y: i32, s: Style, cover: u8) {
        self.set(x, y, Idx(s as u8 * 4 + cover));
    }
}

/// Fills a rectangle with a style's background.
pub fn clear(frame: &mut Frame, x: i32, y: i32, w: i32, h: i32, s: Style) {
    for y in y..y + h {
        for x in x..x + w {
            frame.dot(x, y, s, 0);
        }
    }
}

/// A rectangle of one colour, by whole rows, on a picture `width` pixels wide: as [`Canvas::rect`]'s dots, many times faster.
fn fill(luma: &mut [u8], chroma: &mut [u8], width: usize, height: usize, (x, y, w, h): (i32, i32, i32, i32), s: Style) {
    let part = |from: i32, long: i32, most: usize| from.clamp(0, most as i32) as usize..(from + long).clamp(0, most as i32) as usize;
    let (columns, rows) = (part(x, w, width), part(y, h, height));
    if columns.is_empty() || rows.is_empty() {
        return;
    }
    let (fy, u, v) = s.yuv();
    for y in rows.clone() {
        luma[y * width..][columns.clone()].fill(fy);
    }
    for y in rows.start / 2..rows.end.div_ceil(2) {
        for pair in chroma[y * width..][columns.start & !1..columns.end.next_multiple_of(2)].chunks_exact_mut(2) {
            pair.copy_from_slice(&[v, u]);
        }
    }
}

/// The planes of a 320 x 240 NV21 picture as a canvas.
pub struct Planes<'a>(pub &'a mut [u8], pub &'a mut [u8]);

impl Canvas for Planes<'_> {
    fn dot(&mut self, x: i32, y: i32, s: Style, cover: u8) {
        if cover == 0 || x as u32 >= WIDTH as u32 || y as u32 >= 240 {
            return;
        }
        let (fy, u, v) = s.yuv();
        let (x, y) = (x as usize, y as usize);
        let at = &mut self.0[y * WIDTH + x];
        *at = ((*at as u32 * (3 - cover as u32) + fy as u32 * cover as u32) / 3) as u8;
        if cover >= 2 {
            let c = y / 2 * WIDTH + (x & !1);
            self.1[c] = v;
            self.1[c + 1] = u;
        }
    }
    fn rect(&mut self, x: i32, y: i32, w: i32, h: i32, s: Style) {
        fill(self.0, self.1, WIDTH, 240, (x, y, w, h), s);
    }
    /// Over a picture: a white disc with the symbol dark on it, whatever the style.
    fn key(&mut self, key: Key, size: IconSize, x: i32, y: i32, _: Style) {
        key.pixels(size, x, y, |x, y, cover, light| {
            if x as u32 >= WIDTH as u32 || y as u32 >= 240 {
                return;
            }
            let (x, y, cover, light) = (x as usize, y as usize, cover as u32, light as u32);
            let at = &mut self.0[y * WIDTH + x];
            *at = ((*at as u32 * (3 - cover) + 235 * light + 24 * (cover - light)) / 3) as u8;
            if cover >= 2 {
                self.1[y / 2 * WIDTH + (x & !1)..][..2].fill(128);
            }
        });
    }
}

impl Planes<'_> {
    /// Darkens a part, so that what is written on it can be read. `x`, `y`, `w` and `h` even.
    pub fn shade(&mut self, x: usize, y: usize, w: usize, h: usize) {
        for line in y..y + h {
            for v in &mut self.0[line * WIDTH + x..line * WIDTH + x + w] {
                *v = *v / 3 + 8;
            }
        }
        for line in y / 2..(y + h) / 2 {
            for v in &mut self.1[line * WIDTH + x..line * WIDTH + x + w] {
                *v = (*v / 2).wrapping_add(64);
            }
        }
    }
}

/// A live picture as a canvas.
pub struct Live<'a, 'b>(pub &'a mut LiveFrame<'b>);

impl Canvas for Live<'_, '_> {
    fn dot(&mut self, x: i32, y: i32, s: Style, cover: u8) {
        let (luma, chroma) = self.0.planes_mut();
        Planes(luma, chroma).dot(x, y, s, cover);
    }
    fn rect(&mut self, x: i32, y: i32, w: i32, h: i32, s: Style) {
        let (luma, chroma) = self.0.planes_mut();
        Planes(luma, chroma).rect(x, y, w, h, s);
    }
    fn key(&mut self, key: Key, size: IconSize, x: i32, y: i32, s: Style) {
        let (luma, chroma) = self.0.planes_mut();
        Planes(luma, chroma).key(key, size, x, y, s);
    }
}

/// A picture that can also be darkened: a live one, or one on its way to the screen.
pub trait Over: Canvas {
    fn luma(&mut self, x: usize, y: usize) -> &mut u8;
    /// Darkens a part, so that what is written on it can be read. `x`, `y`, `w` and `h` even.
    fn shade(&mut self, x: usize, y: usize, w: usize, h: usize);
}

impl Over for Live<'_, '_> {
    fn luma(&mut self, x: usize, y: usize) -> &mut u8 {
        &mut self.0.planes_mut().0[y * WIDTH + x]
    }
    fn shade(&mut self, x: usize, y: usize, w: usize, h: usize) {
        let (luma, chroma) = self.0.planes_mut();
        Planes(luma, chroma).shade(x, y, w, h);
    }
}

impl Canvas for Turned<'_> {
    fn dot(&mut self, x: i32, y: i32, s: Style, cover: u8) {
        if cover == 0 || x as u32 >= WIDTH as u32 || y as u32 >= 240 {
            return;
        }
        let (fy, u, v) = s.yuv();
        let (x, y) = (x as usize, y as usize);
        let at = self.luma(x, y);
        *at = ((*at as u32 * (3 - cover as u32) + fy as u32 * cover as u32) / 3) as u8;
        if cover >= 2 {
            self.chroma(x, y).copy_from_slice(&[v, u]);
        }
    }
}

impl Over for Turned<'_> {
    fn luma(&mut self, x: usize, y: usize) -> &mut u8 {
        Turned::luma(self, x, y)
    }
    fn shade(&mut self, x: usize, y: usize, w: usize, h: usize) {
        for x in x..x + w {
            for y in y..y + h {
                let at = self.luma(x, y);
                *at = *at / 3 + 8;
                if (x | y) & 1 == 0 {
                    self.chroma(x, y).iter_mut().for_each(|v| *v = (*v / 2).wrapping_add(64));
                }
            }
        }
    }
}

/// A picture to write on faintly (`1`), half (`2`) or fully (`3`), with a dark edge under what is written.
pub struct Faded<'a, T: Over>(pub &'a mut T, pub u8);

impl<T: Over> Canvas for Faded<'_, T> {
    fn dot(&mut self, x: i32, y: i32, s: Style, cover: u8) {
        let cover = (cover * self.1).div_ceil(3);
        if (x + 1) as u32 >= WIDTH as u32 || (y + 1) as u32 >= 240 || (x as u32) >= WIDTH as u32 || (y as u32) >= 240 {
            return;
        }
        let under = self.0.luma((x + 1) as usize, (y + 1) as usize);
        *under -= (*under as u32 * cover as u32 / 8) as u8;
        self.0.dot(x, y, s, cover);
    }
}

fn glyph<'f>(font: &'f Font, c: char) -> &'f Glyph {
    let at = font.glyphs.binary_search_by_key(&(c as u32), |g| g.c as u32);
    &font.glyphs[at.unwrap_or(('?' as u32 - ' ' as u32) as usize)]
}

pub fn width(font: &Font, s: &str) -> i32 {
    s.chars().map(|c| if Key::from_marker(c).is_some() { key_size(font).advance() } else { glyph(font, c).advance as i32 }).sum()
}

/// The size a key's picture takes in a line of this font.
fn key_size(font: &Font) -> IconSize {
    if core::ptr::eq(font, &crate::font::SMALL) { IconSize::Small } else { IconSize::Large }
}

/// Writes `s` with its top left corner at (x, y). A key's marker (`apx::keyicon`: `↩` for BACK and so on) shows the key's picture:
/// nothing on screen names a key in words.
pub fn text(d: &mut impl Canvas, font: &Font, s: &str, mut x: i32, y: i32, style: Style) {
    for c in s.chars() {
        if let Some(key) = Key::from_marker(c) {
            let size = key_size(font);
            d.key(key, size, x, y, style);
            x += size.advance();
            continue;
        }
        let g = glyph(font, c);
        let stride = (g.w as usize).div_ceil(4);
        for row in 0..g.h as usize {
            for col in 0..g.w as usize {
                let cover = font.bits[g.at as usize + row * stride + col / 4] >> (2 * (col % 4)) & 3;
                if cover != 0 {
                    d.dot(x + g.x as i32 + col as i32, y + g.y as i32 + row as i32, style, cover);
                }
            }
        }
        x += g.advance as i32;
    }
}

pub fn centred(d: &mut impl Canvas, font: &Font, s: &str, x: i32, y: i32, style: Style) {
    text(d, font, s, x - width(font, s) / 2, y, style);
}

#[derive(Clone, Copy)]
pub enum Icon {
    Camera,
    Card,
    Printer,
    Face,
    Usb,
    Save,
    Play,
    Video,
    Webcam,
    Torch,
}

/// 16 x 14 drawings, a bit a pixel, the left pixel in the highest bit.
const fn icon_rows(i: Icon) -> [u16; 14] {
    match i {
        Icon::Camera => [
            0x0000, 0x0fc0, 0x1fe0, 0x7ffe, 0xfffd, 0xf87f, 0xf33f, 0xe79f, 0xe79f, 0xf33f, 0xf87f, 0xffff, 0x7ffe, 0x0000,
        ],
        Icon::Card => [
            0x0ffc, 0x1ffc, 0x3554, 0x7554, 0x7ffc, 0x7ffc, 0x7ffc, 0x7ffc, 0x7ffc, 0x7ffc, 0x7ffc, 0x7ffc, 0x7ffc, 0x0000,
        ],
        Icon::Printer => [
            0x1ff8, 0x1008, 0x17e8, 0x1008, 0x7ffe, 0xffff, 0xfffb, 0xffff, 0xf00f, 0x17e8, 0x1008, 0x17e8, 0x1ff8, 0x0000,
        ],
        Icon::Usb => [
            0x0180, 0x03c0, 0x07e0, 0x0180, 0x19b8, 0x19b8, 0x1998, 0x0db0, 0x07e0, 0x0180, 0x0180, 0x03c0, 0x03c0, 0x0000,
        ],
        Icon::Save => [
            0x0180, 0x0180, 0x0180, 0x0180, 0x0180, 0x0ff0, 0x07e0, 0x03c0, 0x0180, 0x0000, 0xc003, 0xc003, 0xffff, 0xffff,
        ],
        Icon::Play => [
            0x0000, 0x1800, 0x1e00, 0x1f80, 0x1fe0, 0x1ff8, 0x1ffe, 0x1ffe, 0x1ff8, 0x1fe0, 0x1f80, 0x1e00, 0x1800, 0x0000,
        ],
        Icon::Video => [
            0x0000, 0x0000, 0x7fc0, 0xffe3, 0xffe7, 0xffef, 0xffff, 0xffff, 0xffef, 0xffe7, 0xffe3, 0x7fc0, 0x0000, 0x0000,
        ],
        Icon::Webcam => [
            0x07e0, 0x1818, 0x23c4, 0x2424, 0x4992, 0x4bd2, 0x4bd2, 0x4992, 0x2424, 0x23c4, 0x1818, 0x07e0, 0x0180, 0x1ff8,
        ],
        Icon::Face => [
            0x07e0, 0x1818, 0x2004, 0x4002, 0x4c32, 0x8c31, 0x8001, 0x8001, 0x9009, 0x4812, 0x47e2, 0x2004, 0x1818, 0x07e0,
        ],
        Icon::Torch => [
            0x01e0, 0x03c0, 0x03c0, 0x0780, 0x0780, 0x0ff0, 0x0fe0, 0x01c0, 0x0180, 0x0380, 0x0300, 0x0600, 0x0400, 0x0000,
        ],
    }
}

/// `scale` 1 gives 16 x 14 pixels.
pub fn icon(d: &mut impl Canvas, i: Icon, x: i32, y: i32, scale: i32, style: Style) {
    for (row, bits) in icon_rows(i).iter().enumerate() {
        for col in 0..16 {
            if bits & (0x8000 >> col) != 0 {
                d.rect(x + col * scale, y + row as i32 * scale, scale, scale, style);
            }
        }
    }
}

/// The battery, 24 x 13: its level in bars (`None`: not measured), and a mark when the camera is powered from outside.
pub fn battery(d: &mut impl Canvas, x: i32, y: i32, level: Option<u8>, external: bool) {
    for (dx, dy, w, h) in [(0, 0, 21, 2), (0, 11, 21, 2), (0, 2, 2, 9), (19, 2, 2, 9), (21, 4, 2, 5)] {
        d.rect(x + dx, y + dy, w, h, Style::Text);
    }
    let style = if level == Some(0) { Style::Bad } else { Style::Text };
    // five levels above the lowest, which shows one red line
    match level {
        Some(0) => d.rect(x + 3, y + 3, 2, 7, style),
        Some(n) => (0..n as i32).for_each(|i| d.rect(x + 3 + 3 * i, y + 3, 2, 7, style)),
        None => {}
    }
    if external {
        for (dx, dy, w) in [(10, 1, 3), (9, 3, 3), (8, 5, 6), (10, 7, 3), (9, 9, 3)] {
            d.rect(x + dx, y + dy, w, 2, Style::Title);
        }
    }
}

/// A photo's brightness plane as a canvas: white letters ([`Style::Text`]) or black (anything else).
pub struct Stamp<'a>(pub &'a mut [u8], pub &'a mut [u8]);

impl Canvas for Stamp<'_> {
    fn dot(&mut self, x: i32, y: i32, s: Style, cover: u8) {
        use apx::camera::{PHOTO_HEIGHT as H, PHOTO_WIDTH as W};
        if (x as u32) < W as u32 && (y as u32) < H as u32 {
            let (x, y) = (x as usize, y as usize);
            let to = if s == Style::Text { 255 } else { 0 };
            let at = &mut self.0[y * W + x];
            *at = ((*at as u32 * (3 - cover as u32) + to * cover as u32) / 3) as u8;
            self.1[y / 2 * W + (x & !1)..][..2].fill(128);
        }
    }
}

/// A photo to draw on in colour, in its own pixels.
pub struct Large<'a>(pub &'a mut [u8], pub &'a mut [u8]);

impl Canvas for Large<'_> {
    fn dot(&mut self, x: i32, y: i32, s: Style, cover: u8) {
        use apx::camera::{PHOTO_HEIGHT as H, PHOTO_WIDTH as W};
        if cover == 0 || x as u32 >= W as u32 || y as u32 >= H as u32 {
            return;
        }
        let (fy, u, v) = s.yuv();
        let (x, y) = (x as usize, y as usize);
        let at = &mut self.0[y * W + x];
        *at = ((*at as u32 * (3 - cover as u32) + fy as u32 * cover as u32) / 3) as u8;
        if cover >= 2 {
            self.1[y / 2 * W + (x & !1)..][..2].copy_from_slice(&[v, u]);
        }
    }
    fn rect(&mut self, x: i32, y: i32, w: i32, h: i32, s: Style) {
        use apx::camera::{PHOTO_HEIGHT as H, PHOTO_WIDTH as W};
        fill(self.0, self.1, W, H, (x, y, w, h), s);
    }
}

/// A photo to write on at twice the size, to be read on the screen, which shows it at half. Coordinates are the screen's.
pub struct Doubled<'a>(pub Stamp<'a>);

impl Canvas for Doubled<'_> {
    fn dot(&mut self, x: i32, y: i32, s: Style, cover: u8) {
        for (dx, dy) in [(0, 0), (1, 0), (0, 1), (1, 1)] {
            self.0.dot(2 * x + dx, 2 * y + dy, s, cover);
        }
    }
    fn key(&mut self, key: Key, size: IconSize, x: i32, y: i32, _: Style) {
        key.pixels(size, x, y, |x, y, cover, light| {
            self.dot(x, y, Style::Text, light);
            self.dot(x, y, Style::Dim, cover - light);
        });
    }
}

/// A line across, for something that is off.
pub fn strike(d: &mut impl Canvas, x: i32, y: i32, style: Style) {
    for i in 0..15 {
        d.rect(x + i, y + 13 - i * 13 / 15, 2, 2, style);
    }
}
