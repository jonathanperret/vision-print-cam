//! The exposure cap as the user sets it on a video or webcam page: UP 10 ms longer, DOWN 10 ms shorter, from 10 to 80 ms, a
//! step a press, slowly on while held, and a band that shows it. Feature `video`.
//!
//! As long as neither key has been pressed the cap is the program's and lets itself grow in the dark
//! ([`Camera::set_longest_exposure`]); from the first press it stays as chosen ([`Camera::keep_longest_exposure`]). Keep one
//! `Exposure` for the whole run: the choice then survives a change of lens and leaving the page.
//!
//! ```ignore
//! exposure.enter(&mut camera);                              // on coming to the page
//! loop {
//!     if let Some(event) = board.keys.next_event() { exposure.event(&event, &mut camera); }
//!     exposure.poll(&mut camera);                           // UP or DOWN held
//!     if exposure.showing() {                               // for 2 s after a change
//!         exposure.draw(&mut board.frame, &camera, pictures_per_second, PAPER, INK);
//!     }                                                     // then present_latest(.., Some(&board.frame))
//! }
//! exposure.leave(&mut camera);                              // photos get the sensor's own again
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

/// The longest choice, in steps of 10 ms; the shortest is 1.
const LONGEST: u8 = 8;
/// A press this soon after the same key's release is the same press: the key ladder's value leaving its range for a moment.
const BOUNCE_TICKS: u32 = TICK_HZ / 10;
/// Between steps while a key is held.
const REPEAT_MS: u32 = 300;
const SHOWN_MS: u32 = 2000;

pub struct Exposure {
    /// The cap until a key is pressed.
    automatic: u8,
    chosen: Option<u8>,
    repeat: Repeat,
    /// The tick of the last release of UP and of DOWN.
    released: [Option<u32>; 2],
    changed: Option<Instant>,
    logged: Option<u8>,
    bounces: u32,
}

impl Exposure {
    /// `automatic`: the cap, in steps of 10 ms, until the user chooses one.
    pub fn new(automatic: u8) -> Exposure {
        Exposure { automatic, chosen: None, repeat: Repeat::new(), released: [None; 2], changed: None, logged: None, bounces: 0 }
    }
    /// The user's choice, in steps of 10 ms.
    pub fn chosen(&self) -> Option<u8> {
        self.chosen
    }
    pub fn enter(&mut self, camera: &mut Camera) {
        (self.repeat, self.released, self.changed) = (Repeat::new(), [None; 2], None);
        match self.chosen {
            Some(steps) => camera.keep_longest_exposure(steps),
            None => camera.set_longest_exposure(Some(self.automatic)),
        }
    }
    /// The sensor's own exposure again. The choice is kept.
    pub fn leave(&mut self, camera: &mut Camera) {
        self.log();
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
            self.step(e.key, camera);
        }
    }
    /// Steps again while UP or DOWN is held. Call it often.
    pub fn poll(&mut self, camera: &mut Camera) {
        if let Some(key) = self.repeat.poll(|_| REPEAT_MS) {
            self.step(key, camera);
        }
        if !self.showing() {
            self.log();
        }
    }
    fn step(&mut self, key: Key, camera: &mut Camera) {
        // From what is in the sensor: in the dark that may be more than the automatic cap.
        let now = self.chosen.unwrap_or_else(|| camera.exposure_cap());
        let steps = if key == Key::Up { (now + 1).min(LONGEST) } else { now.saturating_sub(1).max(1) };
        self.chosen = Some(steps);
        camera.keep_longest_exposure(steps);
        self.changed = Some(Instant::now());
    }
    /// The value, once it has stopped changing, not once a step: the log is a small ring.
    fn log(&mut self) {
        if let Some(steps) = self.chosen.filter(|&s| self.logged != Some(s)) {
            println!("apx: exposure: up to {} ms chosen ({} repeated presses ignored so far)", steps as u32 * 10, self.bounces);
            self.logged = Some(steps);
        }
    }
    /// Whether the band belongs on the screen.
    pub fn showing(&self) -> bool {
        self.changed.is_some_and(|t| t.ms_since() < SHOWN_MS)
    }
    /// The band, in the frame's top [`LABEL_ROWS`] rows: the value on a scale from 10 to 80 ms between the two keys, and the
    /// camera's pictures a second, which tell what the exposure in use allows.
    pub fn draw(&self, frame: &mut Frame, camera: &Camera, pictures_per_second: u32, paper: Idx, ink: Idx) {
        let steps = self.chosen.unwrap_or_else(|| camera.exposure_cap()) as i32;
        let fill = |frame: &mut Frame, x: i32, y: i32, w: u32, h: u32, colour: Idx| {
            let _ = Rectangle::new(Point::new(x, y), Size::new(w, h)).into_styled(PrimitiveStyle::with_fill(colour)).draw(frame);
        };
        fill(frame, 0, 0, 320, LABEL_ROWS as u32, paper);
        keyicon::draw(frame, Icon::Down, IconSize::Small, Point::new(3, 4), ink);
        keyicon::draw(frame, Icon::Up, IconSize::Small, Point::new(218, 4), ink);
        let small = MonoTextStyle::new(&FONT_6X10, ink);
        let _ = Text::new("10", Point::new(23, 15), small).draw(frame);
        let _ = Text::new("80", Point::new(201, 15), small).draw(frame);
        const LEFT: i32 = 44;
        const STEP: i32 = 21;
        fill(frame, LEFT, 11, 7 * STEP as u32 + 1, 2, ink);
        for n in 0..LONGEST as i32 {
            fill(frame, LEFT + n * STEP, 9, 1, 6, ink);
        }
        fill(frame, LEFT + (steps - 1) * STEP - 3, 4, 7, 16, ink);
        let _ = Text::new(&alloc::format!("{} ms", steps * 10), Point::new(238, 16), MonoTextStyle::new(&FONT_9X15, ink)).draw(frame);
        let _ = Text::new(&alloc::format!("{pictures_per_second}/s"), Point::new(292, 15), small).draw(frame);
    }
}
