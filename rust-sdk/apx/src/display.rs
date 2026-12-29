//! The screen: a 320 x 240 picture of palette indices that the program draws in ([`Frame`], an embedded-graphics `DrawTarget`),
//! a 256-colour [`Palette`], and [`Display::present`], which turns the picture into the NV21 planes the compositor takes,
//! has the rotation engine turn them into the panel's order, and queues them for a moment without a tear. The next picture can be drawn meanwhile.
use crate::hold;
use crate::nv21;
use crate::time::Instant;
use jt5295::{
    lcd::{self, Order, State},
    rotate,
};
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
    /// Full-range BT.601, as the compositor takes it.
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

/// From colour numbers to NV21, two rows at a time, between the two even columns that `part` gives for the upper one.
fn convert_part(table: &nv21::Table, px: &[u8; WIDTH * HEIGHT], luma: &mut [u8], chroma: &mut [u8], part: impl Fn(usize) -> (usize, usize)) {
    for row in (0..HEIGHT).step_by(2) {
        let (from, to) = part(row);
        let (upper, lower) = (row * WIDTH, (row + 1) * WIDTH);
        for x in (from..to).step_by(2) {
            let at = |n: usize| table[px[n + x] as usize];
            let (a, b, c, d) = (at(upper), at(upper + 1), at(lower), at(lower + 1));
            (luma[upper + x], luma[upper + x + 1], luma[lower + x], luma[lower + x + 1]) = (a as u8, b as u8, c as u8, d as u8);
            let sum = a + b + c + d;
            (chroma[row / 2 * WIDTH + x], chroma[row / 2 * WIDTH + x + 1]) = ((sum >> 12) as u8, (sum >> 22) as u8);
        }
    }
}

/// The picture as the program makes it, and as the panel takes it: one is drawn while the other is sent. Other pictures use this memory in other ways,
/// see [`Last`].
#[repr(C, align(64))]
struct Planes {
    y: [u8; WIDTH * HEIGHT],
    vu: [u8; WIDTH * HEIGHT / 2],
    turned: Panel,
}

/// Not cleared at the start: [`Display::init`] fills what is shown before anything is drawn.
#[unsafe(link_section = ".noinit")]
static mut PLANES: Planes =
    Planes { y: [0; WIDTH * HEIGHT], vu: [0; WIDTH * HEIGHT / 2], turned: Panel { luma: [0; PANEL_PITCH * WIDTH], chroma: [0; PANEL_PITCH * WIDTH / 2] } };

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
    /// The driver's own counters.
    pub dma_transfers: u32,
    pub timeouts: u32,
}

/// A small picture for [`Display::present_with`]: NV21 as the screen takes it, `luma` then half as much chroma. `x`, `y`, `width` and the
/// height are even; an odd `x` or `y` is rounded down. Columns outside the screen are left out.
pub struct Picture<'a> {
    pub x: i32,
    pub y: i32,
    pub width: usize,
    pub nv21: &'a [u8],
}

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

/// A program that sent a picture within this time will send another, closed as far as it is by then; otherwise the last is sent again.
const STILL_MS: u32 = 250;
/// Between two of those.
const CLOSING_MS: u32 = 15;

/// The picture the screen shows, if it is still whole in memory.
#[derive(Clone, Copy)]
enum Last {
    None,
    /// In `y` and `vu` of [`PLANES`], and turned.
    Plain,
    /// A [`Panel`] at the start of [`PLANES`].
    Turned,
    /// One of the two of [`Display::planes_turned`] or [`Display::colours_turned`], which share their memory and take turns alike.
    TurnedRows,
}

/// The screen. Made by [`crate::Board::init`].
pub struct Display {
    last: Last,
    /// When the program sent it.
    sent: Instant,
    /// When it was last drawn closing into the eye ([`hold`]); `None`: it is whole.
    closing: Option<Instant>,
    ready: bool,
    cur: usize,
    /// The palette for [`nv21::convert`].
    table: nv21::Table,
    stats: DisplayStats,
    /// [`Display::set_tear_free`].
    tear_free: bool,
    /// The TE event has been looked for.
    te_measured: bool,
}

impl Display {
    pub(crate) fn init() -> Self {
        let ready = lcd::start(); // about 0.4 s
        if !ready {
            crate::println!("apx: display did not start");
        }
        // SAFETY: the planes belong to the one Display; no transfer has been started yet.
        let planes = unsafe { &mut *&raw mut PLANES };
        planes.y.fill(0);
        planes.vu.fill(128);
        let mut d = Display { last: Last::None, sent: Instant::now(), closing: None, ready, cur: 0, table: [nv21::entry(0, 128, 128); 256], stats: DisplayStats::default(), tear_free: false, te_measured: false };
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

    /// How [`present`](Self::present) sends a frame. No picture tears either way. Without this (the default) the rotation engine turns the picture, and the
    /// next is drawn while it is sent. With it, the CPU turns the picture, in one buffer, and it goes out from the panel's tearing-effect (TE) event: slower.
    /// Kept for the menus that were tried on the camera with it.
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
        if self.tear_free {
            return self.present_turned(|d, panel| d.convert_panel(frame.px, panel));
        }
        let Some((luma, chroma)) = self.next_planes() else { return false };
        let t0 = Instant::now();
        self.convert(frame.px, luma, chroma, between);
        self.stats.convert_us = t0.us_since();
        self.send_planes()
    }

    /// For a program that makes its pictures itself: the NV21 planes to draw the next one in (320 x 240; V before U), which
    /// [`present_drawn`](Self::present_drawn) then sends. They hold the picture sent last, unless it was a tear-free one of another kind. `None` if the
    /// screen did not start, or is still busy with a tear-free picture after half a second.
    pub fn planes(&mut self) -> Option<(&'static mut [u8; WIDTH * HEIGHT], &'static mut [u8; WIDTH * HEIGHT / 2])> {
        if !self.ready {
            return None;
        }
        self.next_planes()
    }

    /// For a picture that opens on another: puts `px`, colour numbers of `colours` (red, green, blue), in the planes, unsent, and then
    /// [`open`](Self::open) puts more and more of a frame over it. False if the screen is not ready.
    pub fn lay(&mut self, px: &[u8; WIDTH * HEIGHT], colours: impl Fn(u8) -> [u8; 3]) -> bool {
        let table: nv21::Table = core::array::from_fn(|i| {
            let [r, g, b] = colours(i as u8);
            let (y, u, v) = Rgb::new(r, g, b).yuv();
            nv21::entry(y, u, v)
        });
        let Some((luma, chroma)) = self.planes() else { return false };
        convert_part(&table, px, luma, chroma, |_| (0, WIDTH));
        true
    }
    /// Puts the top [`LABEL_ROWS`] rows of `frame` at the bottom of what the planes hold, as [`present_latest`](Self::present_latest) shows them.
    pub fn lay_label(&mut self, frame: &Frame) {
        let table = self.table;
        let Some((luma, chroma)) = self.planes() else { return };
        let top = HEIGHT - LABEL_ROWS;
        convert_part(&table, frame.px, &mut luma[top * WIDTH..], &mut chroma[top / 2 * WIDTH..], |row| (0, if row < LABEL_ROWS { WIDTH } else { 0 }));
    }
    /// Whether the screen has all of the picture before: another one can be sent without a wait.
    pub fn idle(&self) -> bool {
        lcd::state() != State::Busy
    }
    /// Puts what `frame` has inside a circle over what the planes hold, and queues that.
    pub fn open(&mut self, frame: &Frame, (x, y): (i32, i32), radius: i32) -> bool {
        let table = self.table;
        let Some((luma, chroma)) = self.planes() else { return false };
        convert_part(&table, frame.px, luma, chroma, |row| {
            let up = row as i32 + 1 - y;
            let half = if up.abs() >= radius { 0 } else { (radius * radius - up * up).isqrt() };
            ((x - half).clamp(0, WIDTH as i32) as usize & !1, (x + half).clamp(0, WIDTH as i32) as usize & !1)
        });
        self.present_drawn()
    }

    /// Queues what was drawn in [`planes`](Self::planes), as [`present`](Self::present) does.
    pub fn present_drawn(&mut self) -> bool {
        self.ready && self.send_planes()
    }

    /// For a program that makes its pictures itself and sends them all the time, without tearing: planes in the panel's own order for `rows` of the
    /// screen (even, 224 at most), and their pitch. Column x is line 319 - x, from `rows.start` down; its chroma is line 159 - x / 2. There are two sets, so
    /// that one is drawn while the other is sent. The rest of the screen stays as it is. `None` if the screen did not start or stays busy.
    pub fn planes_turned(&mut self, rows: core::ops::Range<usize>) -> Option<(&'static mut [u8], &'static mut [u8], usize)> {
        if rows.len() > MOST_ROWS {
            return None;
        }
        let pitch = (rows.len() + 31) & !31;
        let (luma, chroma) = self.next_turned(&rows)?.split_at_mut(pitch * WIDTH);
        Some((luma, &mut chroma[..pitch * WIDTH / 2], pitch))
    }

    /// The set of [`Last::TurnedRows`] that is not being sent.
    fn next_turned(&mut self, rows: &core::ops::Range<usize>) -> Option<&'static mut [u8]> {
        if !self.ready || rows.is_empty() || rows.end > HEIGHT || (rows.start | rows.end) & 1 != 0 {
            return None;
        }
        if !matches!(self.last, Last::TurnedRows) && !wait_idle() {
            self.stats.dropped += 1;
            return None;
        }
        self.last = Last::TurnedRows;
        crate::remote::screen_writing();
        // SAFETY: set `cur` is not being sent: either nothing is, or the other set (see send_planes).
        Some(unsafe { core::slice::from_raw_parts_mut((&raw mut PLANES).cast::<u8>().add(self.cur * TURNED_SET), TURNED_SET) })
    }

    /// As [`planes_turned`](Self::planes_turned), for a picture of colour numbers, a byte a pixel, which the screen's hardware looks up in a palette:
    /// every pixel has its own colour, and there is a third less to write. `rows`: a multiple of 4 of them, all 240 if wanted. Column x is line 319 - x, from `rows.start`
    /// down, `rows.len()` bytes a line. **No byte whose place in its line is 3, 7, 11.. may be 255** ([`lcd::send_colours_untorn`]).
    pub fn colours_turned(&mut self, rows: core::ops::Range<usize>) -> Option<&'static mut [u8]> {
        if rows.len() % 4 != 0 {
            return None;
        }
        let set = self.next_turned(&rows)?;
        Some(&mut set[..rows.len() * WIDTH])
    }

    /// Sends what was drawn in [`colours_turned`](Self::colours_turned) for the same `rows`, as [`present_drawn_turned`](Self::present_drawn_turned)
    /// does. `palette`: [`lcd::colour`] of each number, from this picture on; the one before keeps its own to its end.
    pub fn present_colours_turned(&mut self, rows: core::ops::Range<usize>, palette: &'static [u32; 256]) -> bool {
        self.send_turned(rows, Some(palette))
    }

    /// Sends what was drawn in [`planes_turned`](Self::planes_turned) for the same `rows`, at a moment when the panel's refresh does not cross it
    /// ([`lcd::send_untorn`]): it waits for the picture before. The first one measures the panel's period, a tenth of a second.
    pub fn present_drawn_turned(&mut self, rows: core::ops::Range<usize>) -> bool {
        self.send_turned(rows, None)
    }

    fn send_turned(&mut self, rows: core::ops::Range<usize>, palette: Option<&'static [u32; 256]>) -> bool {
        let pitch = (rows.len() + 31) & !31;
        if !matches!(self.last, Last::TurnedRows) || (palette.is_none() && rows.len() > MOST_ROWS) {
            return false;
        }
        let t1 = Instant::now();
        if !wait_idle() || !lcd::set_order(Order::Panel) {
            self.stats.dropped += 1;
            return false;
        }
        self.measure_te();
        let luma = unsafe { (&raw const PLANES).cast::<u8>().add(self.cur * TURNED_SET) };
        let chroma = unsafe { luma.add(pitch * WIDTH) };
        // SAFETY: this set is not written before the picture after the next, which waits for this transfer.
        let sent = unsafe {
            match palette {
                Some(p) => lcd::send_colours_untorn(rows.start as u32, 0, rows.len() as u32, WIDTH as u32, luma, p),
                None => lcd::send_untorn(rows.start as u32, 0, rows.len() as u32, WIDTH as u32, luma, chroma, pitch as u32),
            }
        };
        self.stats.wait_us = t1.us_since();
        if sent {
            match palette {
                Some(p) => crate::remote::screen_colours(luma, p, (rows.start, rows.end)),
                None => crate::remote::screen_turned_rows(luma, chroma, pitch, (rows.start, rows.end)),
            }
            self.stats.frames += 1;
            self.sent = Instant::now();
            self.cur ^= 1;
        } else {
            self.stats.dropped += 1;
        }
        sent
    }

    fn next_planes(&mut self) -> Option<(&'static mut [u8; WIDTH * HEIGHT], &'static mut [u8; WIDTH * HEIGHT / 2])> {
        // A picture of another kind lies across them.
        if !matches!(self.last, Last::Plain) && !wait_idle() {
            self.stats.dropped += 1;
            return None;
        }
        crate::remote::screen_writing();
        // SAFETY: these are never sent themselves, only their turned copy.
        let planes = unsafe { &mut *&raw mut PLANES };
        Some((&mut planes.y, &mut planes.vu))
    }

    /// The first picture measures the panel's period, a tenth of a second.
    fn measure_te(&mut self) {
        if !self.te_measured && wait_idle() {
            self.te_measured = lcd::set_te_sync(true);
        }
    }

    fn send_planes(&mut self) -> bool {
        // SAFETY: only the turned copy is ever being sent.
        let planes = unsafe { &*&raw const PLANES };
        let (before_closing, closing) = (self.closing, hold::shown());
        let before = core::mem::replace(&mut self.last, Last::None); // until this one is accepted
        let t1 = Instant::now();
        if lcd::state() == State::Error {
            lcd::start();
        }
        self.measure_te();
        let sent = wait_idle() && {
            self.stats.wait_us = t1.us_since();
            turn_and_send(!matches!(before, Last::Plain) || before_closing.is_some(), closing)
        };
        self.closing = closing.map(|_| Instant::now());
        crate::remote::screen_linear(planes.y.as_ptr(), planes.vu.as_ptr(), WIDTH);
        if sent {
            self.stats.frames += 1;
            (self.last, self.sent) = (Last::Plain, Instant::now());
        } else {
            self.stats.dropped += 1;
        }
        sent
    }

    /// [`present`](Self::present) with [`Picture`]s over the frame, in their own colours, tear-free whatever
    /// [`set_tear_free`](Self::set_tear_free) says. They show between the rows `rows` (even) only.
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
    /// the panel's TE event, as the preview image does on the camera (no tearing there; the turn took 13 ms). The first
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
        self.present_latest_with(picture, mark, label, |_| {})
    }

    /// [`present_latest`](Self::present_latest), and `over` draws on the picture on its way to the screen: the camera's own stays as it is. Not
    /// called when nothing is sent.
    #[cfg(feature = "camera")]
    pub fn present_latest_with(&mut self, picture: &crate::camera::Latest<'_>, mark: bool, label: Option<&Frame>, over: impl FnOnce(&mut Turned<'_>)) -> bool {
        if !self.ready || lcd::state() == State::Busy {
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
            over(&mut Turned(panel));
        })
    }

    #[cfg(feature = "camera")]
    fn present_planes(&mut self, luma: &[u8; WIDTH * HEIGHT], chroma: &[u8; WIDTH * HEIGHT / 2]) -> bool {
        self.ready && self.present_turned(|_, panel| turn(luma, chroma, panel))
    }

    /// Columns `from..to` of the lines `rows` (even, the first a multiple of 32 for the DMA; the screen is 320 x 240) as a photo has them, at
    /// half size, bright or dimmed; the rest of the screen stays. For a print's hook: it sends those lines alone, at once (no TE
    /// wait) and waits until they are sent, without [`crate::service`]. A few columns take well under a millisecond. The panel is left in its
    /// own order; any other picture sent later puts things back.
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
        if !self.ready || from >= to || !drain() || !lcd::set_order(Order::Panel) {
            return false;
        }
        lcd::set_te_sync(false); // present_turned switches it on again
        // SAFETY: no transfer runs; see present_turned.
        let panel = unsafe { &mut *(&raw mut PLANES).cast::<Panel>() };
        self.last = Last::None; // only these columns are in memory
        crate::remote::screen_writing();
        half(luma, chroma, step, panel, from, to, top..top + height, dim);
        let line = WIDTH - to;
        // SAFETY: the planes are static, and this waits for the transfer.
        let sent = unsafe {
            lcd::send(top as u32, line as u32, height as u32, (to - from) as u32, panel.luma.as_ptr().add(line * PANEL_PITCH + top),
                panel.chroma.as_ptr().add(line / 2 * PANEL_PITCH + top), PANEL_PITCH as u32)
        };
        crate::remote::screen_turned(panel.luma.as_ptr(), panel.chroma.as_ptr(), PANEL_PITCH);
        sent && drain()
    }

    /// Fills the panel-order planes with `fill` and sends them from the TE event.
    fn present_turned(&mut self, fill: impl FnOnce(&Display, &mut Panel)) -> bool {
        let t1 = Instant::now();
        if !wait_idle() {
            self.stats.dropped += 1;
            return false;
        }
        self.stats.wait_us = t1.us_since();
        if !lcd::set_order(Order::Panel) {
            return false;
        }
        if !lcd::te_info().enabled {
            lcd::set_te_sync(true);
        }
        let t0 = Instant::now();
        // SAFETY: no transfer runs (wait_idle), so nothing reads the planes; Panel is bytes, no larger and no more aligned than Planes.
        let panel = unsafe { &mut *(&raw mut PLANES).cast::<Panel>() };
        crate::remote::screen_writing();
        jt5295::keys::poll();
        fill(self, panel);
        self.closing = hold::shown().map(|ms| {
            keep(panel);
            hold::draw(ms, PANEL_PITCH, &mut panel.luma, &mut panel.chroma);
            Instant::now()
        });
        self.last = Last::None;
        jt5295::keys::poll();
        self.stats.convert_us = t0.us_since();
        // SAFETY: the planes are static, and every present waits for this transfer before writing them.
        let sent = unsafe { lcd::send(0, 0, HEIGHT as u32, WIDTH as u32, panel.luma.as_ptr(), panel.chroma.as_ptr(), PANEL_PITCH as u32) };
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

        /// For a program that sends no new picture while POWER is held: sends the last one again, closed as far as it is now, or whole
    /// once POWER is up. Does not wait for the screen.
    pub(crate) fn refresh_closing(&mut self) {
        let ms = hold::shown();
        let due = match (ms, self.closing) {
            (None, None) => false,
            (Some(_), Some(drawn)) => drawn.ms_since() >= CLOSING_MS,
            _ => true,
        };
        if !due || self.sent.ms_since() < STILL_MS || lcd::state() != State::Ready {
            return;
        }
        let before = core::mem::replace(&mut self.closing, ms.map(|_| Instant::now()));
        match self.last {
            Last::None | Last::TurnedRows => self.closing = before,
            Last::Plain => {
                turn_and_send(before.is_some(), ms);
            }
            Last::Turned => {
                // SAFETY: the screen is READY, so no transfer reads the planes; Panel: see present_turned. Every present waits for this transfer.
                let panel = unsafe { &mut *(&raw mut PLANES).cast::<Panel>() };
                if before.is_some() { put_back(panel) } else { keep(panel) }
                if let Some(ms) = ms {
                    hold::draw(ms, PANEL_PITCH, &mut panel.luma, &mut panel.chroma);
                }
                unsafe { lcd::send(0, 0, HEIGHT as u32, WIDTH as u32, panel.luma.as_ptr(), panel.chroma.as_ptr(), PANEL_PITCH as u32) };
            }
        }
    }

    pub fn stats(&self) -> DisplayStats {
        DisplayStats { dma_transfers: lcd::transfers(), timeouts: lcd::timeouts(), ..self.stats }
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

/// The picture in `y` and `vu` of [`PLANES`] to the screen, which must be at rest. `written`: the CPU has written where its turned copy goes.
/// `closing`: the turned copy is closed so far ([`hold`]), and `y` and `vu` stay whole.
fn turn_and_send(written: bool, closing: Option<u32>) -> bool {
    let from = &raw const PLANES;
    // SAFETY: only addresses are made; the planes are static. No transfer runs, and the next is waited for before they are written.
    unsafe {
        let (y, vu) = ((&raw const (*from).y).cast::<u8>(), (&raw const (*from).vu).cast::<u8>());
        let (luma, chroma) = ((&raw const (*from).turned.luma).cast::<u8>(), (&raw const (*from).turned.chroma).cast::<u8>());
        if written {
            jt5295::cache::flush(luma as u32, size_of::<Panel>());
        }
        lcd::set_order(Order::Panel)
            && rotate::left(
                rotate::Planes { luma: y as u32, chroma: vu as u32, pitch: WIDTH as u32 },
                rotate::Planes { luma: luma as u32, chroma: chroma as u32, pitch: PANEL_PITCH as u32 },
                WIDTH as u32,
                HEIGHT as u32,
            )
            && {
                if let Some(ms) = closing {
                    let turned = &mut (*&raw mut PLANES).turned;
                    hold::draw(ms, PANEL_PITCH, &mut turned.luma, &mut turned.chroma);
                }
                true
            }
            && lcd::send_untorn(0, 0, HEIGHT as u32, WIDTH as u32, luma, chroma, PANEL_PITCH as u32)
    }
}

/// What [`PLANES`] has left beside a [`Panel`] at its start holds a picture without the bytes between its lines, exactly.
const KEPT: usize = HEIGHT * (WIDTH + WIDTH / 2);
const _: () = assert!(size_of::<Panel>() + KEPT <= size_of::<Planes>());
/// The lines of `panel`, the whole of that place's.
fn lines(panel: &mut Panel) -> impl Iterator<Item = (&mut [u8], &mut [u8])> {
    // SAFETY: behind the panel, in the same static, whose other parts are of no use while a Panel lies over them.
    let kept = unsafe { core::slice::from_raw_parts_mut((&raw mut PLANES).cast::<u8>().add(size_of::<Panel>()), KEPT) };
    let shown = panel.luma.chunks_exact_mut(PANEL_PITCH).chain(panel.chroma.chunks_exact_mut(PANEL_PITCH));
    shown.map(|line| &mut line[..HEIGHT]).zip(kept.chunks_exact_mut(HEIGHT))
}
/// Keeps a picture that is about to be closed.
fn keep(panel: &mut Panel) {
    lines(panel).for_each(|(shown, kept)| kept.copy_from_slice(shown));
}
/// The picture kept last, whole again.
fn put_back(panel: &mut Panel) {
    lines(panel).for_each(|(shown, kept)| shown.copy_from_slice(kept));
}

/// See [`Display::wait_idle`].
pub(crate) fn wait_idle() -> bool {
    let start = Instant::now();
    while lcd::state() == State::Busy {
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
    while lcd::state() == State::Busy {
        lcd::poll();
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

const PANEL_PITCH: usize = 256;
/// Rows of [`Display::planes_turned`], at most: two sets of them fit in [`PLANES`].
const MOST_ROWS: usize = 224;
const TURNED_SET: usize = MOST_ROWS * WIDTH * 3 / 2;
const _: () = assert!(2 * TURNED_SET <= size_of::<Planes>() && TURNED_SET % 32 == 0);
/// A picture of [`Display::colours_turned`] may have every row.
const _: () = assert!(WIDTH * HEIGHT <= TURNED_SET);

#[repr(C, align(32))]
struct Panel {
    luma: [u8; PANEL_PITCH * WIDTH],
    chroma: [u8; PANEL_PITCH * WIDTH / 2],
}
/// The turned picture shares the memory of [`PLANES`]: only one of the two is ever being sent.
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

/// The picture of [`Display::present_latest_with`], 320 x 240, in the panel's order. Coordinates are the picture's; outside it, a panic.
#[cfg(feature = "camera")]
pub struct Turned<'a>(&'a mut Panel);

#[cfg(feature = "camera")]
impl Turned<'_> {
    pub fn luma(&mut self, x: usize, y: usize) -> &mut u8 {
        assert!(x < WIDTH && y < HEIGHT);
        &mut self.0.luma[(WIDTH - 1 - x) * PANEL_PITCH + y]
    }
    /// V, U of the 2 x 2 dots this one is of.
    pub fn chroma(&mut self, x: usize, y: usize) -> &mut [u8] {
        assert!(x < WIDTH && y < HEIGHT);
        &mut self.0.chroma[(WIDTH / 2 - 1 - x / 2) * PANEL_PITCH + (y & !1)..][..2]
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

/// The panic screen: dark red, the message in white. Drawn straight into plane set 0 once no transfer is running, serving only the
/// screen and the watchdog (the program's state may be half-updated).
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
    let start = Instant::now();
    while lcd::state() == State::Busy && start.ms_since() < 200 {
        lcd::poll();
        jt5295::watchdog::poll();
    }
    if !lcd::set_order(Order::Landscape) {
        return;
    }
    // SAFETY: the program is stopped and no transfer runs.
    let planes = unsafe { &mut *&raw mut PLANES };
    let (by, bu, bv) = Rgb::new(120, 12, 16).yuv();
    planes.y.fill(by);
    for p in planes.vu.as_chunks_mut::<2>().0 {
        *p = [bv, bu];
    }
    crate::remote::screen_linear(planes.y.as_ptr(), planes.vu.as_ptr(), WIDTH);
    let mut t = Luma(&mut planes.y);
    let _ = Text::new(title, Point::new(12, 30), MonoTextStyle::new(&FONT_10X20, Idx(255))).draw(&mut t);
    for (i, line) in lines.iter().enumerate() {
        let _ = Text::new(line, Point::new(12, 60 + 15 * i as i32), MonoTextStyle::new(&FONT_7X13, Idx(235))).draw(&mut t);
    }
    unsafe { lcd::send(0, 0, WIDTH as u32, HEIGHT as u32, planes.y.as_ptr(), planes.vu.as_ptr(), WIDTH as u32) };
}

/// The screen's driver itself, for programs that bring their own planes in the panel's order (the preview).
pub mod raw {
    pub use jt5295::lcd::{State, TeInfo, last_transfer_ticks, poll, set_te_sync, start as init, state as status, te_info};
    use jt5295::lcd::{Order, set_order};
    /// The panel's own 240 x 320 order. Returns whether the driver took it.
    pub fn set_panel_order() -> bool {
        set_order(Order::Panel)
    }
    /// [`jt5295::lcd::send`].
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
        unsafe { jt5295::lcd::send(x, y, width, height, luma, chroma, pitch) }
    }
}
