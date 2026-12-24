//! The screen: a 320 x 240 picture of palette indices that the program draws in ([`Frame`], an embedded-graphics `DrawTarget`),
//! a 256-colour [`Palette`], and [`Display::present`], which turns the picture into the NV21 planes the SDK's compositor DMA takes
//! and queues them. Two plane sets are used in turn (as in the DOOM port), so the next picture can be drawn while one is sent.
use crate::hold::{self, Layout, Under};
use crate::{nv21, sys};
use crate::time::Instant;
use core::convert::Infallible;
use embedded_graphics::{
    Pixel,
    draw_target::DrawTarget,
    geometry::{OriginDimensions, Size},
    pixelcolor::{PixelColor, raw::RawU8},
    geometry::Dimensions,
    prelude::RawData,
    primitives::Rectangle,
};

pub const WIDTH: usize = 320;
pub const HEIGHT: usize = 240;

/// A palette index: the colour type of [`Frame`].
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Idx(pub u8);

impl PixelColor for Idx {
    type Raw = RawU8;
}
impl From<RawU8> for Idx {
    fn from(raw: RawU8) -> Self {
        Idx(raw.into_inner())
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Rgb {
    pub r: u8,
    pub g: u8,
    pub b: u8,
}

impl Rgb {
    pub const fn new(r: u8, g: u8, b: u8) -> Self {
        Rgb { r, g, b }
    }
    /// `a` at t = 0, `b` at t = 256.
    pub const fn mix(a: Rgb, b: Rgb, t: u32) -> Rgb {
        const fn m(x: u8, y: u8, t: u32) -> u8 {
            ((x as u32 * (256 - t) + y as u32 * t) >> 8) as u8
        }
        Rgb::new(m(a.r, b.r, t), m(a.g, b.g, t), m(a.b, b.b, t))
    }
    /// Full-range BT.601, as the SDK's NV21 path and the DOOM port use it.
    pub const fn yuv(self) -> (u8, u8, u8) {
        let (r, g, b) = (self.r as i32, self.g as i32, self.b as i32);
        let y = (77 * r + 150 * g + 29 * b) >> 8;
        let u = ((-43 * r - 85 * g + 128 * b) >> 8) + 128;
        let v = ((128 * r - 107 * g - 21 * b) >> 8) + 128;
        (clamp(y), clamp(u), clamp(v))
    }
}

const fn clamp(v: i32) -> u8 {
    if v < 0 { 0 } else if v > 255 { 255 } else { v as u8 }
}

/// 256 colours.
#[derive(Clone)]
pub struct Palette {
    colors: [Rgb; 256],
}

impl Palette {
    pub const fn black() -> Self {
        Palette { colors: [Rgb::new(0, 0, 0); 256] }
    }
    pub fn set(&mut self, index: u8, color: Rgb) {
        self.colors[index as usize] = color;
    }
    pub fn get(&self, index: u8) -> Rgb {
        self.colors[index as usize]
    }
    /// Fills `first..=last` with a gradient through `stops` (at least two), evenly spaced.
    pub fn gradient(&mut self, first: u8, last: u8, stops: &[Rgb]) {
        let n = (last - first) as u32;
        let segments = (stops.len() - 1) as u32;
        for i in 0..=n {
            let pos = if n == 0 { 0 } else { i * segments * 256 / n };
            let s = ((pos >> 8) as usize).min(stops.len() - 2);
            let t = pos - ((s as u32) << 8);
            self.colors[(first as u32 + i) as usize] = Rgb::mix(stops[s], stops[s + 1], t);
        }
    }
}

/// The rows of a frame [`Display::present_latest`] shows as a label.
pub const LABEL_ROWS: usize = 24;

#[repr(C, align(32))]
struct FrameBuf([u8; WIDTH * HEIGHT]);

// NOLOAD: in the 768 KiB bank, never stored in the image.
static mut FRAME_BUF: FrameBuf = FrameBuf([0; WIDTH * HEIGHT]);

/// The picture: one byte (a palette index) per pixel, rows of 320, top left first, as the camera is held for a landscape picture.
pub struct Frame {
    px: &'static mut [u8; WIDTH * HEIGHT],
}

impl Frame {
    pub(crate) fn take() -> Self {
        // SAFETY: called once, from Board::init.
        let px = unsafe { &mut (*&raw mut FRAME_BUF).0 };
        px.fill(0);
        Frame { px }
    }
    pub fn pixels(&self) -> &[u8; WIDTH * HEIGHT] {
        self.px
    }
    pub fn pixels_mut(&mut self) -> &mut [u8; WIDTH * HEIGHT] {
        self.px
    }
    pub fn set(&mut self, x: i32, y: i32, c: Idx) {
        if (x as u32) < WIDTH as u32 && (y as u32) < HEIGHT as u32 {
            self.px[y as usize * WIDTH + x as usize] = c.0;
        }
    }
    pub fn get(&self, x: i32, y: i32) -> Idx {
        if (x as u32) < WIDTH as u32 && (y as u32) < HEIGHT as u32 { Idx(self.px[y as usize * WIDTH + x as usize]) } else { Idx(0) }
    }
}

impl OriginDimensions for Frame {
    fn size(&self) -> Size {
        Size::new(WIDTH as u32, HEIGHT as u32)
    }
}

impl DrawTarget for Frame {
    type Color = Idx;
    type Error = Infallible;

    fn draw_iter<I: IntoIterator<Item = Pixel<Idx>>>(&mut self, pixels: I) -> Result<(), Infallible> {
        for Pixel(p, c) in pixels {
            if (p.x as u32) < WIDTH as u32 && (p.y as u32) < HEIGHT as u32 {
                self.px[p.y as usize * WIDTH + p.x as usize] = c.0;
            }
        }
        Ok(())
    }

    fn fill_solid(&mut self, area: &Rectangle, color: Idx) -> Result<(), Infallible> {
        let area = area.intersection(&self.bounding_box());
        if let Some(bottom_right) = area.bottom_right() {
            let (x0, x1) = (area.top_left.x as usize, bottom_right.x as usize + 1);
            for y in area.top_left.y as usize..=bottom_right.y as usize {
                self.px[y * WIDTH + x0..y * WIDTH + x1].fill(color.0);
            }
        }
        Ok(())
    }

    fn clear(&mut self, color: Idx) -> Result<(), Infallible> {
        self.px.fill(color.0);
        Ok(())
    }
}

#[repr(C, align(32))]
struct Planes {
    y: [[u8; WIDTH * HEIGHT]; 2],
    vu: [[u8; WIDTH * HEIGHT / 2]; 2],
}

static mut PLANES: Planes = Planes { y: [[0; WIDTH * HEIGHT]; 2], vu: [[0; WIDTH * HEIGHT / 2]; 2] };

/// Figures about the frames sent so far.
#[derive(Clone, Copy, Debug, Default)]
pub struct DisplayStats {
    pub frames: u32,
    /// Frames given up after 100 ms without the screen accepting them.
    pub dropped: u32,
    /// Time of the last palette-to-NV21 conversion.
    pub convert_us: u32,
    /// Time the last frame waited for the previous one to finish sending.
    pub wait_us: u32,
    /// The SDK's own counters.
    pub dma_transfers: u32,
    pub timeouts: u32,
}

/// A small picture for [`Display::present_with`]: NV21 as the screen takes it, `luma` then half as much chroma. `x`, `y`, `width` and the
/// height are even; an odd `x` or `y` is rounded down. Columns outside the screen are left out.
#[cfg(feature = "te-sync")]
pub struct Picture<'a> {
    pub x: i32,
    pub y: i32,
    pub width: usize,
    pub nv21: &'a [u8],
}

#[cfg(feature = "te-sync")]
impl Picture<'_> {
    fn place(&self, out: &mut Panel, rows: &core::ops::Range<usize>) {
        let (width, height) = (self.width, self.nv21.len() * 2 / 3 / self.width.max(1));
        let (left, top) = (self.x & !1, self.y & !1);
        let (luma, chroma) = self.nv21.split_at(width * height);
        // The picture's rows that show.
        let clip = |y: usize| (y as i32 - top).clamp(0, height as i32) as usize;
        let (from, to) = (clip(rows.start), clip(rows.end.min(HEIGHT)));
        if from >= to {
            return;
        }
        let at = (top + from as i32) as usize;
        for i in 0..width {
            let x = left + i as i32;
            if !(0..WIDTH as i32).contains(&x) {
                continue;
            }
            let x = x as usize;
            let line = &mut out.luma[(WIDTH - 1 - x) * PANEL_PITCH + at..][..to - from];
            for (o, row) in line.iter_mut().zip(luma.chunks_exact(width).skip(from)) {
                *o = row[i];
            }
            if i % 2 == 0 {
                let line = &mut out.chroma[(WIDTH / 2 - 1 - x / 2) * PANEL_PITCH + at..][..to - from];
                for (o, row) in line.as_chunks_mut::<2>().0.iter_mut().zip(chroma.chunks_exact(width).skip(from / 2)) {
                    *o = [row[i], row[i + 1]];
                }
            }
        }
    }
}

/// What the POWER gauge covers in the last picture sent. The one Display uses it.
static mut UNDER: Under = Under::new();
/// A program that sent a picture within this time will send another with the gauge as it is by then; otherwise the last is sent again.
const STILL_MS: u32 = 250;
/// Between two of those.
const GAUGE_MS: u32 = 33;

/// The picture the screen shows, if it is still whole in memory.
#[derive(Clone, Copy)]
enum Last {
    None,
    /// Set 0 or 1 of [`PLANES`].
    Plain(usize),
    #[cfg(feature = "te-sync")]
    Turned,
}

/// The screen. Made by [`crate::Board::init`].
pub struct Display {
    last: Last,
    /// When the program sent it.
    sent: Instant,
    /// When the POWER gauge was last drawn in it; `None`: it is not in it.
    gauge: Option<Instant>,
    ready: bool,
    cur: usize,
    /// The palette for [`nv21::convert`].
    table: nv21::Table,
    stats: DisplayStats,
    /// The rotation [`Display::present`] sends in, when [`Display::present_live`] has switched the panel to its own order.
    #[cfg(feature = "te-sync")]
    rotated: Option<sys::apx_display_rotation>,
    /// [`Display::set_tear_free`].
    #[cfg(feature = "te-sync")]
    tear_free: bool,
}

impl Display {
    pub(crate) fn init() -> Self {
        unsafe { sys::apx_display_init() };
        let start = Instant::now();
        // The panel needs about 0.5 s (reset sequence and its command table).
        while unsafe { sys::apx_display_status() } != sys::apx_display_state_APX_DISPLAY_READY {
            crate::service();
            if unsafe { sys::apx_display_status() } == sys::apx_display_state_APX_DISPLAY_ERROR || start.ms_since() > 3000 {
                crate::println!("apx: display did not start");
                break;
            }
        }
        let ready = unsafe { sys::apx_display_status() } == sys::apx_display_state_APX_DISPLAY_READY;
        // SAFETY: the planes belong to the one Display; no transfer has been started yet.
        let planes = unsafe { &mut *&raw mut PLANES };
        for i in 0..2 {
            planes.y[i].fill(0);
            planes.vu[i].fill(128);
        }
        let mut d = Display { last: Last::None, sent: start, gauge: None, ready, cur: 0, table: [nv21::entry(0, 128, 128); 256], stats: DisplayStats::default(),
            #[cfg(feature = "te-sync")]
            rotated: None,
            #[cfg(feature = "te-sync")]
            tear_free: false,
        };
        d.set_palette(&Palette::black());
        d
    }

    pub fn ready(&self) -> bool {
        self.ready
    }

    /// Takes effect at the next [`present`](Self::present).
    pub fn set_palette(&mut self, palette: &Palette) {
        for i in 0..256 {
            let (y, u, v) = palette.colors[i].yuv();
            self.table[i] = nv21::entry(y, u, v);
        }
    }

    /// How [`present`](Self::present) sends a frame. Without this (the default) the picture is rotated by the panel itself and sent at
    /// once: the fastest, but the panel's refresh runs across it and a change shows a diagonal tear. With it, the picture is turned into
    /// the panel's own order and sent from the panel's tearing-effect event, as the live pictures are: no tearing, but the turn has one
    /// buffer only, so it waits for the transfer before it. For menus and other pages that are drawn on a change; a game that redraws
    /// all the time loses frames. The first frame measures the panel's period, which takes about five refreshes.
    #[cfg(feature = "te-sync")]
    pub fn set_tear_free(&mut self, on: bool) {
        self.tear_free = on;
    }

    /// Converts `frame` with the current palette and queues it. Waits while the previous frame is still being sent, serving the
    /// board; gives the frame up after 100 ms. Returns whether it was queued.
    pub fn present(&mut self, frame: &Frame) -> bool {
        self.present_and(frame, &mut || {})
    }

    /// [`present`](Self::present), calling `between` about every half millisecond of the conversion (not for a tear-free picture).
    pub fn present_and(&mut self, frame: &Frame, between: &mut dyn FnMut()) -> bool {
        if !self.ready {
            return false;
        }
        #[cfg(feature = "te-sync")]
        if self.tear_free {
            return self.present_turned(|d, panel| d.convert_panel(frame.px, panel));
        }
        // After a turned picture, which lies across both sets.
        #[cfg(feature = "te-sync")]
        if self.rotated.is_some() && !wait_idle() {
            self.stats.dropped += 1;
            return false;
        }
        let cur = self.cur;
        crate::remote::screen_writing();
        // SAFETY: set `cur` is not being sent: the previous present() was accepted, so the transfer before it (from this set) ended.
        let planes = unsafe { &mut *&raw mut PLANES };
        let t0 = Instant::now();
        self.convert(frame.px, &mut planes.y[cur], &mut planes.vu[cur], between);
        self.gauge = put_gauge(Layout::Plain, &mut planes.y[cur], &mut planes.vu[cur]);
        self.last = Last::None; // until this one is accepted
        self.stats.convert_us = t0.us_since();
        let t1 = Instant::now();
        loop {
            #[cfg(feature = "te-sync")]
            if let Some(rotation) = self.rotated
                && unsafe { sys::apx_display_set_rotation(rotation) } == 0
            {
                self.rotated = None;
            }
            let r = unsafe {
                sys::apx_display_blit_nv21(
                    0,
                    0,
                    WIDTH as u32,
                    HEIGHT as u32,
                    planes.y[cur].as_ptr(),
                    planes.vu[cur].as_ptr(),
                    WIDTH as u32,
                )
            };
            if r == 0 {
                break;
            }
            crate::service();
            if t1.ticks_since() > crate::time::TICK_HZ / 10 {
                if unsafe { sys::apx_display_status() } == sys::apx_display_state_APX_DISPLAY_ERROR {
                    unsafe { sys::apx_display_init() };
                }
                self.stats.dropped += 1;
                self.stats.wait_us = t1.us_since();
                return false;
            }
        }
        self.stats.wait_us = t1.us_since();
        crate::remote::screen_linear(planes.y[cur].as_ptr(), planes.vu[cur].as_ptr(), WIDTH);
        self.stats.frames += 1;
        (self.last, self.sent) = (Last::Plain(cur), Instant::now());
        self.cur ^= 1;
        true
    }

    /// [`present`](Self::present) with [`Picture`]s over the frame, in their own colours, tear-free whatever
    /// [`set_tear_free`](Self::set_tear_free) says. They show between the rows `rows` (even) only.
    #[cfg(feature = "te-sync")]
    pub fn present_with(&mut self, frame: &Frame, pictures: &[Picture<'_>], rows: core::ops::Range<usize>) -> bool {
        self.ready
            && self.present_turned(|d, panel| {
                d.convert_panel(frame.px, panel);
                for p in pictures {
                    p.place(panel, &rows);
                }
            })
    }

    /// Waits until the screen's DMA is at rest (at most half a second). Returns whether it is.
    pub fn wait_idle(&self) -> bool {
        wait_idle()
    }

    /// Shows a live picture of the image sensors. The picture is turned in software into the panel's own order and its sending starts at
    /// the panel's tearing-effect event, as the preview image does on the camera (no tearing there; the turn took 13 ms). The first
    /// call measures the panel's period, which takes about five refreshes. [`present`](Self::present) can be used in between.
    #[cfg(feature = "camera")]
    pub fn present_live(&mut self, picture: &crate::camera::LiveFrame<'_>) -> bool {
        self.present_planes(picture.luma(), picture.chroma())
    }

    /// Shows a [`crate::jpeg::Picture`], the same way as a live picture.
    #[cfg(feature = "jpeg")]
    pub fn present_picture(&mut self, picture: &crate::jpeg::Picture) -> bool {
        self.present_planes(picture.luma(), picture.chroma())
    }

    /// Shows [`crate::camera::Camera::latest`], a 640 x 480 picture at half size, without waiting: `false`, and nothing done,
    /// while the picture before is still being sent. For video and the webcam, where the pictures' own way comes first: the board
    /// is served between the parts of the work (about 15 ms in all). `mark`: a red dot at the top left. `label`: a frame whose
    /// top [`LABEL_ROWS`] rows are shown across the bottom of the picture (the value being changed, say).
    #[cfg(feature = "camera")]
    pub fn present_latest(&mut self, picture: &crate::camera::Latest<'_>, mark: bool, label: Option<&Frame>) -> bool {
        if !self.ready || unsafe { sys::apx_display_status() } == sys::apx_display_state_APX_DISPLAY_BUSY {
            return false;
        }
        self.present_turned(|display, panel| {
            let (luma, chroma) = (picture.luma, picture.chroma);
            if let (Ok(l), Ok(c)) = (luma.try_into(), chroma.try_into()) {
                turn(l, c, panel);
            } else if let (Ok(l), Ok(c)) = (luma.try_into(), chroma.try_into()) {
                turn_half(l, c, panel);
            }
            if mark {
                dot(panel);
            }
            if let Some(frame) = label {
                band(frame.px, &display.table, panel);
            }
        })
    }

    #[cfg(feature = "camera")]
    fn present_planes(&mut self, luma: &[u8; WIDTH * HEIGHT], chroma: &[u8; WIDTH * HEIGHT / 2]) -> bool {
        self.ready && self.present_turned(|_, panel| turn(luma, chroma, panel))
    }

    /// Columns `from..to` of the lines `rows` (even, the first a multiple of 32 for the DMA; the screen is
    /// 320 x 240) as a photo has them, at half size, bright or
    /// dimmed; the rest of the screen stays. For a print's hook: it sends those lines alone, at once (no tearing-effect wait) and waits until they are sent,
    /// without [`crate::service`]. A few columns take well under a millisecond. The panel is left in its own order; any other
    /// picture sent later puts things back.
    /// Columns `from..to` of the lines `rows` (even, the first a multiple of 32 for the DMA; the screen is
    /// 320 x 240) as a photo has them, at half size, bright or
    /// dimmed; the rest of the screen stays. For a print's hook: it sends those lines alone, at once (no tearing-effect wait) and waits until they are sent,
    /// without [`crate::service`]. A few columns take well under a millisecond. The panel is left in its own order; any other
    /// picture sent later puts things back.
    #[cfg(feature = "camera")]
    pub fn uncover(&mut self, photo: &crate::camera::Photo<'_>, from: usize, to: usize, rows: core::ops::Range<usize>, dim: bool) -> bool {
        self.uncover_planes(photo.luma(), photo.chroma(), 2, from, to, rows, dim)
    }

    /// [`uncover`](Self::uncover) for a picture of the screen's size.
    #[cfg(all(feature = "camera", feature = "jpeg"))]
    pub fn uncover_picture(&mut self, picture: &crate::jpeg::Picture, from: usize, to: usize, rows: core::ops::Range<usize>, dim: bool) -> bool {
        self.uncover_planes(picture.luma(), picture.chroma(), 1, from, to, rows, dim)
    }

    /// `step`: how many times the screen's size the planes are.
    #[cfg(feature = "camera")]
    #[allow(clippy::too_many_arguments)]
    fn uncover_planes(&mut self, luma: &[u8], chroma: &[u8], step: usize, from: usize, to: usize, rows: core::ops::Range<usize>, dim: bool) -> bool {
        let top = rows.start & !31;
        let height = (rows.end.min(HEIGHT) - top) & !1;
        let (from, to) = (from & !1, to.min(WIDTH) & !1);
        if !self.ready || from >= to || !self.panel_order() {
            return false;
        }
        if raw::te_info_enabled() {
            raw::set_te_sync(false); // present_turned switches it on again
        }
        if !drain() {
            return false;
        }
        // SAFETY: no transfer runs; see present_turned.
        let panel = unsafe { &mut *(&raw mut PLANES).cast::<Panel>() };
        self.last = Last::None; // only these columns are in memory
        crate::remote::screen_writing();
        half(luma, chroma, step, panel, from, to, top..top + height, dim);
        let line = WIDTH - to;
        // SAFETY: the planes are static, and this waits for the transfer.
        let sent = unsafe {
            raw::blit(top as u32, line as u32, height as u32, (to - from) as u32, panel.luma.as_ptr().add(line * PANEL_PITCH + top),
                panel.chroma.as_ptr().add(line / 2 * PANEL_PITCH + top), PANEL_PITCH as u32)
        };
        crate::remote::screen_turned(panel.luma.as_ptr(), panel.chroma.as_ptr(), PANEL_PITCH);
        sent && drain()
    }

    /// The panel in its own order, the rotation it had kept for [`Display::present`].
    #[cfg(feature = "te-sync")]
    fn panel_order(&mut self) -> bool {
        if self.rotated.is_none() {
            let before = unsafe { sys::apx_display_get_rotation() };
            if !raw::set_panel_order() {
                return false;
            }
            self.rotated = Some(before);
            #[cfg(feature = "panic-handler")]
            HOME_ROTATION.store(before as u32, core::sync::atomic::Ordering::Relaxed);
        }
        true
    }

    /// Fills the panel-order planes with `fill` and sends them from the tearing-effect event.
    #[cfg(feature = "te-sync")]
    fn present_turned(&mut self, fill: impl FnOnce(&Display, &mut Panel)) -> bool {
        let t1 = Instant::now();
        if !wait_idle() {
            self.stats.dropped += 1;
            return false;
        }
        self.stats.wait_us = t1.us_since();
        if !self.panel_order() {
            return false;
        }
        if !raw::te_info_enabled() {
            raw::set_te_sync(true);
        }
        let t0 = Instant::now();
        // SAFETY: no transfer runs (wait_idle), so nothing reads the planes; Panel is bytes, no larger and no more aligned than Planes.
        let panel = unsafe { &mut *(&raw mut PLANES).cast::<Panel>() };
        crate::remote::screen_writing();
        crate::keys::read_through();
        fill(self, panel);
        self.gauge = put_gauge(Layout::Turned, &mut panel.luma, &mut panel.chroma);
        self.last = Last::None;
        crate::keys::read_through();
        self.stats.convert_us = t0.us_since();
        // SAFETY: the planes are static, and every present waits for this transfer before writing them.
        let sent = unsafe { raw::blit(0, 0, HEIGHT as u32, WIDTH as u32, panel.luma.as_ptr(), panel.chroma.as_ptr(), PANEL_PITCH as u32) };
        crate::remote::screen_turned(panel.luma.as_ptr(), panel.chroma.as_ptr(), PANEL_PITCH);
        if sent {
            self.stats.frames += 1;
            (self.last, self.sent) = (Last::Turned, Instant::now());
        } else {
            self.stats.dropped += 1;
        }
        sent
    }

    /// [`convert`](Self::convert) and [`turn`] in one pass: picture column x is panel line 319 - x. In bands of 16 rows, so that a
    /// panel line gets a cache line's worth at a time.
    #[cfg(feature = "te-sync")]
    fn convert_panel(&self, src: &[u8; WIDTH * HEIGHT], out: &mut Panel) {
        let t = &self.table;
        for (n, band) in src.as_chunks::<{ 16 * WIDTH }>().0.iter().enumerate() {
            let top = 16 * n;
            for x in (0..WIDTH).step_by(2) {
                let (left, right) = out.luma[(WIDTH - 2 - x) * PANEL_PITCH..][..2 * PANEL_PITCH].split_at_mut(PANEL_PITCH);
                // the line of column x comes after the line of column x + 1
                let (first, second) = (&mut right[top..top + 16], &mut left[top..top + 16]);
                let chroma = &mut out.chroma[(WIDTH / 2 - 1 - x / 2) * PANEL_PITCH + top..][..16];
                let rows = band.as_chunks::<{ 2 * WIDTH }>().0;
                let outs = first.as_chunks_mut::<2>().0.iter_mut().zip(second.as_chunks_mut::<2>().0).zip(chroma.as_chunks_mut::<2>().0);
                for (two, ((d0, d1), c)) in rows.iter().zip(outs) {
                    let at = |n: usize| t[two[n] as usize];
                    let (a, b, e, f) = (at(x), at(x + 1), at(WIDTH + x), at(WIDTH + x + 1));
                    *d0 = [a as u8, e as u8];
                    *d1 = [b as u8, f as u8];
                    // the means of V and U, as in nv21.rs
                    let sum = a + b + e + f;
                    let (v, u) = (sum >> 12, sum >> 22);
                    *c = [v as u8, u as u8];
                }
            }
        }
    }

    /// For a program that sends no new picture while POWER is held: sends the last one again with the gauge as it is now, or without it
    /// once POWER is up. Does not wait for the screen.
    pub(crate) fn refresh_gauge(&mut self) {
        let ms = hold::shown();
        let due = match (ms, self.gauge) {
            (None, None) => false,
            (Some(_), Some(drawn)) => drawn.ms_since() >= GAUGE_MS,
            _ => true,
        };
        if !due || self.sent.ms_since() < STILL_MS || unsafe { sys::apx_display_status() } != sys::apx_display_state_APX_DISPLAY_READY {
            return;
        }
        // SAFETY: the screen is READY, so no transfer reads the planes; Panel: see present_turned.
        let (layout, luma, chroma): (_, &mut [u8], &mut [u8]) = unsafe {
            match self.last {
                Last::None => return,
                Last::Plain(n) => (Layout::Plain, &mut (*&raw mut PLANES).y[n], &mut (*&raw mut PLANES).vu[n]),
                #[cfg(feature = "te-sync")]
                Last::Turned => {
                    let panel = &mut *(&raw mut PLANES).cast::<Panel>();
                    (Layout::Turned, &mut panel.luma, &mut panel.chroma)
                }
            }
        };
        let under = unsafe { &mut *&raw mut UNDER };
        match (ms, self.gauge) {
            (Some(ms), drawn) => {
                if drawn.is_none() {
                    under.keep(layout, luma, chroma);
                }
                hold::draw(ms, layout, luma, chroma);
                self.gauge = Some(Instant::now());
            }
            (None, _) => {
                under.put_back(layout, luma, chroma);
                self.gauge = None;
            }
        }
        let (width, height, pitch) = match layout {
            Layout::Plain => (WIDTH, HEIGHT, WIDTH),
            #[cfg(feature = "te-sync")]
            Layout::Turned => (HEIGHT, WIDTH, PANEL_PITCH),
        };
        unsafe { sys::apx_display_blit_nv21(0, 0, width as u32, height as u32, luma.as_ptr(), chroma.as_ptr(), pitch as u32) };
    }

    pub fn stats(&self) -> DisplayStats {
        let mut s = self.stats;
        unsafe {
            s.dma_transfers = sys::apx_display_dma_transfers();
            s.timeouts = sys::apx_display_timeouts();
        }
        s
    }

    /// The picture in `frame` to NV21.
    fn convert(&self, src: &[u8; WIDTH * HEIGHT], y: &mut [u8; WIDTH * HEIGHT], vu: &mut [u8; WIDTH * HEIGHT / 2], between: &mut dyn FnMut()) {
        // SAFETY: any bytes make a word and any word makes bytes. All three are aligned to 32 bytes (FrameBuf, Planes), so nothing is left over;
        // the assertion makes sure, since the CPU skips an unaligned access without a word.
        let ((a, src, b), (c, y, d), (e, vu, f)) = unsafe { (src.align_to::<u32>(), y.align_to_mut::<u32>(), vu.align_to_mut::<u32>()) };
        assert!(a.len() + b.len() + c.len() + d.len() + e.len() + f.len() == 0);
        const PART: usize = WIDTH / 4 * 16; // rows
        for ((src, y), vu) in src.chunks(PART).zip(y.chunks_mut(PART)).zip(vu.chunks_mut(PART / 2)) {
            nv21::convert::<{ WIDTH / 4 }>(&self.table, src, y, vu);
            between();
        }
    }
}

/// The POWER gauge over a picture about to be sent, if it is to be shown; says when, for [`Display::gauge`].
fn put_gauge(layout: Layout, luma: &mut [u8], chroma: &mut [u8]) -> Option<Instant> {
    let ms = hold::shown()?;
    // SAFETY: only the one Display comes here.
    unsafe { &mut *&raw mut UNDER }.keep(layout, luma, chroma);
    hold::draw(ms, layout, luma, chroma);
    Some(Instant::now())
}

/// See [`Display::wait_idle`].
pub(crate) fn wait_idle() -> bool {
    let start = Instant::now();
    while unsafe { sys::apx_display_status() } == sys::apx_display_state_APX_DISPLAY_BUSY {
        crate::service();
        if start.ms_since() > 500 {
            return false;
        }
    }
    true
}

/// Waits for the screen's DMA without serving anything else, 5 ms at most.
#[cfg(feature = "camera")]
fn drain() -> bool {
    let start = Instant::now();
    while unsafe { sys::apx_display_status() } == sys::apx_display_state_APX_DISPLAY_BUSY {
        unsafe { sys::apx_display_poll() };
        if start.ms_since() > 5 {
            return false;
        }
    }
    true
}

/// Columns `from..to` of the screen from a 640 x 480 NV21 picture, every other pixel, into their panel lines.
#[cfg(feature = "camera")]
#[allow(clippy::too_many_arguments)]
fn half(luma: &[u8], chroma: &[u8], step: usize, out: &mut Panel, from: usize, to: usize, rows: core::ops::Range<usize>, dim: bool) {
    let shade = |v: u8| if dim { v / 4 + 8 } else { v };
    let grey = |v: u8| if dim { v / 2 + 64 } else { v };
    for x in from..to {
        let line = &mut out.luma[(WIDTH - 1 - x) * PANEL_PITCH..][..HEIGHT];
        for (y, o) in line.iter_mut().enumerate().take(rows.end).skip(rows.start) {
            *o = shade(luma[step * step * WIDTH * y + step * x]);
        }
        if x & 1 == 0 {
            let line = &mut out.chroma[(WIDTH / 2 - 1 - x / 2) * PANEL_PITCH..][..HEIGHT];
            for (y, o) in line.as_chunks_mut::<2>().0.iter_mut().enumerate().take(rows.end / 2).skip(rows.start / 2) {
                let at = step * step * WIDTH * y + step * x;
                *o = [grey(chroma[at]), grey(chroma[at + 1])];
            }
        }
    }
}

/// The rotation [`Display::present`] began with, for the panic screen; `u32::MAX` while the panel is still in it.
#[cfg(all(feature = "te-sync", feature = "panic-handler"))]
static HOME_ROTATION: core::sync::atomic::AtomicU32 = core::sync::atomic::AtomicU32::new(u32::MAX);
#[cfg(feature = "te-sync")]
const PANEL_PITCH: usize = 256;
#[cfg(feature = "te-sync")]
#[repr(C, align(32))]
struct Panel {
    luma: [u8; PANEL_PITCH * WIDTH],
    chroma: [u8; PANEL_PITCH * WIDTH / 2],
}
/// The turned picture shares the memory of [`PLANES`]: only one of the two is ever being sent.
#[cfg(feature = "te-sync")]
const _: () = assert!(size_of::<Panel>() <= size_of::<Planes>() && align_of::<Panel>() <= align_of::<Planes>());

/// 640 x 480 NV21 at half size (every second pixel and line) into the panel's, as [`turn`]; the board is served between blocks.
#[cfg(feature = "camera")]
fn turn_half(luma: &[u8; 4 * WIDTH * HEIGHT], chroma: &[u8; 2 * WIDTH * HEIGHT], out: &mut Panel) {
    for (n, rows) in luma.as_chunks::<{ 64 * WIDTH }>().0.iter().enumerate() {
        for (x, line) in out.luma.as_chunks_mut::<PANEL_PITCH>().0.iter_mut().rev().enumerate() {
            for (o, two) in line[16 * n..16 * n + 16].iter_mut().zip(rows.as_chunks::<{ 4 * WIDTH }>().0) {
                *o = two[2 * x];
            }
        }
        crate::service();
    }
    for (n, rows) in chroma.as_chunks::<{ 32 * WIDTH }>().0.iter().enumerate() {
        for (x, line) in out.chroma.as_chunks_mut::<PANEL_PITCH>().0.iter_mut().rev().enumerate() {
            for (o, two) in line[16 * n..16 * n + 16].as_chunks_mut::<2>().0.iter_mut().zip(rows.as_chunks::<{ 4 * WIDTH }>().0) {
                *o = [two[4 * x], two[4 * x + 1]];
            }
        }
        crate::service();
    }
}

/// The frame's top rows across the bottom of the turned picture; the colour of a 2 x 2 block is that of its first pixel.
#[cfg(feature = "camera")]
fn band(src: &[u8; WIDTH * HEIGHT], table: &nv21::Table, out: &mut Panel) {
    for (y, row) in src.as_chunks::<WIDTH>().0.iter().take(LABEL_ROWS).enumerate() {
        let at = HEIGHT - LABEL_ROWS + y;
        for (x, &index) in row.iter().enumerate() {
            let entry = table[index as usize];
            out.luma[(WIDTH - 1 - x) * PANEL_PITCH + at] = entry as u8;
            if x % 2 == 0 && at % 2 == 0 {
                let c = (WIDTH / 2 - 1 - x / 2) * PANEL_PITCH + at;
                [out.chroma[c], out.chroma[c + 1]] = [(entry >> 10) as u8, (entry >> 20) as u8]; // NV21: V first
            }
        }
    }
}

/// A red square of 10 x 10 at the top left of the turned picture.
#[cfg(feature = "camera")]
fn dot(out: &mut Panel) {
    for x in 4..14 {
        out.luma[(WIDTH - 1 - x) * PANEL_PITCH + 4..][..10].fill(76);
    }
    for x in 2..7 {
        let line = &mut out.chroma[(WIDTH / 2 - 1 - x) * PANEL_PITCH + 4..][..10];
        line.as_chunks_mut::<2>().0.fill([255, 85]); // NV21: V first
    }
}

/// 320 x 240 NV21 into the panel's 240 x 320: picture column x is panel line 319 - x. In blocks, for the cache.
#[cfg(feature = "camera")]
fn turn(luma: &[u8; WIDTH * HEIGHT], chroma: &[u8; WIDTH * HEIGHT / 2], out: &mut Panel) {
    for (n, rows) in luma.as_chunks::<{ 16 * WIDTH }>().0.iter().enumerate() {
        for (x, line) in out.luma.as_chunks_mut::<PANEL_PITCH>().0.iter_mut().rev().enumerate() {
            for (o, row) in line[16 * n..16 * n + 16].iter_mut().zip(rows.as_chunks::<WIDTH>().0) {
                *o = row[x];
            }
        }
    }
    for (n, rows) in chroma.as_chunks::<{ 8 * WIDTH }>().0.iter().enumerate() {
        for (x, line) in out.chroma.as_chunks_mut::<PANEL_PITCH>().0.iter_mut().rev().enumerate() {
            for (o, row) in line[16 * n..16 * n + 16].as_chunks_mut::<2>().0.iter_mut().zip(rows.as_chunks::<WIDTH>().0) {
                *o = [row[2 * x], row[2 * x + 1]];
            }
        }
    }
}

/// The panic screen: dark red, the message in white. Drawn straight into plane set 0 once no transfer is running, with only the
/// SDK's own polls (the program's state may be half-updated).
#[cfg(feature = "panic-handler")]
pub(crate) fn show_panic(title: &str, lines: &[&str]) {
    use embedded_graphics::{
        mono_font::{MonoTextStyle, ascii::{FONT_10X20, FONT_7X13}},
        prelude::*,
        text::Text,
    };
    struct Luma<'a>(&'a mut [u8; WIDTH * HEIGHT]);
    impl OriginDimensions for Luma<'_> {
        fn size(&self) -> Size {
            Size::new(WIDTH as u32, HEIGHT as u32)
        }
    }
    impl DrawTarget for Luma<'_> {
        type Color = Idx;
        type Error = Infallible;
        fn draw_iter<I: IntoIterator<Item = Pixel<Idx>>>(&mut self, pixels: I) -> Result<(), Infallible> {
            for Pixel(p, c) in pixels {
                if (p.x as u32) < WIDTH as u32 && (p.y as u32) < HEIGHT as u32 {
                    self.0[p.y as usize * WIDTH + p.x as usize] = c.0;
                }
            }
            Ok(())
        }
    }
    let busy = || unsafe { sys::apx_display_status() } == sys::apx_display_state_APX_DISPLAY_BUSY;
    let start = Instant::now();
    while busy() && start.ms_since() < 200 {
        unsafe {
            sys::apx_display_poll();
            sys::apx_maintenance();
        }
    }
    if unsafe { sys::apx_display_status() } != sys::apx_display_state_APX_DISPLAY_READY {
        return;
    }
    #[cfg(feature = "te-sync")]
    {
        let home = HOME_ROTATION.load(core::sync::atomic::Ordering::Relaxed);
        if home != u32::MAX {
            unsafe { sys::apx_display_set_rotation(home as sys::apx_display_rotation) };
        }
    }
    // SAFETY: the program is stopped and no transfer runs.
    let planes = unsafe { &mut *&raw mut PLANES };
    let (by, bu, bv) = Rgb::new(120, 12, 16).yuv();
    planes.y[0].fill(by);
    for p in planes.vu[0].as_chunks_mut::<2>().0 {
        *p = [bv, bu];
    }
    crate::remote::screen_linear(planes.y[0].as_ptr(), planes.vu[0].as_ptr(), WIDTH);
    let mut t = Luma(&mut planes.y[0]);
    let _ = Text::new(title, Point::new(12, 30), MonoTextStyle::new(&FONT_10X20, Idx(255))).draw(&mut t);
    for (i, line) in lines.iter().enumerate() {
        let _ = Text::new(line, Point::new(12, 60 + 15 * i as i32), MonoTextStyle::new(&FONT_7X13, Idx(235))).draw(&mut t);
    }
    unsafe {
        sys::apx_display_blit_nv21(0, 0, WIDTH as u32, HEIGHT as u32, planes.y[0].as_ptr(), planes.vu[0].as_ptr(), WIDTH as u32);
    }
}

/// The panel's tearing-effect synchronisation and the raw NV21 path of the SDK, for programs that bring their own planes (the
/// preview). Feature `te-sync`: the two TE functions exist only in the standalone SDK (`appotech-sdk`, boards with `APX_LCD_TE_SYNC`).
#[cfg(feature = "te-sync")]
pub mod raw {
    use crate::sys;

    /// `struct apx_display_te_info` (appotech-sdk `include/appotech/display.h`). Times in ticks of 1/32768 s.
    #[repr(C)]
    #[derive(Clone, Copy, Debug, Default)]
    pub struct TeInfo {
        pub enabled: u32,
        pub synced: u32,
        pub timeouts: u32,
        pub last_wait_ticks: u32,
        pub max_wait_ticks: u32,
        pub period_ticks: u32,
    }
    unsafe extern "C" {
        fn apx_display_set_te_sync(enabled: i32) -> i32;
        fn apx_display_get_te_info(info: *mut TeInfo);
    }
    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    pub enum State {
        Off,
        Initializing,
        Ready,
        Busy,
        Error,
    }
    pub fn init() {
        unsafe { sys::apx_display_init() }
    }
    pub fn status() -> State {
        match unsafe { sys::apx_display_status() } {
            sys::apx_display_state_APX_DISPLAY_READY => State::Ready,
            sys::apx_display_state_APX_DISPLAY_BUSY => State::Busy,
            sys::apx_display_state_APX_DISPLAY_ERROR => State::Error,
            sys::apx_display_state_APX_DISPLAY_INITIALIZING => State::Initializing,
            _ => State::Off,
        }
    }
    /// MADCTL 00: the panel's own 240 x 320 order. Returns whether the driver took it.
    pub fn set_panel_order() -> bool {
        unsafe { sys::apx_display_set_rotation(sys::apx_display_rotation_APX_DISPLAY_ROTATE_0) == 0 }
    }
    /// Returns whether the driver took it (it needs READY; it measures the TE period, blocking about five refreshes).
    pub fn set_te_sync(on: bool) -> bool {
        unsafe { apx_display_set_te_sync(on as i32) == 0 }
    }
    pub fn te_info() -> TeInfo {
        let mut info = TeInfo::default();
        unsafe { apx_display_get_te_info(&mut info) };
        info
    }
    pub(crate) fn te_info_enabled() -> bool {
        te_info().enabled != 0
    }
    pub fn last_transfer_ticks() -> u32 {
        unsafe { sys::apx_display_last_transfer_ticks() }
    }
    /// Queues one NV21 frame. The planes must stay untouched until the status leaves `Busy`, hence `'static` and unsafe.
    ///
    /// # Safety
    /// The caller must not write `luma` or `chroma` before [`status`] is no longer `Busy`.
    pub unsafe fn blit_nv21(x: u32, y: u32, width: u32, height: u32, luma: *const u8, chroma: *const u8, pitch: u32) -> bool {
        // a whole screen is what a test's picture shows; parts of one are not followed
        match (x, y, width, height) {
            (0, 0, 320, 240) => crate::remote::screen_linear(luma, chroma, pitch as usize),
            (0, 0, 240, 320) => crate::remote::screen_turned(luma, chroma, pitch as usize),
            _ => {}
        }
        unsafe { blit(x, y, width, height, luma, chroma, pitch) }
    }
    /// # Safety
    /// As [`blit_nv21`].
    pub(super) unsafe fn blit(x: u32, y: u32, width: u32, height: u32, luma: *const u8, chroma: *const u8, pitch: u32) -> bool {
        unsafe { sys::apx_display_blit_nv21(x, y, width, height, luma, chroma, pitch) == 0 }
    }
}
