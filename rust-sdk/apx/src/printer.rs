//! The thermal printer: 384 dots across, up to 512 lines a page.
//!
//! The print path ([`crate::printhead`]) is a copy of the stock firmware's. This module adds what a program could get wrong around it: a job
//! does not start while the image sensors write pictures (two pins are shared), it waits for the screen, silences the speaker, and lets
//! the card finish its writes. Jobs may follow each other at once. (A program that drives the speaker itself, without
//! [`crate::sound`], stops it first.)
//!
//! A job blocks: about 20 ms a line, some 12 seconds for a full page. USB and the keys are not served meanwhile.
//!
//! ```ignore
//! let mut printer = Printer::init()?;
//! let mut page = Page::take(200).unwrap();
//! Text::new("Hello", Point::new(10, 40), MonoTextStyle::new(&FONT_10X20, Gray8::BLACK)).draw(&mut page);
//! printer.print(&page)?;
//! ```
pub use crate::printhead::{DOTS, MAX_FEED, MAX_LINES, Report, TEAR_OFF_LINES};
#[cfg(feature = "print-modes")]
pub use crate::printhead::set_style;
#[cfg(feature = "print-rows")]
pub use crate::printhead::{MAX_ROWS, Rows};
use crate::printhead::{self, Given, Outcome};
use crate::println;
use core::sync::atomic::{AtomicBool, Ordering};
use embedded_graphics::{Pixel, draw_target::DrawTarget, geometry::{OriginDimensions, Size}, pixelcolor::{Gray8, GrayColor}};

/// Lines of a printed photo.
#[cfg(feature = "camera")]
pub const PHOTO_LINES: usize = crate::photo::WIDTH;

#[repr(C, align(32))]
struct PageBuf([u8; DOTS * MAX_LINES]);
static mut PAGE: PageBuf = PageBuf([0; DOTS * MAX_LINES]);
static PAGE_TAKEN: AtomicBool = AtomicBool::new(false);

/// What will be printed: 384 dots across, `lines` down, 0 black to 255 white, in greys. As the paper is read with the line that came
/// out first at the top, (0, 0) is the top left. An embedded-graphics drawing target in [`Gray8`].
pub struct Page {
    lines: usize,
}

impl Page {
    /// The one page, white; `None` while another exists.
    pub fn take(lines: usize) -> Option<Page> {
        if PAGE_TAKEN.load(Ordering::Relaxed) {
            return None;
        }
        PAGE_TAKEN.store(true, Ordering::Relaxed);
        let mut page = Page { lines: 0 };
        page.reset(lines);
        Some(page)
    }
    /// White again, `lines` long (at most [`MAX_LINES`]).
    pub fn reset(&mut self, lines: usize) {
        self.lines = lines.min(MAX_LINES);
        self.data_mut().fill(255);
    }
    pub fn lines(&self) -> usize {
        self.lines
    }
    // The stock print loop's layout: one row of `lines` bytes for each dot of the head. Dot 383 is the left edge of the paper (the
    // owner's prints: printer4's first one came out mirrored).
    fn data(&self) -> &[u8] {
        // SAFETY: there is one Page, and it owns the buffer.
        unsafe { &(&(*&raw const PAGE).0)[..DOTS * self.lines] }
    }
    fn data_mut(&mut self) -> &mut [u8] {
        // SAFETY: as above.
        unsafe { &mut (&mut (*&raw mut PAGE).0)[..DOTS * self.lines] }
    }
    fn index(&self, x: i32, y: i32) -> Option<usize> {
        ((x as u32) < DOTS as u32 && (y as u32) < self.lines as u32).then(|| (DOTS - 1 - x as usize) * self.lines + y as usize)
    }
    pub fn set(&mut self, x: i32, y: i32, grey: u8) {
        if let Some(i) = self.index(x, y) {
            self.data_mut()[i] = grey;
        }
    }
    pub fn get(&self, x: i32, y: i32) -> Option<u8> {
        self.index(x, y).map(|i| self.data()[i])
    }
    /// The photo, filling the page ([`PHOTO_LINES`] lines) as the stock firmware prints one: along the paper, the photo's left edge
    /// first, its top on the right, with the stock contrast stretch. Turn the strip a quarter turn anticlockwise to look at it.
    #[cfg(feature = "camera")]
    pub fn photo(&mut self, picture: &crate::camera::Photo<'_>) {
        self.lines = PHOTO_LINES;
        crate::photo::to_page(picture.luma(), self.data_mut().try_into().unwrap());
    }
    /// The page in black and white dots, as the stock firmware's dots mode makes them (0x02020954, its error spread).
    #[cfg(feature = "print-modes")]
    pub fn dither(&mut self) {
        let (lines, data) = (self.lines, self.data_mut());
        dither(data, lines);
    }

    /// The page as it lies in memory, for work on many pixels: a row of [`lines`](Self::lines) bytes for each dot, the paper's right edge first.
    /// Of a [`photo`](Self::photo) these are its rows, from the top.
    pub fn rows_mut(&mut self) -> &mut [u8] {
        self.data_mut()
    }

    /// For [`crate::jpeg`]: the page as a photo of [`PHOTO_LINES`] lines, rows of that length, one for each dot (the stock layout).
    #[cfg(all(feature = "jpeg", feature = "camera"))]
    pub(crate) fn photo_buffer(&mut self) -> &mut [u8] {
        self.lines = PHOTO_LINES;
        self.data_mut()
    }
    /// The stock contrast stretch over the part of [`photo_buffer`](Self::photo_buffer) the picture took.
    #[cfg(all(feature = "jpeg", feature = "camera"))]
    pub(crate) fn stretch_photo(&mut self, part: crate::jpeg::Rect) {
        crate::photo::stretch_part(self.data_mut(), PHOTO_LINES, part);
    }
    /// How much of the page is heated, in percent of what a black page would take.
    pub fn heat_percent(&self) -> u32 {
        printhead::heat_percent(self.data())
    }
}

/// Rows of `w` bytes. The stock code's arithmetic on the one flat buffer, its ends included: a neighbour past a row's end is in the
/// next row. The first row is left as it is.
#[cfg(feature = "print-modes")]
fn dither(buf: &mut [u8], w: usize) {
    let h = buf.len().checked_div(w).unwrap_or(0);
    if w < 3 || h < 3 {
        return;
    }
    let threshold = |v: &mut u8| *v = if *v >= 128 { 255 } else { 0 };
    for y in 1..h - 1 {
        let row = y * w;
        for at in row + 1..row + w - 1 {
            let v = buf[at] as i32;
            let (out, error) = if v < 128 { (0, v) } else { (255, v - 255) };
            buf[at] = out;
            let (e8, e4, e2, e1) = ((error << 3) / 42, (error << 2) / 42, error / 21, error / 42);
            for (to, e) in [(at + 1, e8), (at + 2, e4), (at + w - 2, e4), (at + w - 1, e2), (at + w, e8), (at + w + 1, e4), (at + w + 2, e2),
                (at + 2 * w - 2, e2), (at + 2 * w - 1, e1), (at + 2 * w, e4), (at + 2 * w + 1, e2), (at + 2 * w + 2, e1)]
            {
                if let Some(n) = buf.get_mut(to) {
                    *n = (*n as i32 + e).clamp(0, 255) as u8;
                }
            }
        }
        threshold(&mut buf[row]);
        threshold(&mut buf[row + w - 1]);
    }
    buf[(h - 1) * w..].iter_mut().for_each(threshold);
}

impl Drop for Page {
    fn drop(&mut self) {
        PAGE_TAKEN.store(false, Ordering::Relaxed);
    }
}

impl OriginDimensions for Page {
    fn size(&self) -> Size {
        Size::new(DOTS as u32, self.lines as u32)
    }
}

impl DrawTarget for Page {
    type Color = Gray8;
    type Error = core::convert::Infallible;
    fn draw_iter<I: IntoIterator<Item = Pixel<Gray8>>>(&mut self, pixels: I) -> Result<(), Self::Error> {
        for Pixel(p, c) in pixels {
            self.set(p.x, p.y, c.luma());
        }
        Ok(())
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PrintError {
    /// A [`Printer`] exists already.
    InUse,
    /// A printer pin is not as the stock firmware leaves it, so the head's supply was not switched on. Bits: 1 supply, 2 strobe,
    /// 4 motor, 8 latch.
    Pins(u32),
    /// The image sensors are writing pictures: [`crate::camera::Camera::pause`] or `take_photo` first.
    CameraRunning,
    /// The screen's DMA did not come to rest.
    ScreenBusy,
    /// The page has no line.
    Empty,
    /// More than [`MAX_ROWS`] lines: not started.
    #[cfg(feature = "print-rows")]
    TooManyLines,
    /// No paper: not started, or stopped where [`Report::lines`] says.
    NoPaper,
    /// The head is too hot: not started, or stopped.
    TooHot,
    /// The head's temperature could not be read, or not believed.
    Thermistor,
    /// The job took longer than it can, and was stopped.
    TooLong,
    /// The strobe did not do as told, and the job was stopped.
    Strobe,
    /// Stopped by the program's hook ([`Printer::print_with`]); the paper was fed out.
    #[cfg(feature = "print-hook")]
    Stopped,
}

static TAKEN: AtomicBool = AtomicBool::new(false);

/// The printer.
pub struct Printer {
    report: Report,
}

impl Printer {
    /// Drives the head's strobe low (the stock firmware leaves it high), sets the other printer pins up if the stock firmware has not (a
    /// start from the flash) and checks them all. Nothing heats or moves.
    pub fn init() -> Result<Printer, PrintError> {
        if TAKEN.load(Ordering::Relaxed) {
            return Err(PrintError::InUse);
        }
        printhead::strobe_low();
        printhead::cold_setup();
        let bad = printhead::check();
        if bad != 0 {
            println!("apx: printer: not ready ({bad:#x})");
            return Err(PrintError::Pins(bad));
        }
        TAKEN.store(true, Ordering::Relaxed);
        Ok(Printer { report: Report::default() })
    }

    /// Prints the page, then moves the paper [`TEAR_OFF_LINES`] on.
    pub fn print(&mut self, page: &Page) -> Result<Report, PrintError> {
        self.report = Report::default();
        if page.lines == 0 {
            return Err(PrintError::Empty);
        }
        self.run(Some(page), Given::default(), TEAR_OFF_LINES, None)
    }
    /// [`print`](Self::print) with a function of the program's called between the lines: see [`Hook`](printhead::Hook).
    #[cfg(feature = "print-hook")]
    pub fn print_with(&mut self, page: &Page, hook: printhead::Hook) -> Result<Report, PrintError> {
        self.report = Report::default();
        if page.lines == 0 {
            return Err(PrintError::Empty);
        }
        self.run(Some(page), Given::default(), TEAR_OFF_LINES, Some(hook))
    }
    /// Prints `lines` lines (at most [`MAX_ROWS`]) that `make` gives one by one, without a page: see
    /// [`Rows`] for what it may do. Then moves the paper `feed` lines on. Dot 383 is the left edge of
    /// the paper, read with the line that came out first at the top.
    #[cfg(feature = "print-rows")]
    pub fn print_rows(&mut self, lines: u32, feed: u32, make: Rows) -> Result<Report, PrintError> {
        self.report = Report::default();
        match lines {
            0 => Err(PrintError::Empty),
            1..=MAX_ROWS => self.run(None, Some((lines, make)), feed, None),
            _ => Err(PrintError::TooManyLines),
        }
    }
    /// Moves the paper `lines` on (at most [`MAX_FEED`]), without heating.
    pub fn feed(&mut self, lines: u32) -> Result<Report, PrintError> {
        self.report = Report::default();
        self.run(None, Given::default(), lines, None)
    }
    /// What the last job did; also after an error.
    pub fn last_report(&self) -> Report {
        self.report
    }

    fn run(&mut self, page: Option<&Page>, _make: Given, feed: u32, hook: Option<printhead::Hook>) -> Result<Report, PrintError> {
        #[cfg(feature = "camera")]
        if crate::camera::capturing() {
            return Err(PrintError::CameraRunning);
        }
        #[cfg(feature = "card")]
        crate::card::settle();
        if !crate::display::wait_idle() {
            return Err(PrintError::ScreenBusy);
        }
        // The UART is not polled during the job: everything out first. No service() from here on: it would start
        // the speaker again.
        crate::console::flush();
        #[cfg(feature = "sound")]
        crate::sound::halt();
        #[cfg(feature = "print-hook")]
        let (outcome, report) = match hook {
            #[cfg(feature = "print-rows")]
            None if let Some((lines, make)) = _make => printhead::job_rows(lines, make, feed),
            Some(hook) => printhead::job_with(page.map(Page::data), feed, hook),
            None => printhead::job(page.map(Page::data), feed),
        };
        #[cfg(not(feature = "print-hook"))]
        let (outcome, report) = {
            let _ = hook;
            #[cfg(feature = "print-rows")]
            match _make {
                Some((lines, make)) => printhead::job_rows(lines, make, feed),
                None => printhead::job(page.map(Page::data), feed),
            }
            #[cfg(not(feature = "print-rows"))]
            printhead::job(page.map(Page::data), feed)
        };
        self.report = report;
        if outcome != Outcome::Done {
            println!("apx: printer: {outcome:?} after {report:?}");
        }
        Err(match outcome {
            Outcome::Done => return Ok(report),
            Outcome::Pins(bits) => PrintError::Pins(bits),
            Outcome::NoPaper => PrintError::NoPaper,
            Outcome::TooHot => PrintError::TooHot,
            Outcome::Thermistor => PrintError::Thermistor,
            Outcome::TooLong => PrintError::TooLong,
            Outcome::Strobe => PrintError::Strobe,
            #[cfg(feature = "print-hook")]
            Outcome::Stopped => PrintError::Stopped,
        })
    }
}

impl Drop for Printer {
    fn drop(&mut self) {
        TAKEN.store(false, Ordering::Relaxed);
    }
}
