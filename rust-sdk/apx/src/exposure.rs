//! The exposure as the user sets it on a video or webcam page, and a band that shows the one in use. Feature `video`.
//!
//! AUTO first: the sensor's automatic exposure, under the program's cap ([`Camera::set_longest_exposure`]). Then fixed exposures
//! of 1, 2, 4, 8, 16, 33, 50 and 80 ms ([`Camera::set_fixed_exposure`]). While the band is hidden, a press of UP or DOWN only
//! shows it, also if held. While it shows: UP longer, DOWN shorter, one step a press, slowly on while held, stopping at both ends; below 1 ms is AUTO. UP out of AUTO goes to the first step longer than what the sensor is
//! using. The band shows what the sensor's registers say, so in AUTO its mark moves by itself.
//!
//! A program whose loop keeps the CPU for more than 5 ms (a webcam's does) needs the SDK built with `APX_ADC_SPARSE_POLL=1`:
//! without it key readings are given up, and a held key is seen released and pressed again.
//!
//! Keep one `Exposure` for the whole run: the choice then survives a change of lens and leaving the page.
//!
//! ```ignore
//! exposure.enter(&mut camera);                              // on coming to the page
//! loop {
//!     if let Some(event) = board.keys.next_event() { exposure.event(&event, &mut camera); }
//!     exposure.poll(&mut camera);                           // keys held, and the registers 4 times a second
//!     if exposure.showing() {                               // after a press: 5 s in AUTO, else 2 s
//!         exposure.draw(&mut board.frame, pictures_per_second, PAPER, INK);
//!     }                                                     // then present_latest(.., Some(&board.frame))
//! }
//! exposure.leave(&mut camera);                              // photos get the automatic exposure again
//! ```
use crate::camera::Camera;
use crate::display::{Frame, Idx, LABEL_ROWS};
use crate::keyicon::{self, Icon, IconSize};
use crate::keys::{Key, KeyEvent, Repeat};
use crate::println;
use crate::time::{Instant, TICK_HZ};
use embedded_graphics::{
    mono_font::{MonoTextStyle, ascii::{FONT_6X10, FONT_9X15}},
    prelude::*,
    primitives::{PrimitiveStyle, Rectangle},
    text::Text,
};

/// The fixed exposures, in ms, and the same in the sensor's lines of 66.6 us.
const MS: [u32; 8] = [1, 2, 4, 8, 16, 33, 50, 80];
const LINES: [u16; 8] = [15, 30, 60, 120, 240, 495, 750, 1201];
/// A press this soon after the same key's release is the same press: the key ladder's value leaving its range for a moment.
const BOUNCE_TICKS: u32 = TICK_HZ / 10;
/// Between steps while a key is held.
const REPEAT_MS: u32 = 300;
/// Between readings of the sensor while the band shows.
const READ_MS: u32 = 250;

pub struct Exposure {
    /// The cap of AUTO, in steps of 10 ms.
    automatic: u8,
    /// An index in [`MS`]; `None`: AUTO.
    chosen: Option<usize>,
    repeat: Repeat,
    /// The tick of the last release of UP and of DOWN.
    released: [Option<u32>; 2],
    changed: Option<Instant>,
    /// The lines the sensor was using, and when that was read.
    lines: Option<u16>,
    read: Option<Instant>,
    logged: usize,
    bounces: u32,
    /// The key held is the press that brought the band up: it does not repeat.
    showing_only: bool,
}

impl Exposure {
    /// `automatic`: the cap of AUTO, in steps of 10 ms.
    pub fn new(automatic: u8) -> Exposure {
        Exposure { automatic, chosen: None, repeat: Repeat::new(), released: [None; 2], changed: None, lines: None, read: None, logged: MS.len(), bounces: 0, showing_only: false }
    }
    /// The user's fixed exposure in ms; `None`: AUTO.
    pub fn chosen(&self) -> Option<u32> {
        self.chosen.map(|n| MS[n])
    }
    pub fn enter(&mut self, camera: &mut Camera) {
        (self.repeat, self.released, self.changed, self.lines, self.read) = (Repeat::new(), [None; 2], None, None, None);
        camera.set_longest_exposure(Some(self.automatic));
        camera.set_fixed_exposure(self.chosen.map(|n| LINES[n]));
    }
    /// The sensor's own exposure again. The choice is kept.
    pub fn leave(&mut self, camera: &mut Camera) {
        self.log();
        camera.set_fixed_exposure(None);
        camera.set_longest_exposure(None);
    }
    /// Every key event goes here.
    pub fn event(&mut self, e: &KeyEvent, camera: &mut Camera) {
        self.repeat.event(e);
        let which = match e.key {
            Key::Up => 0,
            Key::Down => 1,
            _ => return,
        };
        if !e.pressed {
            self.released[which] = Some(e.ticks);
        } else if self.released[which].is_some_and(|at| e.ticks.wrapping_sub(at) < BOUNCE_TICKS) {
            self.bounces += 1;
        } else {
            self.showing_only = !self.showing();
            if self.showing_only {
                self.read(camera);
                self.changed = Some(Instant::now());
            } else {
                self.step(e.key, camera);
            }
        }
    }
    /// Steps again while UP or DOWN is held, and reads the sensor while the band shows. Call it often.
    pub fn poll(&mut self, camera: &mut Camera) {
        if let Some(key) = self.repeat.poll(|_| REPEAT_MS)
            && !self.showing_only
        {
            self.step(key, camera);
        }
        if !self.showing() {
            self.log();
        } else if self.read.is_none_or(|t| t.ms_since() >= READ_MS) {
            self.read(camera);
        }
    }
    fn read(&mut self, camera: &mut Camera) {
        self.lines = camera.exposure_lines().or(self.lines);
        self.read = Some(Instant::now());
    }
    fn step(&mut self, key: Key, camera: &mut Camera) {
        let up = key == Key::Up;
        let next = match self.chosen {
            Some(n) if up => Some((n + 1).min(MS.len() - 1)),
            Some(n) => n.checked_sub(1),
            None if up => {
                self.read(camera);
                // from what the sensor is using: the first step longer than it by more than a tenth
                let lines = self.lines.map_or(LINES[5], |l| l) as u32;
                Some(LINES.iter().position(|&s| s as u32 * 10 > lines * 11).unwrap_or(LINES.len() - 1))
            }
            None => None, // the end of the scale
        };
        if next != self.chosen {
            self.chosen = next;
            camera.set_fixed_exposure(next.map(|n| LINES[n]));
            // what was read before belongs to the old choice; the new one shows until the next reading
            (self.lines, self.read) = (next.map(|n| LINES[n]).or(self.lines), Some(Instant::now()));
        }
        self.changed = Some(Instant::now());
    }
    /// The value, once it has stopped changing, not once a step: the log is a small ring.
    fn log(&mut self) {
        if self.logged == self.chosen.unwrap_or(MS.len()) {
            return;
        }
        let tenths = tenths(self.lines.unwrap_or(0));
        let (whole, tenth, bounces) = (tenths / 10, tenths % 10, self.bounces);
        match self.chosen {
            Some(n) => println!("apx: exposure: fixed {} ms chosen, the sensor says {whole}.{tenth} ms ({bounces} repeated presses ignored)", MS[n]),
            None => println!("apx: exposure: AUTO chosen, the sensor says {whole}.{tenth} ms ({bounces} repeated presses ignored)"),
        }
        self.logged = self.chosen.unwrap_or(MS.len());
    }
    /// Whether the band belongs on the screen.
    pub fn showing(&self) -> bool {
        let ms = if self.chosen.is_none() { 5000 } else { 2000 };
        self.changed.is_some_and(|t| t.ms_since() < ms)
    }
    /// The band, in the frame's top [`LABEL_ROWS`] rows: AUTO (inverted when on) and the scale between the two keys, the exposure
    /// in use marked on it and written out, and the camera's pictures a second.
    pub fn draw(&self, frame: &mut Frame, pictures_per_second: u32, paper: Idx, ink: Idx) {
        const LEFT: i32 = 58;
        const STEP: i32 = 20;
        let fill = |frame: &mut Frame, x: i32, y: i32, w: u32, h: u32, colour: Idx| {
            let _ = Rectangle::new(Point::new(x, y), Size::new(w, h)).into_styled(PrimitiveStyle::with_fill(colour)).draw(frame);
        };
        fill(frame, 0, 0, 320, LABEL_ROWS as u32, paper);
        keyicon::draw(frame, Icon::Down, IconSize::Small, Point::new(3, 4), ink);
        keyicon::draw(frame, Icon::Up, IconSize::Small, Point::new(206, 4), ink);
        let auto = self.chosen.is_none();
        if auto {
            fill(frame, 20, 5, 28, 14, ink);
        }
        let _ = Text::new("AUTO", Point::new(22, 15), MonoTextStyle::new(&FONT_6X10, if auto { paper } else { ink })).draw(frame);
        fill(frame, LEFT, 11, 7 * STEP as u32 + 1, 2, ink);
        for n in 0..MS.len() as i32 {
            fill(frame, LEFT + n * STEP, 9, 1, 6, ink);
        }
        let Some(lines) = self.lines else { return };
        // between two steps, in proportion; the ends hold what is beyond them
        let at = match LINES.iter().position(|&l| lines <= l) {
            Some(0) => 0,
            Some(n) => (n as i32 - 1) * STEP + (lines - LINES[n - 1]) as i32 * STEP / (LINES[n] - LINES[n - 1]) as i32,
            None => 7 * STEP,
        };
        fill(frame, LEFT + at - 3, 4, 7, 16, ink);
        let t = tenths(lines);
        let value = if t < 100 { alloc::format!("{}.{} ms", t / 10, t % 10) } else { alloc::format!("{} ms", (t + 5) / 10) };
        let _ = Text::new(&value, Point::new(224, 16), MonoTextStyle::new(&FONT_9X15, ink)).draw(frame);
        let _ = Text::new(&alloc::format!("{pictures_per_second}/s"), Point::new(290, 15), MonoTextStyle::new(&FONT_6X10, ink)).draw(frame);
    }
}

/// Lines of 66.6 us in tenths of a ms.
fn tenths(lines: u16) -> u32 {
    (lines as u32 * 666 + 500) / 1000
}
