//! NV21 pictures to try the chip on: unsymmetrical, with the letters and corners that tell which way they came out.
use alloc::alloc::{Layout, alloc_zeroed};
use embedded_graphics::{
    mono_font::{MonoTextStyle, ascii::{FONT_6X10, FONT_10X20}},
    pixelcolor::Rgb888,
    prelude::*,
    primitives::Rectangle,
    text::{Alignment, Text},
};

/// Zeroed bytes on a cache line of their own, never given back.
pub fn bytes(n: usize) -> &'static mut [u8] {
    let n = n.next_multiple_of(64);
    // SAFETY: n > 0; the block is new and zeroed, and never freed.
    unsafe {
        let p = alloc_zeroed(Layout::from_size_align(n, 64).unwrap());
        assert!(!p.is_null(), "no memory");
        core::slice::from_raw_parts_mut(p, n)
    }
}

pub const RED: Rgb888 = Rgb888::new(255, 0, 0);
pub const GREEN: Rgb888 = Rgb888::new(0, 220, 0);
pub const YELLOW: Rgb888 = Rgb888::new(255, 230, 0);
pub const CYAN: Rgb888 = Rgb888::new(0, 230, 255);
pub const WHITE: Rgb888 = Rgb888::new(255, 255, 255);
pub const NAVY: Rgb888 = Rgb888::new(0, 0, 110);
/// Around every picture in memory: seen on the screen, it means that the chip read outside of it.
pub const OUTSIDE: Rgb888 = Rgb888::new(255, 0, 255);

/// How bright every colour is: at more the webcam that looks at the screen sees white only.
pub const PERCENT: u32 = 30;
fn yuv(c: Rgb888) -> (u8, u8, u8) {
    let [r, g, b] = [c.r(), c.g(), c.b()].map(|v| (v as u32 * PERCENT / 100) as i32);
    let y = (77 * r + 150 * g + 29 * b) >> 8;
    let clip = |v: i32| v.clamp(0, 255) as u8;
    (clip(y), clip(((r - y) * 183 >> 8) + 128), clip(((b - y) * 144 >> 8) + 128))
}

pub struct Nv {
    pub w: u32,
    pub h: u32,
    pub pitch: u32,
    y: &'static mut [u8],
    vu: &'static mut [u8],
    /// Where the picture starts in the planes.
    at_y: usize,
    at_vu: usize,
}
impl Nv {
    /// With a margin of 32 lines and 64 pixels: the rotation engine takes planes at multiples of 64.
    pub fn new(w: u32, h: u32) -> Nv {
        let pitch = (w + 128).next_multiple_of(32);
        let size = (pitch * (h + 64)) as usize;
        let n = Nv { w, h, pitch, y: bytes(size), vu: bytes(size / 2), at_y: (32 * pitch + 64) as usize, at_vu: (16 * pitch + 64) as usize };
        let (y, v, u) = yuv(OUTSIDE);
        n.y.fill(y);
        n.vu.chunks_exact_mut(2).for_each(|c| c.copy_from_slice(&[v, u]));
        n
    }
    pub fn luma(&self) -> u32 {
        self.y.as_ptr() as u32 + self.at_y as u32
    }
    pub fn chroma(&self) -> u32 {
        self.vu.as_ptr() as u32 + self.at_vu as u32
    }
    pub fn clean(&self) {
        apx::hw::cache::clean_slice(self.y);
        apx::hw::cache::clean_slice(self.vu);
    }
    fn rect(&mut self, x: i32, y: i32, w: u32, h: u32, c: Rgb888) {
        let _ = self.fill_solid(&Rectangle::new(Point::new(x, y), Size::new(w, h)), c);
    }
    /// Red at the top left, green at the top right, yellow at the bottom left, light blue at the bottom right; an F; fine lines at the right of it.
    pub fn figure(w: u32, h: u32) -> Nv {
        let mut n = Nv::new(w, h);
        let (wi, hi) = (w as i32, h as i32);
        n.rect(0, 0, w, h, NAVY);
        let c = (w.min(h) / 4) & !1;
        n.rect(0, 0, c, c, RED);
        n.rect(wi - c as i32, 0, c, c, GREEN);
        n.rect(0, hi - c as i32, c, c, YELLOW);
        n.rect(wi - c as i32, hi - c as i32, c, c, CYAN);
        let t = (h / 9).max(2) & !1; // the F's strokes
        let (x, y, fh) = (wi * 3 / 8 & !1, hi / 8 & !1, h * 3 / 4);
        n.rect(x, y, t, fh, WHITE);
        n.rect(x, y, w / 4, t, WHITE);
        n.rect(x, y + (fh as i32 * 2 / 5 & !1), w / 6, t, WHITE);
        n
    }
    /// The whole screen's: the figure, with words.
    pub fn words(w: u32, h: u32) -> Nv {
        let mut n = Nv::figure(w, h);
        let (wi, hi) = (w as i32, h as i32);
        let style = MonoTextStyle::new(&FONT_10X20, WHITE);
        let small = MonoTextStyle::new(&FONT_6X10, YELLOW);
        let c = (w.min(h) / 4) as i32;
        for (s, x, y, a) in [("TOP LEFT", c + 4, 18, Alignment::Left), ("BOTTOM RIGHT", wi - c - 4, hi - 6, Alignment::Right)] {
            let _ = Text::with_alignment(s, Point::new(x, y), style, a).draw(&mut n);
        }
        for i in 0..hi / 20 {
            let mut b = [0u8; 2];
            b[0] = b'0' + (i / 10) as u8;
            b[1] = b'0' + (i % 10) as u8;
            let _ = Text::new(core::str::from_utf8(&b).unwrap(), Point::new(wi * 3 / 4, i * 20 + 10), small).draw(&mut n);
        }
        // fine lines, which show what a filter does
        for i in 0..20 {
            n.rect(wi * 5 / 8 + i, hi / 2, 1, 40, if i % 4 < 2 { WHITE } else { NAVY });
            n.rect(wi * 5 / 8, hi / 2 + 50 + i, 20, 1, if i % 4 < 2 { WHITE } else { NAVY });
        }
        n
    }
}
impl OriginDimensions for Nv {
    fn size(&self) -> Size {
        Size::new(self.w, self.h)
    }
}
impl DrawTarget for Nv {
    type Color = Rgb888;
    type Error = core::convert::Infallible;
    fn draw_iter<I: IntoIterator<Item = Pixel<Rgb888>>>(&mut self, pixels: I) -> Result<(), Self::Error> {
        for Pixel(p, c) in pixels {
            if p.x < 0 || p.y < 0 || p.x >= self.w as i32 || p.y >= self.h as i32 {
                continue;
            }
            let (x, y) = (p.x as usize, p.y as usize);
            let (l, v, u) = yuv(c);
            self.y[self.at_y + y * self.pitch as usize + x] = l;
            let i = self.at_vu + y / 2 * self.pitch as usize + (x & !1);
            self.vu[i] = v;
            self.vu[i + 1] = u;
        }
        Ok(())
    }
}
