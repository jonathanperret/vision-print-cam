//! The media test program: `apx`'s JPEG, microphone and video modules, one key each.
//!
//!   BACK     decode every `/IN/*.JPG` to the screen and to the printer's page (results in `/OUT`) and play every AVI
//!   UP DOWN  show the next or previous file of `/IN`; an AVI file is played (SHUTTER pauses, BACK stops)
//!   SHUTTER  take a photo, save it as JPEG in `/OUT`
//!   PRINT    print the file shown
//!   M        record four seconds of sound, save them as `/OUT/MIC.WAV`
//!   POWER    short: film two pieces of three seconds (/VIDEO/MOV00001.AVI and 2) and play the first; three seconds: off
#![no_std]
#![no_main]
#![forbid(unsafe_op_in_unsafe_fn)]

extern crate alloc;

use alloc::{format, string::String, vec::Vec};
use apx::{
    Board, Key,
    avi::{AviError, PlayState, Player, Recorder, Settings, Status},
    camera::{Camera, Lens},
    card::{Card, CardError, Mode},
    jpeg::{DateTime, Jpeg, Picture, Rect},
    mic::Mic,
    println,
    printer::{Page, Printer},
    time::Instant,
};
use embedded_graphics::{
    mono_font::{MonoTextStyle, ascii::FONT_9X15},
    pixelcolor::Gray8,
    prelude::*,
    text::Text,
};

const DATE: DateTime = DateTime { year: 2026, month: 12, day: 24, hour: 18, minute: 30, second: 5 };

struct App {
    board: Board,
    camera: Camera,
    printer: Option<Printer>,
    page: Page,
    jpeg: Jpeg,
    picture: Picture,
    mic: Mic,
    shown: usize,
    pending_caption: String,
}

fn caption(picture: &mut Picture, line: &str) {
    picture.fill(Rect::new(0, 224, 320, 16), 0);
    let _ = Text::new(line, Point::new(4, 236), MonoTextStyle::new(&FONT_9X15, Gray8::WHITE)).draw(picture);
}

fn inputs(card: &Card) -> Result<Vec<String>, CardError> {
    let mut names = Vec::new();
    for entry in card.read_dir("/IN")? {
        let e = entry?;
        if !e.is_dir {
            names.push(e.name);
        }
    }
    names.sort_unstable();
    Ok(names)
}

fn write_file(card: &Card, path: &str, parts: &[&[u8]]) -> Result<(), CardError> {
    let mut file = card.open_with(path, Mode::Replace)?;
    for part in parts {
        file.write(part)?;
    }
    file.close()
}

impl App {
    /// Decodes one file to the screen's picture and returns what to say about it.
    fn show(&mut self, card: &Card, name: &str) -> Result<bool, CardError> {
        let mut file = card.open(&format!("/IN/{name}"))?;
        let t = Instant::now();
        let line = match self.jpeg.decode(&mut file, &mut self.picture, Rect::SCREEN) {
            Ok(i) => {
                let by = if i.hardware { "hw" } else { "sw" };
                println!("media: {name}: {}x{} orientation {} {by} {} ms", i.width, i.height, i.orientation, t.ms_since());
                format!("{name} {}x{}", i.width, i.height)
            }
            Err(e) => {
                println!("media: {name}: error: {}", e.text());
                self.picture.clear_black();
                format!("{name}: {}", e.text())
            }
        };
        let ok = !line.contains(':');
        self.pending_caption = line;
        Ok(ok)
    }

    fn decode_all(&mut self) -> Result<(), CardError> {
        let card = Card::mount()?;
        match card.create_dir("/OUT") {
            Ok(()) | Err(CardError::Exists) => {}
            Err(e) => return Err(e),
        }
        for name in inputs(&card)? {
            let stem = name.split('.').next().unwrap_or("X");
            if name.ends_with(".AVI") {
                self.play(&card, &format!("/IN/{name}"));
                continue;
            }
            if self.show(&card, &name)? {
                write_file(&card, &format!("/OUT/{stem}.NV2"), &[self.picture.luma(), self.picture.chroma()])?;
            }
            self.present();
            let mut file = card.open(&format!("/IN/{name}"))?;
            self.page.reset(1);
            let t = Instant::now();
            match self.jpeg.decode_page(&mut file, &mut self.page) {
                Ok(_) => {
                    println!("media: {name}: page {} ms", t.ms_since());
                    let mut out = card.open_with(&format!("/OUT/{stem}.PAG"), Mode::Replace)?;
                    let mut row = [0u8; 384];
                    for y in 0..self.page.lines() as i32 {
                        for (x, v) in row.iter_mut().enumerate() {
                            *v = self.page.get(x as i32, y).unwrap_or(0);
                        }
                        out.write(&row)?;
                        apx::service();
                    }
                    out.close()?;
                }
                Err(e) => println!("media: {name}: page error: {}", e.text()),
            }
        }
        card.unmount()
    }

    fn browse(&mut self, step: isize) -> Result<(), CardError> {
        let card = Card::mount()?;
        let names = inputs(&card)?;
        if !names.is_empty() {
            self.shown = (self.shown as isize + step).rem_euclid(names.len() as isize) as usize;
            let name = &names[self.shown];
            if name.ends_with(".AVI") {
                self.play(&card, &format!("/IN/{name}"));
            } else {
                self.show(&card, name)?;
                self.present();
            }
        }
        card.unmount()
    }

    fn print_shown(&mut self) -> Result<(), CardError> {
        let card = Card::mount()?;
        let names = inputs(&card)?;
        let Some(name) = names.get(self.shown) else { return card.unmount() };
        let mut file = card.open(&format!("/IN/{name}"))?;
        self.page.reset(1);
        let decoded = self.jpeg.decode_page(&mut file, &mut self.page);
        drop(file);
        card.unmount()?;
        self.camera.pause();
        match (decoded, &mut self.printer) {
            (Ok(_), Some(printer)) => println!("media: print {:?}", printer.print(&self.page)),
            (Err(e), _) => println!("media: print: {}", e.text()),
            (_, None) => println!("media: no printer"),
        }
        Ok(())
    }

    fn photo(&mut self) -> Result<(), CardError> {
        let card = Card::mount()?;
        match card.create_dir("/OUT") {
            Ok(()) | Err(CardError::Exists) => {}
            Err(e) => return Err(e),
        }
        match self.camera.take_photo() {
            Ok(photo) => {
                for quality in [90, 60, 30] {
                    let t = Instant::now();
                    match self.jpeg.encode_photo(photo.luma(), photo.chroma(), 640, 480, quality, Some(&DATE)) {
                        Ok(data) => {
                            println!("media: encoded 640x480 quality {quality}: {} bytes, {} ms", data.len(), t.ms_since());
                            let t = Instant::now();
                            write_file(&card, &format!("/OUT/PHOTO{quality}.JPG"), &[data])?;
                            println!("media: written in {} ms", t.ms_since());
                        }
                        Err(e) => println!("media: encode: {}", e.text()),
                    }
                }
            }
            Err(e) => println!("media: photo: {e:?}"),
        }
        card.unmount()
    }

    fn film(&mut self) -> Result<(), CardError> {
        let card = Card::mount()?;
        match card.create_dir("/VIDEO") {
            Ok(()) | Err(CardError::Exists) => {}
            Err(e) => return Err(e),
        }
        if let Err(e) = self.camera.resume() {
            println!("media: camera: {e:?}");
        }
        self.camera.set_longest_exposure(Some(6));
        for piece in 1..=2 {
            if piece == 2 {
                // the second one with writes that do not wait
                card.write_behind(Some(alloc::vec![0; 256 << 10].leak()))?;
            }
            match self.film_piece(&card, &format!("/VIDEO/MOV0000{piece}.AVI")) {
                Ok(Status::CardFull) => break,
                Ok(_) => {}
                Err(e) => {
                    println!("media: film: {e:?}");
                    break;
                }
            }
        }
        self.camera.set_longest_exposure(None);
        if let Some(buffer) = card.write_behind(None)? {
            // SAFETY: the vector leaked above, whose capacity was its length.
            drop(unsafe { alloc::boxed::Box::from_raw(buffer) });
        }
        self.play(&card, "/VIDEO/MOV00001.AVI");
        card.unmount()
    }

    fn film_piece(&mut self, card: &Card, path: &str) -> Result<Status, AviError> {
        let settings = Settings { width: 640, height: 480, audio_rate: Some(16_000), max_ms: Some(3000) };
        let mut rec = Recorder::create(card, path, &settings)?;
        let mut samples = alloc::vec![0i16; 1024];
        let (mut pictures, mut busy, mut behind) = (0, 0, 0);
        if let Err(e) = self.mic.start(16_000) {
            println!("media: microphone: {e:?}");
        }
        let status = loop {
            apx::service();
            let mut status = Status::Recording;
            if let Some(frame) = self.camera.poll_video() {
                let t = Instant::now();
                status = rec.video(&mut self.jpeg, frame.luma(), frame.chroma(), 60)?;
                drop(frame);
                if let Some(latest) = self.camera.latest() {
                    self.board.display.present_latest(&latest, true, None);
                }
                pictures += 1;
                busy = busy.max(t.ms_since());
                behind = behind.max(card.behind());
            }
            let n = self.mic.read(&mut samples);
            let heard = rec.audio(&samples[..n])?;
            if status != Status::Recording || heard != Status::Recording {
                break if heard == Status::CardFull { heard } else { if status == Status::Recording { heard } else { status } };
            }
        };
        self.mic.finish();
        while self.mic.available() > 0 {
            let n = self.mic.read(&mut samples);
            rec.audio(&samples[..n])?;
        }
        let done = rec.finish(Some(self.mic.rate()))?;
        println!(
            "media: {path}: {status:?}: {pictures} taken, {} frames with {} pictures, {} ms, {} bytes, longest {busy} ms, {} slow writes, at most {behind} bytes behind, {} sound blocks lost",
            done.frames,
            done.pictures,
            done.ms,
            done.bytes,
            done.slow_writes,
            self.mic.lost()
        );
        Ok(status)
    }

    fn play(&mut self, card: &Card, path: &str) {
        let mut player = match Player::open(card, path) {
            Ok(p) => p,
            Err(e) => {
                println!("media: {path}: play error: {e:?}");
                return;
            }
        };
        let i = player.info();
        println!("media: {path}: {}x{}, {} frames, {} ms, sound {:?}", i.width, i.height, i.frames, i.ms, i.audio_rate);
        player.volume(70);
        let t = Instant::now();
        let mut pictures = 0;
        loop {
            apx::service();
            match player.poll(&mut self.jpeg, &mut self.picture, Rect::SCREEN) {
                Ok(PlayState::Frame) => {
                    self.board.display.present_picture(&self.picture);
                    pictures += 1;
                }
                Ok(PlayState::Waiting | PlayState::Paused) => {}
                Ok(PlayState::Ended) => break,
                Err(e) => {
                    println!("media: {path}: play error: {e:?}");
                    break;
                }
            }
            let mut stop = false;
            while let Some(event) = self.board.keys.next_event() {
                match event.key {
                    Key::Shutter if event.pressed => {
                        player.pause(!player.paused());
                        println!("media: {} at {} ms", if player.paused() { "paused" } else { "on" }, player.ms());
                    }
                    Key::Back if event.pressed => stop = true,
                    _ => {}
                }
            }
            if stop {
                break;
            }
        }
        println!("media: played {pictures} pictures to {} ms in {} ms, {} bad", player.ms(), t.ms_since(), player.bad());
    }

    /// Four seconds from the microphone into a WAV file that says the rate it measured.
    fn record(&mut self) -> Result<(), CardError> {
        const SECONDS: usize = 4;
        let mut samples = alloc::vec![0i16; 1024];
        let mut bytes = alloc::vec![0u8; 2048];
        let card = Card::mount()?;
        match card.create_dir("/OUT") {
            Ok(()) | Err(CardError::Exists) => {}
            Err(e) => return Err(e),
        }
        let mut file = card.open_with("/OUT/MIC.WAV", Mode::Replace)?;
        file.write(&[0; 44])?;
        if let Err(e) = self.mic.start(16_000) {
            println!("media: microphone: {e:?}");
            drop(file);
            return card.unmount();
        }
        let mut total = 0;
        let mut done = false;
        while !done || self.mic.available() > 0 {
            apx::service();
            if !done && total + self.mic.available() >= SECONDS * 16_000 {
                self.mic.finish();
                done = true;
            }
            let n = self.mic.read(&mut samples);
            for (two, s) in bytes.chunks_exact_mut(2).zip(&samples[..n]) {
                two.copy_from_slice(&s.to_le_bytes());
            }
            file.write(&bytes[..2 * n])?;
            total += n;
        }
        let rate = self.mic.rate();
        println!("media: recorded {total} samples at {rate} Hz, {} blocks lost", self.mic.lost());
        let mut header = [0u8; 44];
        header[..4].copy_from_slice(b"RIFF");
        header[8..16].copy_from_slice(b"WAVEfmt ");
        header[36..40].copy_from_slice(b"data");
        for (at, v) in [(4, 36 + 2 * total as u32), (16, 16), (20, 1 | 1 << 16), (24, rate), (28, 2 * rate), (32, 2 | 16 << 16), (40, 2 * total as u32)] {
            header[at..at + 4].copy_from_slice(&v.to_le_bytes());
        }
        file.seek(0)?;
        file.write(&header)?;
        file.close()?;
        card.unmount()
    }

    fn present(&mut self) {
        let line = core::mem::take(&mut self.pending_caption);
        caption(&mut self.picture, &line);
        self.board.display.present_picture(&self.picture);
        self.board.display.wait_idle();
    }

    fn run(&mut self) -> ! {
        let mut power = None::<Instant>;
        let _ = self.camera.start(Lens::Front);
        let mut live = true;
        loop {
            apx::service();
            if live && let Some(frame) = self.camera.poll() {
                self.board.display.present_live(&frame);
            }
            while let Some(event) = self.board.keys.next_event() {
                if event.key == Key::Power {
                    if !event.pressed && power.is_some_and(|t| t.ms_since() < 1000) {
                        println!("media: film");
                        if let Err(e) = self.film() {
                            println!("media: card: {e:?}");
                        }
                        live = false;
                        println!("media: done");
                    }
                    power = event.pressed.then(Instant::now);
                    continue;
                }
                if !event.pressed {
                    continue;
                }
                println!("media: {}", event.key.name());
                let r = match event.key {
                    Key::Back => self.decode_all(),
                    Key::Up => self.browse(1),
                    Key::Down => self.browse(-1),
                    Key::Print => self.print_shown(),
                    Key::M => self.record(),
                    Key::Shutter => {
                        let r = self.photo();
                        live = self.camera.resume().is_ok();
                        r
                    }
                    _ => Ok(()),
                };
                if let Err(e) = r {
                    println!("media: card: {e:?}");
                }
                if matches!(event.key, Key::Up | Key::Down | Key::Back) {
                    live = false;
                }
                while self.board.keys.next_event().is_some() {} // keys pressed during a job do not count
                println!("media: done");
            }
            if power.is_some_and(|t| t.ms_since() >= 3000) {
                apx::power_off();
            }
        }
    }
}

#[unsafe(no_mangle)]
pub extern "C" fn main() -> ! {
    let printer = Printer::init().ok();
    let board = Board::init();
    println!("media: build {}", apx::BUILD_ID);
    let camera = Camera::take().expect("one camera");
    let page = Page::take(1).expect("one page");
    let jpeg = Jpeg::take().expect("one codec");
    let picture = Picture::take().expect("one picture");
    let mic = Mic::take().expect("one microphone");
    let mut app = App { board, camera, printer, page, jpeg, picture, mic, shown: 0, pending_caption: String::new() };
    app.run()
}
