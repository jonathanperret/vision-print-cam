//! The thermal printer: 384 dots across, up to 512 lines a page.
//!
//! The print path is printer5's C file, a copy of the stock firmware's that printed on the camera, with every limit it adds: a
//! capped pulse, the paper checked after each half-line, the head's temperature after each line, a limit on time, a refusal of pages
//! that are mostly black. This module adds what a program could get wrong around it: a job does not start while the image sensors
//! write pictures (two pins are shared), it waits for the screen, silences the speaker, lets the card finish its writes, and leaves
//! five seconds between two jobs, as printer5 does. (A program that drives the SDK's speaker itself, without [`crate::sound`], stops it
//! first.)
//!
//! A job blocks: about 20 ms a line, some 12 seconds for a full page. USB and the keys are not served meanwhile.
//!
//! ```ignore
//! let mut printer = Printer::init()?;
//! let mut page = Page::take(200).unwrap();
//! Text::new("Hello", Point::new(10, 40), MonoTextStyle::new(&FONT_10X20, Gray8::BLACK)).draw(&mut page);
//! printer.print(&page)?;
//! ```
use crate::println;
use crate::sys::{camera as photo, printer as hw};
use crate::time::{Instant, TICK_HZ};
use core::ffi::CStr;
use core::mem::MaybeUninit;
use core::sync::atomic::{AtomicBool, Ordering};
use embedded_graphics::{Pixel, draw_target::DrawTarget, geometry::{OriginDimensions, Size}, pixelcolor::{Gray8, GrayColor}};

/// Dots across the paper.
pub const DOTS: usize = hw::PST_DOTS as usize;
/// Lines of the longest page.
pub const MAX_LINES: usize = hw::PST_PRINT_LINES_MAX as usize;
/// Lines of a printed photo.
#[cfg(feature = "camera")]
pub const PHOTO_LINES: usize = photo::PHOTO_PRINT_W as usize;
/// Lines the paper moves after a print, so that it can be torn off (the stock firmware's).
pub const TEAR_OFF_LINES: u32 = hw::PST_POST_FEED_LINES;
/// Lines of the longest [`Printer::feed`].
pub const MAX_FEED: u32 = hw::PST_LINES_MAX;
/// The rest between two jobs.
pub const REST_MS: u32 = 5000;

const _: () = assert!(photo::PHOTO_PRINT_W == hw::PST_PRINT_LINES_MAX && photo::PHOTO_PRINT_H == hw::PST_DOTS);

#[repr(C, align(32))]
struct PageBuf([u8; DOTS * MAX_LINES]);
#[unsafe(link_section = ".jpeg_buffer.apx_page")]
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
        let (mut low, mut high) = (0, 0);
        unsafe { photo::photo_make_print_buffer(picture.luma().as_ptr(), self.data_mut().as_mut_ptr(), &mut low, &mut high) };
    }
    /// How much of the page is heated, in percent of what a black page would take. Over [`MAX_HEAT_PERCENT`] the printer refuses.
    pub fn heat_percent(&self) -> u32 {
        self.figures().heated_percent
    }
    fn figures(&self) -> hw::pst_buffer_info {
        let mut info: hw::pst_buffer_info = unsafe { core::mem::zeroed() };
        unsafe { hw::pst_buffer_figures(self.data().as_ptr(), self.lines as u32, &mut info) };
        info
    }
}

/// See [`Page::heat_percent`].
pub const MAX_HEAT_PERCENT: u32 = hw::PST_HEAT_PERCENT_MAX;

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
    /// The last job ended less than [`REST_MS`] ago; wait this long.
    Resting { ms: u32 },
    /// The page has no line.
    Empty,
    /// The page is mostly black ([`Page::heat_percent`]).
    TooDark { percent: u32 },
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
}

/// What a job did, whether it went to its end or not.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Report {
    /// Lines printed.
    pub lines: u32,
    /// Lines the paper moved without printing.
    pub fed: u32,
    /// How long the head's supply was on.
    pub supply_ms: u32,
    /// Heating pulses, and the longest one in units of 1.67 us (120 at most).
    pub pulses: u32,
    pub longest_pulse: u32,
    /// The head's thermistor at the start and at its lowest during the print: raw ADC values, lower is hotter. 0 if not read.
    pub thermistor_start: u16,
    pub thermistor_lowest: u16,
}

static TAKEN: AtomicBool = AtomicBool::new(false);
static mut JOB: MaybeUninit<hw::pst_job> = MaybeUninit::zeroed();

/// The printer.
pub struct Printer {
    last_end: Option<Instant>,
    report: Report,
}

impl Printer {
    /// Drives the head's strobe low (the stock firmware leaves it high) and checks every printer pin. Nothing heats or moves.
    pub fn init() -> Result<Printer, PrintError> {
        if TAKEN.load(Ordering::Relaxed) {
            return Err(PrintError::InUse);
        }
        unsafe { hw::pst_strobe_low() };
        let mut why = core::ptr::null();
        let bad = unsafe { hw::pst_check(&mut why) };
        if bad != 0 {
            println!("apx: printer: not ready ({bad:#x})");
            return Err(PrintError::Pins(bad));
        }
        TAKEN.store(true, Ordering::Relaxed);
        Ok(Printer { last_end: None, report: Report::default() })
    }

    /// Prints the page, then moves the paper [`TEAR_OFF_LINES`] on.
    pub fn print(&mut self, page: &Page) -> Result<Report, PrintError> {
        self.report = Report::default();
        if page.lines == 0 {
            return Err(PrintError::Empty);
        }
        let figures = page.figures();
        if figures.ok == 0 {
            return Err(PrintError::TooDark { percent: figures.heated_percent });
        }
        self.run(Some(page), TEAR_OFF_LINES)
    }
    /// Moves the paper `lines` on (at most [`MAX_FEED`]), without heating.
    pub fn feed(&mut self, lines: u32) -> Result<Report, PrintError> {
        self.report = Report::default();
        self.run(None, lines)
    }
    /// What the last job did; also after an error.
    pub fn last_report(&self) -> Report {
        self.report
    }
    /// How long until the next job may start.
    pub fn rest_left_ms(&self) -> u32 {
        self.last_end.map_or(0, |end| REST_MS.saturating_sub(end.ms_since()))
    }

    #[allow(non_upper_case_globals)] // the names bindgen gives the outcomes
    fn run(&mut self, page: Option<&Page>, feed: u32) -> Result<Report, PrintError> {
        #[cfg(feature = "camera")]
        if crate::camera::capturing() {
            return Err(PrintError::CameraRunning);
        }
        match self.rest_left_ms() {
            0 => {}
            ms => return Err(PrintError::Resting { ms }),
        }
        #[cfg(feature = "card")]
        crate::card::settle();
        if !crate::display::wait_idle() {
            return Err(PrintError::ScreenBusy);
        }
        // The UART's transmit pin is the paper sensor's during the job: everything out first. No service() from here on: it would start
        // the speaker again.
        crate::console::flush();
        #[cfg(feature = "sound")]
        crate::sound::halt();
        // SAFETY: one Printer, and pst_job fills the structure in from its start. The page's bytes stay put while it is borrowed.
        let job = unsafe {
            let job = (*&raw mut JOB).as_mut_ptr();
            hw::pst_job(job, page.map_or(core::ptr::null(), |p| p.data().as_ptr()), page.map_or(0, |p| p.lines as u32), feed);
            &*job
        };
        if job.supply_raised != 0 {
            self.last_end = Some(Instant::now());
            self.report = Report {
                lines: job.lines_printed,
                fed: job.lines_fed,
                supply_ms: job.t_off.wrapping_sub(job.t_on) * 1000 / TICK_HZ,
                pulses: job.strobes,
                longest_pulse: job.strobe_units_max,
                thermistor_start: if job.therm_on_err == 0 { job.therm_on } else { 0 },
                thermistor_lowest: if job.therm_line_reads > 0 { job.therm_line_min } else { 0 },
            };
        }
        if job.outcome != hw::pst_outcome_PST_DONE {
            // SAFETY: the C side's table has a text for every outcome.
            let name = unsafe { CStr::from_ptr(*(&raw const hw::pst_outcome_name).cast::<*const core::ffi::c_char>().add(job.outcome as usize)) };
            println!("apx: printer: {}", name.to_str().unwrap_or("?"));
        }
        use hw::*;
        Err(match job.outcome {
            pst_outcome_PST_DONE => return Ok(self.report),
            pst_outcome_PST_REFUSED_PINS => PrintError::Pins(job.refused),
            pst_outcome_PST_REFUSED_BUFFER => PrintError::TooDark { percent: job.buffer_info.heated_percent },
            pst_outcome_PST_REFUSED_NO_PAPER | pst_outcome_PST_PAPER_OUT => PrintError::NoPaper,
            pst_outcome_PST_REFUSED_HOT | pst_outcome_PST_STOPPED_HOT => PrintError::TooHot,
            pst_outcome_PST_REFUSED_THERM | pst_outcome_PST_STOPPED_THERM => PrintError::Thermistor,
            pst_outcome_PST_CAPPED => PrintError::TooLong,
            _ => PrintError::Strobe,
        })
    }
}

impl Drop for Printer {
    fn drop(&mut self) {
        TAKEN.store(false, Ordering::Relaxed);
    }
}
