//! Cadavre exquis, or Printer Cam Face Remix, on the Vision Print Camera 211646: Julien Dorra's
//! program (github.com/juliendorra/printer-cam-face-remix, commit `ee97a3a`, MIT licence), ported
//! to Rust.
//!
//! A portrait with the lens on the front, then a selfie: each when the oval is green, the eyes
//! found twice in a row. The two faces are levelled and mixed, in slices, a mosaic or halves, and
//! three variations are printed on one strip.
//!
//! | Key | |
//! |---|---|
//! | SHUTTER | the two photos, then the kind of mix |
//! | UP, DOWN | the three variations, or one larger |
//! | PRINT | the strip |
//! | BACK | the selfie again, or from the start |
//! | M | French / English |
//! | POWER held 1 s | the end |
//!
//! What it computes and draws is `face-remix-core`, compared with the C. The camera side is
//! `apx`'s. Both portraits are in memory only, and are wiped when they are done with.
#![no_std]
#![no_main]

use apx::camera::{Camera, CameraError, Lens, State};
use apx::printhead::{self, Refusal};
use apx::time::{Instant, delay_ms};
use apx::{Board, Key, hold, println, service};
use core::sync::atomic::{AtomicBool, Ordering::Relaxed};
use face_remix_core::compose::{self, Mode, PORTRAIT, Portrait, SIZE, Square};
use face_remix_core::lcd::{self, Line, Screen};
use face_remix_core::paper::{self, Issue, Job, LINES, Outcome, Retry};
use face_remix_core::screens::{self, French, Mix};
use face_remix_core::tracker::{self, Eyes, Track};

const _: () = assert!(SIZE == printhead::DOTS && SIZE <= printhead::MAX_LINES);

/// The selfie's live picture and the review each last this long without a key; so does an alert.
const PATIENCE_MS: u32 = 60_000;
/// The printer is off for this long between two prints, and before one is tried again.
const REST_MS: u32 = 5000;
/// A live picture older than this is not one to take a photo by.
const FRESH_MS: u32 = 350;
/// Bits of [`printhead::check`]: supply, strobe and motor. The other is the latch.
const POWERED: u32 = 7;

/// The core's palette, for the screen's hardware.
static PALETTE: [u32; 256] = {
    let (mut palette, mut n) = ([0; 256], 0);
    while n < lcd::BYTES {
        let c = lcd::PALETTE[n] as u32;
        let (r, g, b) = (
            (c >> 11) * 255 / 31,
            (c >> 5 & 63) * 255 / 63,
            (c & 31) * 255 / 31,
        );
        palette[n] = apx::hw::lcd::colour(r as u8, g as u8, b as u8);
        assert!(palette[n] & 0xffff == c);
        n += 1;
    }
    palette
};

struct Buffers {
    screen: Screen,
    faces: [Portrait; 2],
    /// The three variations, as they are printed.
    squares: [Square; 3],
    /// The photo at half size, while the eyes are looked for; what is left of a square, when it is
    /// resumed.
    scratch: Square,
}
static mut BUFFERS: Buffers = Buffers {
    screen: [0; lcd::WIDTH * lcd::HEIGHT],
    faces: [[0; PORTRAIT * PORTRAIT]; 2],
    squares: [[0; SIZE * SIZE]; 3],
    scratch: [0; SIZE * SIZE],
};
static TAKEN: AtomicBool = AtomicBool::new(false);
impl Buffers {
    fn take() -> &'static mut Buffers {
        assert!(!TAKEN.load(Relaxed));
        TAKEN.store(true, Relaxed);
        // SAFETY: once only.
        unsafe { &mut *&raw mut BUFFERS }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum View {
    Live,
    Review,
    /// The sensor gives no picture.
    Failed,
    /// The head's supply is on when it should not be: nothing works but POWER.
    Aborted,
}

struct App {
    board: Board,
    camera: Camera,
    printer_ready: bool,
    /// The picture sent last closes into the eye, or opens again: POWER is held or just let go.
    closing: bool,
    view: View,
    /// 0: the partner, 1: the selfie.
    side: usize,
    track: Track,
    /// When the last live picture was shown.
    shown: Option<Instant>,
    /// Since when the selfie or the review waits.
    waiting: Instant,
    mode: Mode,
    /// 0: the three variations, else the one shown larger.
    detail: u32,
    french: French,
    buffers: &'static mut Buffers,
}

fn mix(faces: &[Portrait; 2], mode: Mode) -> Mix<'_> {
    Mix { faces, mode }
}

impl App {
    fn t(&self, french: &'static str, english: &'static str) -> &'static str {
        self.french.or(french, english)
    }
    /// Sends the screen as colour numbers: each pixel has its own colour. `apx` draws the closing
    /// eye on NV21 only, so while that shows, the picture is sent as NV21.
    fn present(&mut self) {
        let (screen, display) = (&self.buffers.screen, &mut self.board.display);
        self.closing = hold::shown().is_some();
        if self.closing {
            if let Some((luma, chroma)) = display.planes() {
                lcd::planes(screen, luma, chroma);
                display.present_drawn();
            }
        } else if let Some(numbers) = display.colours_turned(0..lcd::HEIGHT) {
            lcd::turned(screen, numbers);
            display.present_colours_turned(0..lcd::HEIGHT, &PALETTE);
        }
    }
    fn notice(&mut self, text: &str) {
        screens::notice(&mut self.buffers.screen, text);
        self.present();
        self.board.display.wait_idle();
    }
    /// The next key pressed, if any.
    fn pressed(&mut self) -> Option<Key> {
        while let Some(event) = self.board.keys.next_event() {
            if event.pressed {
                return Some(event.key);
            }
        }
        None
    }
    /// What was pressed meanwhile does not count.
    fn forget_keys(&mut self) {
        while self.pressed().is_some() {}
    }

    // ------------------------------------------------------------------------------- the two
    // photos
    fn forget_pair(&mut self) {
        self.buffers.faces.as_flattened_mut().fill(0);
        self.buffers.squares.as_flattened_mut().fill(255);
        self.buffers.scratch.fill(255);
        self.wipe_photo();
        self.track = Track::default();
    }
    fn wipe_photo(&mut self) {
        if let Some(mut photo) = self.camera.last_photo() {
            let (luma, chroma) = photo.planes_mut();
            luma.fill(0);
            chroma.fill(0);
        }
    }
    fn start_side(&mut self, side: usize) {
        if self.view == View::Aborted {
            return;
        }
        (self.track, self.shown) = (Track::default(), None);
        self.notice(if side == 0 {
            self.t("A   PARTENAIRE", "A   PARTNER")
        } else {
            "B   SELFIE"
        });
        self.start_lens(side);
    }
    fn start_lens(&mut self, side: usize) {
        self.side = side;
        println!("FACE-REMIX: side {side}");
        let started = self
            .camera
            .start(if side == 0 { Lens::Front } else { Lens::Selfie });
        self.view = View::Live;
        if let Err(e) = started {
            self.no_picture(e);
        }
    }
    fn hardware_fault(&mut self) {
        self.view = View::Aborted;
        println!(
            "FACE-REMIX: printer pins {:#x}: stopped",
            printhead::check()
        );
        self.forget_pair();
        self.notice(self.t("ERREUR MAT@RIELLE", "CHECK HARDWARE"));
    }
    fn no_picture(&mut self, e: CameraError) {
        if e == CameraError::HeadSupplyOn {
            return self.hardware_fault();
        }
        self.view = View::Failed;
        let pair;
        let what = match e {
            CameraError::NoSensor => ["NO SENSOR ANSWERS", ""],
            CameraError::Setup { pair: at } => {
                pair = Line::of(format_args!("AT PAIR {at}"));
                ["REGISTER TABLE STOPPED", &pair]
            }
            _ => ["SENSOR SENDS NO FRAMES", ""],
        };
        let screen = &mut self.buffers.screen;
        screens::sensor_problem(screen, apx::BUILD_ID, self.side, what, self.french);
        self.present();
    }
    /// The next live picture, if there is one: the eyes looked for, and shown.
    fn live(&mut self) {
        let from = Instant::now();
        let new = match self.camera.poll() {
            Some(picture) => {
                self.track.follow(picture.luma(), service);
                let (screen, track) = (&mut self.buffers.screen, &self.track);
                let found = from.ms_since();
                screens::viewfinder(
                    screen,
                    picture.luma(),
                    track,
                    self.side,
                    self.french,
                    service,
                );
                Some(found)
            }
            None => None,
        };
        if let Some(found) = new {
            self.present();
            if self.camera.pictures() <= 4 {
                let (hits, eyes, all) = (self.track.hits, self.track.eyes, from.ms_since());
                println!("FACE-REMIX: hits {hits}, {eyes:?}: {found} ms, shown in {all}");
            }
            self.shown = Some(Instant::now());
        }
        if let State::Failed(e) = self.camera.state() {
            self.no_picture(e);
        }
    }
    fn go_on(&mut self) {
        (self.track, self.shown, self.view) = (Track::default(), None, View::Live);
        if let Err(e) = self.camera.resume() {
            self.no_picture(e);
        }
    }
    /// SHUTTER on the live picture.
    fn capture(&mut self) {
        let fresh = self.shown.is_some_and(|t| t.ms_since() < FRESH_MS);
        if self.camera.pictures() < 2 || !fresh || !self.track.ready() {
            return;
        }
        let Some(small) = self.buffers.scratch.first_chunk_mut() else {
            return;
        };
        match self.camera.take_photo() {
            Ok(photo) => compose::halve(photo.luma(), small, service),
            Err(e) => {
                println!("FACE-REMIX: no photo: {e:?}");
                self.shown = None;
                if let Err(e) = self.camera.resume() {
                    self.no_picture(e);
                }
                return;
            }
        }
        self.notice(self.t("ALIGNEMENT...", "ALIGNING..."));
        let from = Instant::now();
        let Some(small) = self.buffers.scratch.first_chunk_mut() else {
            return;
        };
        let eyes: Eyes = tracker::find(small, service);
        let face = &mut self.buffers.faces[self.side];
        let aligned = eyes.confidence != 0 && compose::align(small, &eyes, face, service);
        small.fill(0);
        self.wipe_photo();
        println!(
            "FACE-REMIX: photo {}: {eyes:?} in {} ms",
            self.side,
            from.ms_since()
        );
        if !aligned {
            self.notice(self.t("VISAGE PERDU", "FACE LOST"));
            delay_ms(450);
            return self.go_on();
        }
        self.waiting = Instant::now();
        if self.side == 0 {
            self.start_side(1);
        } else {
            (self.mode, self.detail, self.view) = (Mode::Slices, 0, View::Review);
            self.review();
        }
        self.waiting = Instant::now();
    }

    // ------------------------------------------------------------------------------- the review
    fn review(&mut self) {
        let Buffers { screen, faces, .. } = &mut *self.buffers;
        screens::review(
            screen,
            mix(faces, self.mode),
            self.detail,
            self.french,
            service,
        );
        self.present();
        println!("FACE-REMIX: review, {:?}, {}", self.mode, self.detail);
    }

    // ------------------------------------------------------------------------------- the strip
    /// The three prints, one after the other. Nothing of them stays, however it ends.
    fn print_strip(&mut self) {
        if !self.printer_ready {
            let job = Job::rejected(1, Issue::Unavailable, paper::feed_after(0));
            self.alert(&job, Retry::CloseOnly);
            return;
        }
        self.notice(self.t("PR@PARATION...", "PREPARING..."));
        let from = Instant::now();
        // all three before anything heats
        for part in 0..3 {
            let Buffers { faces, squares, .. } = &mut *self.buffers;
            let square = &mut squares[part as usize];
            compose::render(faces, square, self.mode, part, service);
            let (percent, light) = paper::heat(square);
            println!(
                "FACE-REMIX: part {}: {percent}% of dot-passes heated",
                part + 1
            );
            if !light {
                let job = Job::rejected(part + 1, Issue::Dark, paper::feed_after(part));
                self.alert(&job, Retry::CloseOnly);
                return;
            }
        }
        println!("FACE-REMIX: prepared in {} ms", from.ms_since());
        for part in 0..3 {
            screens::printing(&mut self.buffers.screen, part + 1, self.french);
            self.present();
            let Some(job) = self.job(part, 0, 0) else {
                return;
            };
            if job.failed() && !self.recover(part, job) {
                return;
            }
            if part < 2 && !self.rest(part + 1) {
                return;
            }
        }
    }
    /// Prints what is left of a part after `skip` lines, then feeds what is left after `fed`.
    /// `None`: the printer's pins are not at rest after it, and the program is stopped.
    fn job(&mut self, part: u32, skip: u32, fed: u32) -> Option<Job> {
        let (lines, feed) = (LINES - skip, paper::feed_after(part) - fed);
        if !self.board.display.wait_idle() || printhead::check() & POWERED != 0 {
            return Some(Job::rejected(part + 1, Issue::Busy, feed));
        }
        let Buffers {
            squares, scratch, ..
        } = &mut *self.buffers;
        let square = &squares[part as usize];
        let page = match skip {
            0 => Some(&square[..]),
            LINES => None,
            _ => Some(paper::rest(square, skip as usize, scratch)),
        };
        apx::console::flush();
        let (outcome, r) = printhead::job(page, feed);
        println!(
            "FACE-REMIX: part {}, after {skip}: {outcome:?} {r:?}",
            part + 1
        );
        if printhead::check() & POWERED != 0 {
            self.hardware_fault();
            return None;
        }
        // `apx` has one name for not started and for stopped
        let started = r.pulses != 0 || r.fed != 0;
        let mut adc = r.thermistor_lowest as u32;
        let outcome = match outcome {
            printhead::Outcome::Done => Outcome::Done,
            printhead::Outcome::Pins(_) => Outcome::RefusedPins,
            printhead::Outcome::NoPaper if started => Outcome::PaperOut,
            printhead::Outcome::NoPaper => Outcome::RefusedNoPaper,
            printhead::Outcome::TooHot if started => Outcome::StoppedHot,
            printhead::Outcome::TooHot => Outcome::RefusedHot,
            printhead::Outcome::Thermistor if started => {
                adc = match r.refusal {
                    Some(Refusal::Value(value)) => value as u32,
                    _ => 0xffff,
                };
                Outcome::StoppedThermistor
            }
            printhead::Outcome::Thermistor => Outcome::RefusedThermistor,
            printhead::Outcome::TooLong => Outcome::TooLong,
            printhead::Outcome::Strobe => Outcome::StoppedStrobe,
        };
        let job = Job {
            number: part + 1,
            issue: Issue::Driver,
            outcome,
            lines: r.lines,
            lines_asked: lines,
            fed: r.fed,
            feed_asked: feed,
            pulses: r.pulses,
            adc,
        };
        Some(job.checked())
    }
    /// After a print that stopped: says so, and does what is asked for, once. Whether the part is
    /// done.
    fn recover(&mut self, part: u32, job: Job) -> bool {
        let retry = job.retry();
        if !self.alert(&job, retry) {
            return false;
        }
        let (skip, fed) = match retry {
            Retry::FinishRows => (job.lines, 0),
            Retry::FinishFeed => (LINES, job.fed),
            _ => (0, 0),
        };
        if skip != 0 && skip < LINES {
            let Buffers {
                squares, scratch, ..
            } = &mut *self.buffers;
            // what is left may be too dark alone
            if !paper::heat(paper::rest(&squares[part as usize], skip as usize, scratch)).1 {
                self.alert(
                    &Job {
                        issue: Issue::Dark,
                        ..job
                    },
                    Retry::CloseOnly,
                );
                return false;
            }
        }
        self.notice(if skip == LINES {
            self.t("AVANCE...", "FEEDING...")
        } else {
            self.t("IMPRESSION...", "PRINTING...")
        });
        let Some(mut again) = self.job(part, skip, fed) else {
            return false;
        };
        if again.failed() {
            if again.issue == Issue::Busy {
                again = Job {
                    issue: Issue::Busy,
                    ..job
                };
            } else {
                again.lines += skip;
                again.fed += fed;
                (again.lines_asked, again.feed_asked) = (LINES, job.feed_asked);
            }
            self.alert(&again, Retry::CloseOnly);
            return false;
        }
        true
    }
    /// Says why a print stopped. True: PRINT was pressed for what `retry` offers, 5 s later at the
    /// soonest.
    fn alert(&mut self, job: &Job, retry: Retry) -> bool {
        println!("FACE-REMIX: alert, {job:?}, {retry:?}");
        let from = Instant::now();
        let mut ready = false;
        self.show_alert(job, retry, ready);
        self.forget_keys();
        loop {
            service();
            self.end_if_asked();
            if from.ms_since() >= PATIENCE_MS {
                return false;
            }
            if retry != Retry::CloseOnly && !ready && from.ms_since() >= REST_MS {
                ready = true;
                self.show_alert(job, retry, ready);
                self.forget_keys();
            }
            match self.pressed() {
                Some(Key::Back) => return false,
                Some(Key::M) => {
                    self.french.0 = !self.french.0;
                    self.show_alert(job, retry, ready);
                }
                Some(Key::Print) if ready => return true,
                _ => {}
            }
        }
    }
    fn show_alert(&mut self, job: &Job, retry: Retry, ready: bool) {
        screens::alert(&mut self.buffers.screen, job, retry, ready, self.french);
        self.present();
        self.board.display.wait_idle();
    }
    /// Five seconds with the printer off before part `next`. False: BACK or POWER, the rest is not
    /// wanted.
    fn rest(&mut self, next: u32) -> bool {
        let from = Instant::now();
        let mut said = 0;
        self.forget_keys();
        loop {
            service();
            let pressed = self.pressed();
            if [Key::Back, Key::Power]
                .iter()
                .any(|&k| pressed == Some(k) || self.board.keys.held(k))
            {
                println!("FACE-REMIX: the rest is not printed");
                self.notice(self.t("SUITE ANNUL@E", "REMAINDER CANCELLED"));
                delay_ms(900);
                return false;
            }
            let elapsed = from.ms_since();
            if elapsed >= REST_MS {
                return true;
            }
            let seconds = 5 - elapsed / 1000;
            if seconds != said {
                said = seconds;
                let Buffers { screen, faces, .. } = &mut *self.buffers;
                let mix = mix(faces, self.mode);
                screens::countdown(screen, mix, next + 1, seconds, self.french, service);
                self.present();
                self.board.display.wait_idle();
            }
        }
    }

    // ------------------------------------------------------------------------------- the keys
    fn end_if_asked(&mut self) {
        if self.board.quit_asked() {
            println!("FACE-REMIX: end");
            self.forget_pair();
            self.camera.pause();
            apx::exit()
        }
        // the eye, closing or opening
        if self.closing != hold::shown().is_some() {
            self.present();
        } else if self.closing && self.board.display.idle() {
            self.board.display.present_drawn();
        }
    }
    fn key(&mut self, key: Key) {
        if key == Key::M {
            self.french.0 = !self.french.0;
            if self.view == View::Review {
                self.review();
            }
            return;
        }
        match (self.view, key) {
            (View::Review, Key::Print) => {
                self.print_strip();
                self.forget_pair();
                self.start_side(0);
            }
            (View::Review, Key::Back) => {
                self.buffers.faces[1].fill(0);
                self.go_on();
                self.waiting = Instant::now();
            }
            (View::Review, Key::Shutter) => {
                self.mode = self.mode.next();
                self.review();
            }
            (View::Review, Key::Up | Key::Down) => {
                self.detail = (self.detail + if key == Key::Up { 1 } else { 3 }) % 4;
                self.review();
            }
            (View::Live | View::Failed, Key::Back) if self.side == 1 => {
                self.forget_pair();
                self.start_side(0);
            }
            (View::Failed, Key::Shutter) => self.start_side(self.side),
            (View::Live, Key::Shutter) => self.capture(),
            _ => return,
        }
        self.forget_keys();
    }
    fn run(&mut self) -> ! {
        loop {
            service();
            self.end_if_asked();
            if self.view == View::Aborted {
                continue;
            }
            if self.view == View::Live {
                self.live();
            }
            if self.side == 1 && self.waiting.ms_since() >= PATIENCE_MS {
                println!("FACE-REMIX: a minute without a key");
                self.forget_pair();
                self.start_side(0);
                continue;
            }
            if let Some(key) = self.pressed() {
                self.key(key);
            }
        }
    }
}

#[unsafe(no_mangle)]
pub extern "C" fn main() -> i32 {
    // the head off before anything else
    let supply_on = printhead::supply_high();
    printhead::strobe_low();
    printhead::cold_setup();
    let pins = printhead::check();
    let board = Board::init();
    println!(
        "FACE-REMIX: build {}, printer pins {pins:#x}, {:?}",
        apx::BUILD_ID,
        apx::mem::layout()
    );
    let mut app = App {
        board,
        camera: Camera::take().expect("one camera"),
        printer_ready: pins == 0,
        closing: false,
        view: View::Live,
        side: 0,
        track: Track::default(),
        shown: None,
        waiting: Instant::now(),
        mode: Mode::Slices,
        detail: 0,
        french: French(true),
        buffers: Buffers::take(),
    };
    if supply_on {
        app.hardware_fault();
    } else {
        app.start_lens(0);
    }
    app.run()
}
