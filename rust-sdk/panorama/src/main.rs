//! Panorama on the camera: Julien Dorra's program (github.com/juliendorra/printer-cam-panorama,
//! MIT, ../LICENSE) with `apx`'s keys, screen, sensors and printer around `core/`. The order of
//! things is that of its firmware/app.h, print.h and cache.h.
#![no_std]
#![no_main]
#![forbid(unsafe_op_in_unsafe_fn)]

use apx::{
    Board, Key,
    camera::{Camera, CameraError, Lens, State},
    display::{Palette, Rgb},
    printer::{PrintError, Printer, Report},
    println,
    time::Instant,
};
use panorama_core::{
    alert::{Action, Issue, Job, Outcome},
    cache::{Cache, FIRST_STYLE, STYLES},
    engrave,
    guide::{Take, shutter_match},
    lcd::{self, Line, Screen},
    raster::{self, FEED, Raster},
    screens::{Review, View, coverage, long_strip},
    stitch::{Dir, LIMIT, Match, PIX, Panorama, Work},
};

/// A picture older than this is not taken.
const FRESH_MS: u32 = 400;
/// SHUTTER held so long in the preview: the whole panorama.
const WHOLE_MS: u32 = 700;
/// The printer's rest before it is offered again, and how long an alert stays.
const REST_MS: u32 = 5000;
const ALERT_MS: u32 = 60_000;

// 2.7 MB, zeros (so nothing of them is in the file).
static mut PAN: Panorama = Panorama::new();
static mut WORK: Work = Work::new();
static mut SAMPLE: [u8; PIX] = [0; PIX];
static mut CACHE: Cache = Cache::new();

/// The colours for the screen's hardware; those that are not used are black.
static PALETTE: [u32; 256] = {
    let mut palette = [apx::hw::lcd::colour(0, 0, 0); 256];
    let mut n = 0;
    while n < lcd::COLOURS {
        let [r, g, b] = lcd::colour(n as u8);
        palette[n] = apx::hw::lcd::colour(r, g, b);
        n += 1;
    }
    palette
};

#[derive(Clone, Copy, PartialEq, Eq)]
enum Mode {
    Live,
    Preview,
    /// The sensor does not work.
    Failed,
}

struct App {
    board: Board,
    /// The picture is closing into the eye, or opening again.
    closing: bool,
    camera: Camera,
    printer: Option<Printer>,
    french: bool,
    mode: Mode,
    pan: &'static mut Panorama,
    work: &'static mut Work,
    sample: &'static mut [u8; PIX],
    cache: &'static mut Cache,
    take: Take,
    found: Match,
    /// When the last picture was shown, if none has been taken since.
    seen: Option<Instant>,
    style: usize,
    /// The shot shown in the preview, from 1; 0 for all.
    detail: usize,
    /// The style shown is still being made.
    pending: bool,
    printed: bool,
    figures: Timing,
    /// For the log: the longest step of the masks in the preview.
    step_us: u32,
}

/// For the log: how long things take, in microseconds.
#[derive(Default)]
struct Timing {
    frames: u32,
    since: Option<Instant>,
    align: u32,
    draw: u32,
}

fn idle() {
    apx::service();
}

impl App {
    /// The camera's needs, and the end of the program.
    fn serve(&mut self) {
        apx::service();
        if self.board.quit_asked() {
            println!("PANORAMA end");
            apx::exit();
        }
        // the live view sends pictures by itself
        let shown = apx::hold::shown().is_some();
        let still = shown && self.mode != Mode::Live && self.board.display.idle();
        if shown != self.closing || still {
            self.show();
        }
    }
    /// Sends the frame as colour numbers, which the screen's hardware looks up: every pixel has its own
    /// colour, as text two pixels thick needs. While POWER is held, the way that closes into the eye.
    fn show(&mut self) {
        self.closing = apx::hold::shown().is_some();
        if self.closing {
            self.board.display.present(&self.board.frame);
        } else if let Some(lines) = self.board.display.colours_turned(0..lcd::HEIGHT)
            && let Ok(lines) = lines.try_into()
        {
            lcd::turn(self.board.frame.pixels(), lines);
            self.board
                .display
                .present_colours_turned(0..lcd::HEIGHT, &PALETTE);
        }
    }
    fn draw(&mut self, draw: impl FnOnce(&mut Screen)) {
        self.board.display.wait_idle();
        draw(&mut Screen {
            px: self.board.frame.pixels_mut(),
            french: self.french,
        });
        self.show();
    }
    fn notice(&mut self, french: &'static str, english: &'static str) {
        self.draw(|s| s.notice(s.t(french, english)));
        self.board.display.wait_idle();
    }

    fn reset(&mut self, dir: Dir) {
        self.cache.live = false;
        self.take = Take::default();
        self.pan.begin(dir);
        self.detail = 0;
        self.look_again();
    }
    /// What is known of the last picture is about another panorama.
    fn look_again(&mut self) {
        (self.seen, self.found) = (None, Match::default());
    }

    fn viewfinder(&mut self) {
        self.board.display.wait_idle();
        let view = View {
            pan: self.pan,
            work: self.work,
            sample: self.sample,
            found: self.found,
            held: self.take.held,
            ms: apx::time::ms(),
        };
        let px = self.board.frame.pixels_mut();
        Screen {
            px,
            french: self.french,
        }
        .viewfinder(&view, idle);
        self.show();
    }

    /// A new picture, if there is one.
    fn live(&mut self) {
        let Some(picture) = self.camera.poll() else {
            if let State::Failed(_) = self.camera.state() {
                self.mode = Mode::Failed;
                self.sensor_problem();
            }
            return;
        };
        if self.take.held {
            return;
        }
        self.pan.orient(picture.luma(), self.sample);
        drop(picture);
        let start = Instant::now();
        if self.pan.n > 0 {
            self.found = self.pan.align(self.work, self.sample, idle);
            self.take.track(self.found);
            if self.take.held {
                println!("PANORAMA held {}", self.pan.n + 1);
            }
        }
        self.figures.align += start.us_since();
        let start = Instant::now();
        self.viewfinder();
        self.figures.draw += start.us_since();
        self.seen = Some(Instant::now());
        self.count();
    }
    /// Every five seconds, the frames per second and what they take.
    fn count(&mut self) {
        let t = &mut self.figures;
        let since = *t.since.get_or_insert_with(Instant::now);
        t.frames += 1;
        if since.ms_since() >= 5000 {
            let (tenths, n) = (t.frames * 10_000 / since.ms_since(), t.frames);
            let (whole, tenth, align, draw) = (tenths / 10, tenths % 10, t.align / n, t.draw / n);
            println!("PANORAMA {whole}.{tenth} fps, align {align} us, screen {draw} us");
            *t = Timing::default();
        }
    }

    fn sensor_problem(&mut self) {
        let what = match self.camera.state() {
            State::Failed(CameraError::HeadSupplyOn) => Line::new(format_args!("HEAD SUPPLY ON")),
            State::Failed(CameraError::NoSensor) => Line::new(format_args!("NO SENSOR ANSWERS")),
            State::Failed(CameraError::Setup { pair }) => {
                Line::new(format_args!("SETUP STOPPED AT {pair}"))
            }
            _ => Line::new(format_args!("NO PICTURE CAME")),
        };
        let (pictures, errors) = (self.camera.pictures(), self.camera.errors());
        let counts = Line::new(format_args!("PICTURES {pictures} ERRORS {errors}"));
        self.draw(|s| s.sensor_problem(apx::BUILD_ID, [what.as_str(), counts.as_str()]));
    }

    /// Draws the preview, or that its style is being made.
    fn review(&mut self) {
        self.board.display.wait_idle();
        let ready = self.cache.get(self.style);
        let (id, cuts) = STYLES[self.style];
        self.pending = cuts.is_some() && ready.is_none();
        let review = Review {
            pan: self.pan,
            style: self.style,
            mask: ready,
            detail: self.detail,
            printed: self.printed,
        };
        let start = Instant::now();
        let px = self.board.frame.pixels_mut();
        Screen {
            px,
            french: self.french,
        }
        .review(&review, idle);
        let ink = ready.map_or(0, |(_, black)| coverage(self.pan, black));
        self.show();
        if self.pending {
            if !self.cache.in_batch(self.style) {
                self.cache.start(self.style);
            }
            return;
        }
        let (detail, us) = (self.detail, start.us_since());
        let step = core::mem::take(&mut self.step_us);
        println!("PANORAMA preset {id} zoom {detail} ink {ink}, screen {us} us, step {step} us");
    }
    /// Makes some more of the masks; the preview is drawn once its own is finished.
    fn prefetch(&mut self) {
        let start = Instant::now();
        self.cache.prefetch(self.pan, self.style, idle);
        self.step_us = self.step_us.max(start.us_since());
        if self.pending && self.cache.get(self.style).is_some() {
            self.review();
        }
    }
    fn preview(&mut self) {
        let start = Instant::now();
        self.camera.pause();
        self.mode = Mode::Preview;
        (self.printed, self.take) = (false, Take::default());
        self.detail = long_strip(self.pan) as usize;
        self.cache.open();
        self.review();
        while self.pending {
            self.serve();
            self.prefetch();
        }
        let (n, ms) = (self.pan.n, start.ms_since());
        let (length, span, rows) = (self.pan.length, self.pan.span(), raster::rows(self.pan));
        println!("PANORAMA preview {n} views {length} x {span} paper {rows}, after {ms} ms");
        while self.board.keys.next_event().is_some() {}
    }

    /// Prints the lines from `skip` on, or none, and feeds; `left`: what they heat, if that is
    /// known. What was done and what the lines were to heat, or why it did not start.
    fn run(
        &mut self,
        skip: Option<u32>,
        feed: u32,
        left: Option<u32>,
    ) -> Result<(Job, u32), Issue> {
        let layout = Raster::new(self.pan);
        let (pan, mask) = (&*self.pan, self.cache.get(self.style).map(|(mask, _)| mask));
        let row = |n: u32, dots: &mut [u8; raster::HEAD_DOTS]| match mask {
            Some(mask) => engrave::render(&layout, pan, mask, n, dots),
            None => layout.render(pan, n, dots),
        };
        let lines = skip.map_or(0, |skip| layout.rows - skip);
        let mut job = Job::refused(lines, feed);
        let Some(printer) = &mut self.printer else {
            return Err(Issue::Unavailable);
        };
        let (result, heated) = if let Some(skip) = skip {
            let figures = raster::figures(lines, |n, dots| row(skip + n, dots), idle);
            if let Some(left) = left {
                if !figures.ok {
                    return Err(Issue::Dark);
                } else if left != figures.heated {
                    return Err(Issue::Count);
                }
            } else if !figures.ok {
                job.outcome = Outcome::RefusedPage;
                return Ok((job, figures.heated));
            }
            let mut make = |n: u32, dots: &mut [u8; raster::HEAD_DOTS]| row(skip + n, dots);
            (printer.print_rows(lines, feed, &mut make), figures.heated)
        } else {
            (printer.feed(feed), 0)
        };
        let report = printer.last_report();
        println!("PANORAMA print {result:?} {report:?}");
        let started = report.pulses > 0 || report.fed > 0;
        job.outcome = match result {
            Ok(_) => Outcome::Done,
            Err(PrintError::Pins(_)) => Outcome::RefusedPins,
            Err(PrintError::NoPaper) if started => Outcome::PaperOut,
            Err(PrintError::NoPaper) => Outcome::RefusedNoPaper,
            Err(PrintError::TooHot) if started => Outcome::StoppedHot,
            Err(PrintError::TooHot) => Outcome::RefusedHot,
            Err(PrintError::Thermistor) if started => Outcome::StoppedThermistor,
            Err(PrintError::Thermistor) => Outcome::RefusedThermistor,
            Err(PrintError::Strobe | PrintError::TooLong) => Outcome::StoppedStrobe,
            Err(PrintError::Empty | PrintError::TooManyLines) => return Err(Issue::Layout),
            Err(_) => return Err(Issue::Busy),
        };
        let Report {
            lines: printed,
            fed,
            pulses,
            heated: hot,
            thermistor_last,
            ..
        } = report;
        (job.printed, job.fed, job.pulses, job.heated) = (printed, fed, pulses, hot);
        job.thermistor = thermistor_last;
        Ok((job, heated))
    }

    /// The print, with what can be done if it does not go well. Whether there is one to show for
    /// it.
    fn print(&mut self) -> bool {
        let rows = raster::rows(self.pan);
        self.notice("IMPRESSION...", "PRINTING...");
        let (job, heated, issue) = match self.run(Some(0), FEED, None) {
            Err(issue) => (Job::refused(rows, FEED), 0, Some(issue)),
            Ok((job, heated)) => (job, heated, job.issue(rows, FEED, heated)),
        };
        self.check_supply();
        let Some(issue) = issue else { return true };
        let action = job.recovery(issue, rows, FEED, heated);
        if !self.alert(&job, issue, action) {
            return false;
        }
        let (skip, fed) = match action {
            Action::CloseOnly => return false,
            Action::FinishRows => (Some(job.printed), 0),
            Action::FinishFeed => (None, job.fed),
            Action::TryFirst | Action::NewRoll => (Some(0), 0),
        };
        let done = if skip == Some(0) { 0 } else { job.printed };
        let left = heated.wrapping_sub(if done > 0 { job.heated } else { 0 });
        match skip {
            Some(_) => self.notice("IMPRESSION...", "PRINTING..."),
            None => self.notice("AVANCE...", "FEEDING..."),
        }
        let (mut again, issue) = match self.run(skip, FEED - fed, Some(left)) {
            Err(issue) => (job, Some(issue)),
            Ok((again, hot)) => (again, again.issue(rows - done, FEED - fed, hot)),
        };
        self.check_supply();
        let Some(issue) = issue else { return true };
        if again != job {
            (again.printed, again.asked) = (again.printed + done, rows);
            (again.fed, again.asked_feed) = (again.fed + fed, FEED);
        }
        self.alert(&again, issue, Action::CloseOnly);
        false
    }
    /// The head's supply still on: nothing more is done but turning off.
    fn check_supply(&mut self) {
        if apx::printhead::supply_high() {
            println!("PANORAMA head supply still on");
            self.notice("ERREUR MAT@RIELLE", "CHECK HARDWARE");
            loop {
                self.serve();
            }
        }
    }

    /// Shows what is wrong until a key is pressed. Whether to do what is offered.
    fn alert(&mut self, job: &Job, issue: Issue, action: Action) -> bool {
        println!("PANORAMA alert {issue:?} {action:?} {job:?}");
        let start = Instant::now();
        let mut ready = false;
        while self.board.keys.next_event().is_some() {}
        self.draw(|s| s.print_alert(job, issue, action, ready));
        while start.ms_since() < ALERT_MS {
            self.serve();
            if action != Action::CloseOnly && !ready && start.ms_since() >= REST_MS {
                ready = true;
                while self.board.keys.next_event().is_some() {}
                self.draw(|s| s.print_alert(job, issue, action, ready));
            }
            match self.pressed() {
                Some(Key::Back) => return false,
                Some(Key::M) => {
                    self.french = !self.french;
                    self.draw(|s| s.print_alert(job, issue, action, ready));
                }
                Some(Key::Print) if ready => return true,
                _ => {}
            }
        }
        false
    }

    fn pressed(&mut self) -> Option<Key> {
        while let Some(event) = self.board.keys.next_event() {
            if event.pressed {
                return Some(event.key);
            }
        }
        None
    }
    fn any_held(&self) -> bool {
        Key::ALL.into_iter().any(|key| self.board.keys.held(key))
    }

    fn preview_key(&mut self, key: Key) {
        match key {
            Key::Back => {
                self.reset(self.pan.dir);
                (self.printed, self.pending) = (false, false);
                self.mode = Mode::Live;
                let _ = self.camera.resume(); // a failure is in its state
            }
            Key::Up | Key::Down => {
                let n = STYLES.len();
                self.cache.upwards = key == Key::Up;
                self.style = (self.style + if key == Key::Up { n - 1 } else { 1 }) % n;
                self.review();
            }
            Key::Shutter => {
                self.detail = (self.detail + 1) % (self.pan.n + 1);
                self.review();
            }
            Key::Print if !self.pending => {
                self.printed |= self.print();
                while self.board.keys.next_event().is_some() {}
                self.review();
            }
            _ => {}
        }
    }

    fn live_key(&mut self, key: Key) {
        let n = self.pan.n;
        match key {
            Key::Back if self.take.held => {
                self.take.reject(self.found);
                self.seen = None;
                println!("PANORAMA retake {n}");
            }
            Key::Shutter
                if self.take.held || self.seen.is_some_and(|t| t.ms_since() < FRESH_MS) =>
            {
                if n > 0 {
                    self.found = shutter_match(self.found);
                }
                println!("PANORAMA match {:?}", self.found);
                if self.pan.append(self.work, self.sample, self.found, idle) {
                    self.take = Take::default();
                    self.look_again();
                    self.cache.warm(self.pan, self.style);
                    println!("PANORAMA kept {}", self.pan.n);
                    if self.pan.n == LIMIT {
                        self.preview();
                    }
                }
            }
            _ if self.take.held => {}
            Key::Up if n == 0 => self.reset(self.pan.dir.turned(3)),
            Key::Down if n == 0 => self.reset(self.pan.dir.turned(1)),
            Key::Back if n > 0 => {
                self.take = Take::default();
                self.pan.undo(self.work, idle);
                self.cache.warm(self.pan, self.style);
                self.look_again();
            }
            Key::Print if n >= 2 => self.preview(),
            _ => {}
        }
    }

    fn language(&mut self) {
        self.french = !self.french;
        println!("PANORAMA fr {}", self.french as u32);
        match self.mode {
            Mode::Preview => self.review(),
            Mode::Failed => self.sensor_problem(),
            Mode::Live if self.take.held => self.viewfinder(),
            Mode::Live => {}
        }
    }

    fn run_forever(&mut self) -> ! {
        // SHUTTER pressed in the preview and still held
        let mut zoom: Option<Instant> = None;
        loop {
            self.serve();
            match self.mode {
                Mode::Live => {
                    self.live();
                    if self.cache.live && self.cache.busy() && !self.any_held() {
                        self.cache.step(self.pan, idle);
                    }
                }
                Mode::Preview => self.prefetch(),
                Mode::Failed => {}
            }
            if !self.board.keys.held(Key::Shutter) {
                zoom = None;
            } else if self.mode == Mode::Preview && zoom.is_some_and(|t| t.ms_since() >= WHOLE_MS) {
                (zoom, self.detail) = (None, 0);
                self.review();
            }
            let Some(key) = self.pressed() else { continue };
            match (key, self.mode) {
                (Key::Power, _) => {}
                (Key::M, _) => self.language(),
                (Key::Shutter, Mode::Failed) => {
                    self.mode = Mode::Live;
                    let _ = self.camera.start(Lens::Front); // a failure is in its state
                }
                (_, Mode::Failed) => {}
                (key, Mode::Preview) => {
                    if key == Key::Shutter {
                        zoom = Some(Instant::now());
                    }
                    self.preview_key(key);
                }
                (key, Mode::Live) => self.live_key(key),
            }
        }
    }
}

#[unsafe(no_mangle)]
pub extern "C" fn main() -> i32 {
    let mut board = Board::init();
    println!("PANORAMA {}", apx::BUILD_ID);
    // first of all: this drives the print head's strobe low
    let printer = Printer::init()
        .inspect_err(|e| println!("PANORAMA no printer: {e:?}"))
        .ok();
    // the same for the way of `show` that closes
    let mut palette = Palette::black();
    for n in 0..lcd::COLOURS as u8 {
        let [r, g, b] = lcd::colour(n);
        palette.set(n, Rgb::new(r, g, b));
    }
    board.display.set_palette(&palette);
    let mut camera = Camera::take().expect("one camera");
    let _ = camera.start(Lens::Front); // a failure is in its state
    // SAFETY: main runs once, and nothing else uses them.
    let (pan, work, sample, cache) = unsafe {
        (
            &mut *&raw mut PAN,
            &mut *&raw mut WORK,
            &mut *&raw mut SAMPLE,
            &mut *&raw mut CACHE,
        )
    };
    pan.begin(Dir::Right);
    let mut app = App {
        board,
        closing: false,
        camera,
        printer,
        french: true,
        mode: Mode::Live,
        pan,
        work,
        sample,
        cache,
        take: Take::default(),
        found: Match::default(),
        seen: None,
        style: FIRST_STYLE,
        detail: 0,
        pending: false,
        printed: false,
        figures: Timing::default(),
        step_us: 0,
    };
    app.run_forever()
}
