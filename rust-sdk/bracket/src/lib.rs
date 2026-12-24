//! The same scene at several exposures, saved raw on the memory card: what an HDR photo is to be worked out from.
//!
//! At the start, by itself: how the picture follows a change of exposure, frame by frame; then one burst with the automatic white
//! balance and one without. Then the live picture, and
//!
//!   SHUTTER  a burst, the automatic white balance on
//!   PRINT    a burst with it off
//!   M        the other lens
//!   POWER    held three seconds: the end
//!
//! A burst is four pictures: the sensor's automatic exposure, then three fixed ones, two stops apart. The longest is two stops over
//! what the automatic exposure chose, or the sensor's 80 ms. Burst N is `/HDR/B00N_0.YUV` to `_3.YUV` (NV21, 640 x 480, no header) and
//! `/HDR/B00N.TXT` with the exposures and the brightness of every frame seen on the way.
#![no_std]
#![forbid(unsafe_op_in_unsafe_fn)]

extern crate alloc;

use alloc::{format, string::String, vec::Vec};
use apx::{
    Board, Key,
    camera::{Camera, Lens, State},
    card::{Card, CardError, Mode},
    display::{Idx, Palette, Rgb},
    println,
    time::Instant,
};
use core::fmt::Write;
use embedded_graphics::{
    mono_font::{MonoFont, MonoTextStyle, ascii::{FONT_9X15, FONT_10X20}},
    pixelcolor::Gray8,
    prelude::*,
    primitives::Rectangle,
    text::{Alignment, Text},
};

const PAPER: Idx = Idx(0);
const INK: Idx = Idx(1);
/// The sensor's longest automatic exposure, in its lines of 66.6 us: 80 ms.
const LONGEST: u16 = 1201;
const SHOTS: usize = 4;
/// A fixed exposure is written a second time 100 ms after the first: no picture is kept before that, plus a frame.
const SETTLE_MS: u32 = 200;
const GIVE_UP_MS: u32 = 1500;

fn text<D: DrawTarget>(d: &mut D, s: &str, y: i32, font: &MonoFont<'_>, color: D::Color) {
    let _ = Text::with_alignment(s, Point::new(160, y), MonoTextStyle::new(font, color), Alignment::Center).draw(d);
}

/// The mean of the brightness, in tenths, and how many in a thousand of the pixels are nearly black and nearly white.
fn measure(luma: &[u8]) -> (u32, u32, u32) {
    let (mut sum, mut count, mut dark, mut white) = (0u32, 0u32, 0u32, 0u32);
    for &l in luma.iter().step_by(37) {
        sum += l as u32;
        dark += (l < 8) as u32;
        white += (l > 247) as u32;
        count += 1;
    }
    (sum * 10 / count, dark * 1000 / count, white * 1000 / count)
}

/// The means of V and U, in tenths.
fn colour(chroma: &[u8]) -> (u32, u32) {
    let (mut v, mut u, mut count) = (0u32, 0u32, 0u32);
    for pair in chroma.as_chunks::<2>().0.iter().step_by(19) {
        v += pair[0] as u32;
        u += pair[1] as u32;
        count += 1;
    }
    (v * 10 / count, u * 10 / count)
}

struct App {
    board: Board,
    camera: Camera,
    /// The pictures of a burst, luma then chroma.
    shots: Vec<Vec<u8>>,
}

impl App {
    fn show(&mut self, title: &str, line: &str) {
        let _ = self.board.frame.clear(PAPER);
        text(&mut self.board.frame, title, 110, &FONT_10X20, INK);
        text(&mut self.board.frame, line, 140, &FONT_9X15, INK);
        self.board.display.present(&self.board.frame);
        self.board.display.wait_idle();
    }

    /// Full-size pictures for `ms`, at least one: what each measures goes into `notes`. The last is copied to `keep`.
    /// `settled`: stop as soon as two in a row are as bright as each other, after [`SETTLE_MS`].
    fn watch(&mut self, ms: u32, settled: bool, keep: Option<usize>, notes: &mut String) -> bool {
        let from = Instant::now();
        let mut before = None::<u32>;
        while from.ms_since() < ms.max(GIVE_UP_MS) {
            apx::service();
            let Some(picture) = self.camera.poll_video() else { continue };
            let at = from.ms_since();
            let (mean, dark, white) = measure(picture.luma());
            let (v, u) = colour(picture.chroma());
            let _ = write!(notes, " {at}:{}.{}/{dark}/{white}/{u}/{v}", mean / 10, mean % 10);
            let same = before.is_some_and(|b| b.abs_diff(mean) <= 5 + mean / 50);
            before = Some(mean);
            if if settled { same && at >= SETTLE_MS } else { at >= ms } {
                if let Some(shot) = keep.and_then(|n| self.shots.get_mut(n)) {
                    let (luma, chroma) = shot.split_at_mut(picture.luma().len());
                    luma.copy_from_slice(picture.luma());
                    chroma.copy_from_slice(picture.chroma());
                }
                return true;
            }
        }
        false
    }

    /// The automatic exposure in use, and the three of a burst.
    fn exposures(&mut self) -> Option<(u16, [u16; 3])> {
        let metered = (0..5).find_map(|_| self.camera.exposure_lines())?;
        let top = metered.saturating_mul(4).clamp(64, LONGEST);
        Some((metered, [top, top / 4, top / 16]))
    }

    /// How the picture follows a change of exposure: 1.2 s of frames for each step, down and up again.
    fn study(&mut self) -> String {
        let mut notes = String::from("frames: ms after the change : mean brightness / pixels in 1000 nearly black / nearly white / mean U / V, in tenths\nautomatic");
        self.watch(600, false, None, &mut notes);
        let Some((metered, [top, middle, low])) = self.exposures() else { return notes + "\nno exposure read" };
        let _ = write!(notes, "\nmetered {metered} lines");
        for lines in [metered, top, low, top, middle] {
            let _ = write!(notes, "\nfixed {lines} lines");
            self.camera.set_fixed_exposure(Some(lines));
            self.watch(1200, false, None, &mut notes);
        }
        self.camera.set_fixed_exposure(None);
        notes.push_str("\nautomatic again");
        self.watch(1200, false, None, &mut notes);
        for on in [false, true] {
            let ok = self.camera.set_automatic_white_balance(on);
            let _ = write!(notes, "\nautomatic white balance {on} ({})", if ok { "taken" } else { "refused" });
            self.watch(600, false, None, &mut notes);
        }
        notes.push('\n');
        notes
    }

    fn burst(&mut self, white_balance: bool) -> Result<String, &'static str> {
        let mut notes = format!("lens {:?}, automatic white balance {white_balance}\nautomatic", self.camera.lens());
        // the exposure and the white balance have been following the live picture; now at full size
        if !self.watch(300, false, Some(0), &mut notes) {
            return Err("no picture");
        }
        let (metered, steps) = self.exposures().ok_or("exposure not read")?;
        let _ = write!(notes, "\nmetered {metered} lines");
        let from = Instant::now();
        let mut ok = white_balance || self.camera.set_automatic_white_balance(false);
        for (n, lines) in steps.into_iter().enumerate() {
            let _ = write!(notes, "\nshot {} fixed {lines} lines, sent at {} ms", n + 1, from.ms_since());
            self.camera.set_fixed_exposure(Some(lines));
            ok &= self.watch(0, true, Some(n + 1), &mut notes);
            let _ = write!(notes, " sensor says {:?}", self.camera.exposure_lines());
        }
        let _ = writeln!(notes, "\nburst over after {} ms", from.ms_since());
        self.camera.set_fixed_exposure(None);
        if !white_balance {
            self.camera.set_automatic_white_balance(true);
        }
        if ok { Ok(notes) } else { Err("a shot is missing") }
    }

    fn save(&self, notes: &str) -> Result<String, CardError> {
        let card = Card::mount()?;
        match card.create_dir("/HDR") {
            Ok(()) | Err(CardError::Exists) => {}
            Err(e) => return Err(e),
        }
        let mut last = 0;
        for entry in card.read_dir("/HDR")? {
            let number = entry?.name.strip_prefix("B").and_then(|s| s.get(..3)).and_then(|s| s.parse::<u32>().ok());
            last = last.max(number.unwrap_or(0));
        }
        let base = format!("/HDR/B{:03}", last + 1);
        for (n, shot) in self.shots.iter().enumerate() {
            let mut file = card.open_with(&format!("{base}_{n}.YUV"), Mode::CreateNew)?;
            for part in shot.chunks(32768) {
                file.write(part)?;
                apx::service();
            }
            file.close()?;
        }
        let mut file = card.open_with(&format!("{base}.TXT"), Mode::CreateNew)?;
        file.write(notes.as_bytes())?;
        file.close()?;
        card.unmount()?;
        Ok(base)
    }

    fn burst_and_save(&mut self, white_balance: bool, before: &str) {
        let result = self.burst(white_balance);
        self.camera.pause();
        let line = match result {
            Ok(notes) => {
                println!("bracket: {notes}");
                self.show("SAVING...", "");
                match self.save(&(notes + before)) {
                    Ok(base) => format!("saved {base}"),
                    Err(e) => format!("not saved: {e:?}"),
                }
            }
            Err(e) => format!("not saved: {e}"),
        };
        println!("bracket: {line}");
        self.show("BURST", &line);
        let t = Instant::now();
        while t.ms_since() < 1000 {
            apx::service();
        }
        while self.board.keys.next_event().is_some() {}
        let _ = self.camera.resume();
    }

    /// The live picture for a while: the automatic exposure and white balance settle.
    fn live(&mut self, ms: u32) {
        let from = Instant::now();
        while from.ms_since() < ms {
            apx::service();
            if let Some(picture) = self.camera.poll() {
                self.board.display.present_live(&picture);
            }
        }
    }

    fn run(&mut self) -> ! {
        self.live(2500);
        let study = self.study();
        println!("bracket: {study}");
        self.live(1000);
        self.burst_and_save(true, &study);
        self.live(1500);
        self.burst_and_save(false, "");
        println!("bracket: ready");
        let mut power = None::<Instant>;
        loop {
            apx::service();
            if let Some(mut picture) = self.camera.poll() {
                let _ = picture.fill_solid(&Rectangle::new(Point::new(0, 220), Size::new(320, 20)), Gray8::BLACK);
                text(&mut picture, "SHUTTER, PRINT: burst   M: lens", 234, &FONT_9X15, Gray8::WHITE);
                self.board.display.present_live(&picture);
            }
            while let Some(event) = self.board.keys.next_event() {
                match event.key {
                    Key::Power => power = event.pressed.then(Instant::now),
                    Key::Shutter if event.pressed => self.burst_and_save(true, ""),
                    Key::Print if event.pressed => self.burst_and_save(false, ""),
                    Key::M if event.pressed => {
                        let _ = self.camera.start(self.camera.lens().other());
                    }
                    _ => {}
                }
            }
            if power.is_some_and(|t| t.ms_since() >= 3000) {
                apx::exit();
            }
            if let State::Failed(e) = self.camera.state() {
                self.show("NO PICTURE", &format!("{e:?}"));
                let _ = self.camera.start(self.camera.lens());
            }
        }
    }
}

#[unsafe(no_mangle)]
pub extern "C" fn main() -> i32 {
    let mut board = Board::init();
    println!("bracket: build {}", apx::BUILD_ID);
    let mut palette = Palette::black();
    palette.set(PAPER.0, Rgb::new(12, 20, 44));
    palette.set(INK.0, Rgb::new(225, 230, 240));
    board.display.set_palette(&palette);
    let mut camera = Camera::take().expect("one camera");
    let shots = (0..SHOTS).map(|_| alloc::vec![0u8; 640 * 480 * 3 / 2]).collect();
    let _ = camera.start(Lens::Front);
    App { board, camera, shots }.run()
}
