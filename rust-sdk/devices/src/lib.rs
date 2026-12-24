//! The camera's four devices from Rust, through `apx`: the image sensors, the thermal printer, the memory card, and the flash (read only).
//!
//!   live picture on the screen
//!   SHUTTER  take a photo and save it on the card, `/PHOTOS/IMG0001.BMP` and up
//!   PRINT    take a photo and print it
//!   UP       print a page of text about the camera
//!   DOWN     move the paper on
//!   M        the other lens
//!   BACK     what the flash and the card hold; there SHUTTER makes the card a USB disk, PRINT makes the camera a webcam
//!            (BACK leaves either; any other key goes back)
//!   POWER    held three seconds: the end (back to the launcher, or off)
//!
//! There is no `unsafe` in here. The card is only written by SHUTTER, which adds a file (and the directory the first time).
#![no_std]
#![forbid(unsafe_op_in_unsafe_fn)]

#![cfg_attr(feature = "media", allow(dead_code, unused_imports))]

extern crate alloc;

#[cfg(feature = "media")]
mod media;

use alloc::{format, string::String, vec::Vec};
use apx::{
    Board, Frame, Key,
    camera::{Camera, Lens, Photo, State},
    card::{Card, CardError, Mode},
    display::{Idx, LABEL_ROWS, Palette, Rgb},
    exposure::Exposure,
    keyicon,
    flash::{self, Flash, FlashError},
    usbdisk::{DiskState, UsbDisk},
    webcam::{Webcam, WebcamState},
    mic::Mic,
    println,
    printer::{Page, PrintError, Printer},
    time::Instant,
};
use embedded_graphics::{
    mono_font::{MonoFont, MonoTextStyle, ascii::{FONT_9X15, FONT_10X20}},
    pixelcolor::Gray8,
    prelude::*,
    primitives::{PrimitiveStyle, Rectangle},
    text::{Alignment, Text},
};

const PAPER: Idx = Idx(0);
const INK: Idx = Idx(1);
const TITLE: Idx = Idx(2);
const BAD: Idx = Idx(3);
/// For the keys' icons among lines of INK: two shades from PAPER to it, at palette entries 4 and 5.
const ICON: keyicon::Shades<Idx> = [Idx(4), Idx(5), INK];

fn text<D: DrawTarget>(d: &mut D, s: &str, x: i32, y: i32, font: &MonoFont<'_>, color: D::Color) {
    let _ = Text::new(s, Point::new(x, y), MonoTextStyle::new(font, color)).draw(d);
}
fn centred<D: DrawTarget>(d: &mut D, s: &str, x: i32, y: i32, font: &MonoFont<'_>, color: D::Color) {
    let _ = Text::with_alignment(s, Point::new(x, y), MonoTextStyle::new(font, color), Alignment::Center).draw(d);
}

/// A page of the screen: a title and lines under it.
fn page(frame: &mut Frame, title: &str, color: Idx, lines: &[String]) {
    let _ = frame.clear(PAPER);
    text(frame, title, 10, 26, &FONT_10X20, color);
    for (i, line) in lines.iter().enumerate() {
        // (a key's marker in a line is drawn as its symbol)
        keyicon::text_shaded(frame, line, Point::new(10, 41 + 17 * i as i32), &FONT_9X15, ICON);
    }
}

/// The SDK's own lines about the video stream and its endpoint (`-DAPX_DCD_DIAG`), for a webcam that stopped sending.
fn usb_state() {
    unsafe extern "C" {
        fn apx_uvc_diag();
        fn apx_dcd_diag();
    }
    // SAFETY: they only read and print.
    unsafe {
        apx_uvc_diag();
        apx_dcd_diag();
    }
}

/// What the flash holds, read once at the start.
struct FlashFacts {
    jedec: u32,
    header: [u8; 16],
    crc: u32,
    ms: u32,
}

fn read_flash() -> Result<FlashFacts, FlashError> {
    let mut flash = Flash::open()?;
    let mut header = [0; 16];
    flash.read(0, &mut header)?;
    // reading past the end is refused, not wrapped round
    if flash.read(flash::SIZE - 8, &mut [0; 16]) != Err(FlashError::OutOfRange) {
        return Err(FlashError::Hardware);
    }
    let t = Instant::now();
    let mut crc = Crc32::new();
    let mut block = [0u8; 4096];
    for address in (0..flash::SIZE).step_by(block.len()) {
        flash.read(address, &mut block)?;
        crc.update(&block);
        apx::service();
    }
    Ok(FlashFacts { jedec: flash.jedec(), header, crc: crc.finish(), ms: t.ms_since() })
}

/// zlib's CRC-32, to compare with the dump: `python3 -c "import zlib; print(hex(zlib.crc32(open('dumps/stock-flash.bin','rb').read())))"`.
struct Crc32(u32);
static CRC_TABLE: [u32; 256] = {
    let mut t = [0; 256];
    let mut i = 0;
    while i < 256 {
        let mut c = i as u32;
        let mut k = 0;
        while k < 8 {
            c = if c & 1 != 0 { 0xedb8_8320 ^ (c >> 1) } else { c >> 1 };
            k += 1;
        }
        t[i] = c;
        i += 1;
    }
    t
};
impl Crc32 {
    fn new() -> Self {
        Crc32(!0)
    }
    fn update(&mut self, data: &[u8]) {
        for &b in data {
            self.0 = CRC_TABLE[((self.0 ^ b as u32) & 255) as usize] ^ (self.0 >> 8);
        }
    }
    fn finish(self) -> u32 {
        !self.0
    }
}

/// The photo as a 24-bit BMP under the next free number. Mounts the card for this only, so that it can be taken out at any other time.
fn save(photo: &Photo<'_>) -> Result<String, CardError> {
    let card = Card::mount()?;
    match card.create_dir("/PHOTOS") {
        Ok(()) | Err(CardError::Exists) => {}
        Err(e) => return Err(e),
    }
    let mut last = 0;
    for entry in card.read_dir("/PHOTOS")? {
        let number = entry?.name.strip_prefix("IMG").and_then(|s| s.strip_suffix(".BMP")).and_then(|s| s.parse::<u32>().ok());
        last = last.max(number.unwrap_or(0));
    }
    let path = format!("/PHOTOS/IMG{:04}.BMP", last + 1);
    let mut file = card.open_with(&path, Mode::CreateNew)?;
    match write_bmp(&mut file, photo) {
        Ok(()) => file.close()?,
        Err(e) => {
            drop(file);
            let _ = card.remove(&path); // no half photo left behind
            return Err(e);
        }
    }
    card.unmount()?;
    Ok(path)
}

fn write_bmp(file: &mut apx::card::File<'_>, photo: &Photo<'_>) -> Result<(), CardError> {
    use apx::camera::{PHOTO_HEIGHT as H, PHOTO_WIDTH as W};
    let mut header = [0u8; 54];
    header[..2].copy_from_slice(b"BM");
    for (at, value) in [(2, 54 + 3 * W * H), (10, 54), (14, 40), (18, W), (22, H), (26, 1 | 24 << 16), (34, 3 * W * H)] {
        header[at..at + 4].copy_from_slice(&(value as u32).to_le_bytes());
    }
    file.write(&header)?;
    let mut row = [[0u8; 3]; W];
    for y in (0..H).rev() {
        photo.row_rgb(y, &mut row);
        for p in &mut row {
            p.swap(0, 2); // BMP wants blue first
        }
        file.write(row.as_flattened())?;
        apx::service();
    }
    Ok(())
}

fn card_lines() -> Vec<String> {
    let mut lines = Vec::new();
    let r = (|| {
        let card = Card::mount()?;
        lines.push(format!("Card: {} MB, {} line", card.bytes() >> 20, card.bus_width()));
        for entry in card.read_dir("/")? {
            let e = entry?;
            println!("devices: card /{} {} {}", e.name, e.size, if e.is_dir { "dir" } else { "file" });
            if lines.len() < 7 {
                lines.push(if e.is_dir { format!(" {:.20}/", e.name) } else { format!(" {:.20} {}", e.name, e.size) });
            }
        }
        // a file read back whole, if it is there
        match card.read("/HELLO.TXT") {
            Ok(data) => {
                let mut crc = Crc32::new();
                crc.update(&data);
                println!("devices: /HELLO.TXT {} bytes, crc {:08x}", data.len(), crc.finish());
            }
            Err(CardError::NotFound) => {}
            Err(e) => return Err(e),
        }
        card.unmount()
    })();
    if let Err(e) = r {
        println!("devices: card: {e:?}");
        lines.push(format!("Card: {}", card_error(e)));
    }
    lines
}

fn card_error(e: CardError) -> &'static str {
    match e {
        CardError::NoCard => "none",
        CardError::NoFilesystem => "not formatted",
        CardError::Full => "full",
        CardError::WriteProtected => "write-protected",
        _ => "error",
    }
}

fn print_error(e: PrintError) -> &'static str {
    match e {
        PrintError::NoPaper => "NO PAPER",
        PrintError::TooHot => "HEAD TOO HOT",
        PrintError::Pins(_) => "PRINTER NOT READY",
        _ => "PRINT ERROR",
    }
}

/// The page UP prints: what a program can draw with embedded-graphics, on 384 dots.
fn compose(paper: &mut Page, facts: &Result<FlashFacts, FlashError>) {
    let (black, grey) = (Gray8::BLACK, Gray8::new(150));
    paper.reset(220);
    let _ = Rectangle::new(Point::new(2, 2), Size::new(380, 216)).into_styled(PrimitiveStyle::with_stroke(black, 3)).draw(paper);
    centred(paper, "VISION PRINT CAMERA", 192, 34, &FONT_10X20, black);
    centred(paper, "printed from Rust", 192, 56, &FONT_9X15, black);
    let _ = Rectangle::new(Point::new(20, 70), Size::new(344, 6)).into_styled(PrimitiveStyle::with_fill(grey)).draw(paper);
    match facts {
        Ok(f) => {
            text(paper, &format!("Flash JEDEC {:06x}", f.jedec), 20, 100, &FONT_9X15, black);
            text(paper, &format!("Flash CRC   {:08x}", f.crc), 20, 120, &FONT_9X15, black);
        }
        Err(e) => text(paper, &format!("Flash: {e:?}"), 20, 100, &FONT_9X15, black),
    }
    for i in 0..16 {
        // the sixteen greys, black at the left
        let r = Rectangle::new(Point::new(20 + 21 * i, 140), Size::new(21, 56));
        let _ = r.into_styled(PrimitiveStyle::with_fill(Gray8::new((i * 17) as u8))).draw(paper);
    }
}

struct App {
    board: Board,
    camera: Camera,
    printer: Result<Printer, PrintError>,
    paper: Page,
    facts: Result<FlashFacts, FlashError>,
    mic: Mic,
    /// The webcam's memory.
    work: Option<&'static mut [u8]>,
    /// The webcam's exposure, kept for the run.
    exposure: Exposure,
}

impl App {
    fn show(&mut self, title: &str, color: Idx, lines: &[String]) {
        page(&mut self.board.frame, title, color, lines);
        self.board.display.present(&self.board.frame);
        self.board.display.wait_idle();
    }
    /// Leaves a message up for a while, or until a key, which it returns.
    fn pause(&mut self, ms: u32) -> Option<Key> {
        while self.board.keys.next_event().is_some() {}
        let t = Instant::now();
        while t.ms_since() < ms {
            apx::service();
            if let Some(event) = self.board.keys.next_event().filter(|e| e.pressed) {
                return Some(event.key);
            }
        }
        None
    }
    fn pressed(&mut self) -> Option<Key> {
        self.board.keys.next_event().filter(|e| e.pressed).map(|e| e.key)
    }

    /// The card as a USB disk, until the computer ejects it or goes, or BACK.
    fn disk(&mut self) {
        let mut disk = match Card::mount().and_then(UsbDisk::start) {
            Ok(disk) => disk,
            Err(e) => {
                println!("devices: no disk: {e:?}");
                self.show("NO USB DISK", BAD, &[format!("Card: {}", card_error(e))]);
                self.pause(2000);
                return;
            }
        };
        let mut shown = None;
        let state = loop {
            let state = disk.poll();
            if shown != Some(state) {
                shown = Some(state);
                println!("devices: disk {state:?}");
                self.show("USB DISK", TITLE, &[format!("{state:?}"), String::from("Eject it on the computer"), String::from("↩ leave")]);
            }
            if matches!(state, DiskState::Ejected | DiskState::Unplugged) || self.pressed() == Some(Key::Back) {
                break state;
            }
        };
        let (read, written, errors) = disk.counts();
        let after = disk.stop().map(|card| card.exists("/HELLO.TXT"));
        println!("devices: disk over ({state:?}): {read} read, {written} written, {errors} errors; card again: {after:?}");
    }

    /// A webcam until the computer goes, or BACK; M changes the lens.
    fn webcam(&mut self) {
        if self.camera.resume().is_err() {
            return;
        }
        let mut webcam = match self.work.take().map(Webcam::start) {
            Some(Ok(webcam)) => webcam,
            Some(Err(work)) => return self.work = Some(work),
            None => return,
        };
        let mut shown = None;
        let mut samples = [0i16; 256];
        webcam.set_stall_report(usb_state);
        // A value just changed, over the picture; the camera's pictures a second tell what the exposure in use allows.
        let (mut label, mut labelled) = (String::new(), None::<Instant>);
        let (mut counted, mut rate) = ((Instant::now(), 0), 0);
        // UP and DOWN set the longest exposure.
        self.exposure.enter(&mut self.camera);
        let (mut screen, mut frames, mut arrived, mut report) = (0, 0, None::<Instant>, (Instant::now(), 0, 0));
        let mut quiet = false;
        if let Err(e) = self.mic.start(32_000) {
            println!("devices: no microphone: {e:?}");
        }
        let state = loop {
            apx::service();
            let state = webcam.poll(&mut self.camera, &mut |luma, chroma, w, h, out| apx::jpeg::encode_into(luma, chroma, w, h, 70, out).ok());
            if shown != Some(state) {
                shown = Some(state);
                println!("devices: webcam {state:?} {:?}", webcam.size());
                if state != WebcamState::Streaming {
                    self.show("WEBCAM", TITLE, &[format!("{state:?}"), String::from("Ⓜ lens   ▽ △ exposure"), String::from("↩ leave")]);
                }
            }
            if webcam.frames() != frames {
                (frames, arrived) = (webcam.frames(), Some(Instant::now()));
            }
            // the live picture, after the computer's; a red dot while pictures arrive there
            if let Some(picture) = self.camera.latest() {
                if counted.0.ms_since() >= 1000 {
                    if counted.1 != 0 {
                        rate = (picture.number - counted.1) * 1000 / counted.0.ms_since();
                    }
                    counted = (Instant::now(), picture.number);
                }
                let mut labelling = labelled.is_some_and(|t| t.ms_since() < 2000);
                if labelling {
                    let _ = self.board.frame.fill_solid(&Rectangle::new(Point::zero(), Size::new(320, LABEL_ROWS as u32)), PAPER);
                    text(&mut self.board.frame, &label, 8, 17, &FONT_9X15, INK);
                } else if self.exposure.showing() {
                    self.exposure.draw(&mut self.board.frame, rate, PAPER, INK);
                    labelling = true;
                }
                if picture.number != screen
                    && self.board.display.present_latest(&picture, arrived.is_some_and(|t| t.ms_since() < 1000), labelling.then_some(&self.board.frame))
                {
                    screen = picture.number;
                    report.2 += 1;
                }
            }
            if report.0.ms_since() >= 5000 {
                let ms = report.0.ms_since();
                // one report with no frame, not one every 5 s: the log is a small ring
                if !quiet || frames != report.1 {
                    println!(
                        "devices: webcam: {} frames sent and {} shown in {ms} ms, exposure cap {}",
                        frames - report.1,
                        report.2,
                        self.camera.exposure_cap()
                    );
                }
                quiet = frames == report.1;
                report = (Instant::now(), frames, 0);
            }
            loop {
                let n = self.mic.read(&mut samples);
                if n == 0 {
                    break;
                }
                if webcam.listening() {
                    webcam.audio(&samples[..n]);
                }
            }
            let event = self.board.keys.next_event();
            if let Some(event) = event {
                self.exposure.event(&event, &mut self.camera);
            }
            self.exposure.poll(&mut self.camera);
            match event.filter(|e| e.pressed).map(|e| e.key) {
                Some(Key::Back) => break state,
                Some(Key::M) => {
                    let started = self.camera.start(self.camera.lens().other());
                    println!("devices: webcam: lens {:?}, {started:?}", self.camera.lens());
                    label = String::from(if self.camera.lens() == Lens::Front { "front lens" } else { "selfie lens" });
                    (labelled, counted) = (Some(Instant::now()), (Instant::now(), self.camera.latest().map_or(counted.1, |p| p.number)));
                }
                _ => {}
            }
            if state == WebcamState::Unplugged || matches!(self.camera.state(), State::Failed(_)) {
                break state;
            }
        };
        self.mic.stop();
        println!("devices: webcam over ({state:?}): {} frames", webcam.frames());
        self.exposure.leave(&mut self.camera);
        self.work = Some(webcam.stop());
    }
    fn live(&mut self) {
        while self.board.keys.next_event().is_some() {} // keys pressed during a job do not count
        if let Err(e) = self.camera.resume() {
            println!("devices: no live picture: {e:?}");
        }
    }

    fn save_photo(&mut self) {
        self.show("SAVING...", TITLE, &[]);
        let t = Instant::now();
        let result = match self.camera.take_photo() {
            Ok(photo) => save(&photo).map_err(card_error),
            Err(e) => {
                println!("devices: photo: {e:?}");
                Err("no picture")
            }
        };
        match result {
            Ok(path) => {
                println!("devices: saved {path} in {} ms", t.ms_since());
                self.show("SAVED", TITLE, &[path]);
            }
            Err(e) => {
                println!("devices: not saved: {e}");
                self.show("NOT SAVED", BAD, &[format!("Card: {e}")]);
            }
        }
        self.pause(1500);
        self.live();
    }

    fn print_photo(&mut self) {
        self.show("DEVELOPING...", TITLE, &[]);
        match self.camera.take_photo() {
            Ok(photo) => self.paper.photo(&photo),
            Err(e) => {
                println!("devices: photo: {e:?}");
                self.show("NO PICTURE", BAD, &[]);
                self.pause(1500);
                return self.live();
            }
        }
        self.print();
    }

    fn print_page(&mut self) {
        // The live picture is running: the printer refuses, and says why.
        compose(&mut self.paper, &self.facts);
        if let Ok(printer) = &mut self.printer {
            let refused = printer.print(&self.paper);
            println!("devices: printing over the live picture: {refused:?}");
        }
        self.camera.pause();
        self.print();
    }

    /// Prints the page as it stands.
    fn print(&mut self) {
        self.show("PRINTING...", TITLE, &[String::from("Tear off when it stops")]);
        let result = match &mut self.printer {
            Ok(printer) => {
                println!("devices: page of {} lines, {}% heated", self.paper.lines(), self.paper.heat_percent());
                printer.print(&self.paper)
            }
            Err(e) => Err(*e),
        };
        self.print_result(result);
    }
    fn feed(&mut self) {
        self.camera.pause();
        let result = match &mut self.printer {
            Ok(printer) => printer.feed(80),
            Err(e) => Err(*e),
        };
        self.print_result(result);
    }
    fn print_result(&mut self, result: Result<apx::printer::Report, PrintError>) {
        println!("devices: job {result:?}");
        if let Err(e) = result {
            if let Ok(printer) = &self.printer {
                println!("devices: job did {:?}", printer.last_report());
            }
            self.show(print_error(e), BAD, &[]);
            self.pause(2000);
        }
        self.live();
    }

    fn info(&mut self) {
        self.camera.pause();
        let mut lines = Vec::new();
        match &self.facts {
            Ok(f) => {
                lines.push(format!("Flash: {} KB, JEDEC {:06x}", flash::SIZE >> 10, f.jedec));
                lines.push(format!(" header \"{}\"", f.header[4..8].escape_ascii()));
                lines.push(format!(" crc {:08x}", f.crc));
            }
            Err(e) => lines.push(format!("Flash: {e:?}")),
        }
        lines.extend(card_lines());
        lines.push(String::from("📷 USB disk   ⎙ webcam"));
        self.show("FLASH AND CARD", TITLE, &lines);
        match self.pause(60_000) {
            Some(Key::Shutter) => self.disk(),
            Some(Key::Print) => {
                self.live();
                self.webcam();
            }
            _ => {}
        }
        self.live();
    }

    fn run(&mut self) -> ! {
        let mut power = None::<Instant>;
        loop {
            apx::service();
            let ready = self.printer.is_ok();
            if let Some(mut picture) = self.camera.poll() {
                let _ = picture.fill_solid(&Rectangle::new(Point::new(0, 220), Size::new(320, 20)), Gray8::BLACK);
                let hint = if ready { "📷 save   ⎙ print" } else { "📷 save  (no printer)" };
                let grays = [Gray8::new(85), Gray8::new(170), Gray8::WHITE];
                keyicon::text_center_shaded(&mut picture, hint, 160, 234 - FONT_9X15.baseline as i32, &FONT_9X15, grays);
                self.board.display.present_live(&picture);
            }
            while let Some(event) = self.board.keys.next_event() {
                if event.key == Key::Power {
                    power = event.pressed.then(Instant::now);
                } else if event.pressed {
                    println!("devices: {}", event.key.name());
                    if let State::Failed(_) | State::Off = self.camera.state() {
                        let _ = self.camera.start(self.camera.lens());
                    }
                    match event.key {
                        Key::Shutter => self.save_photo(),
                        Key::Print => self.print_photo(),
                        Key::Up => self.print_page(),
                        Key::Down => self.feed(),
                        Key::Back => self.info(),
                        _ => {
                            let _ = self.camera.start(self.camera.lens().other());
                        }
                    }
                }
            }
            if power.is_some_and(|t| t.ms_since() >= 3000) {
                apx::exit();
            }
            if let State::Failed(e) = self.camera.state() {
                self.show("NO LIVE PICTURE", BAD, &[format!("{e:?}"), String::from("Any key: try again")]);
                self.pause(2000);
            }
        }
    }
}

#[cfg(feature = "media")]
#[unsafe(no_mangle)]
pub extern "C" fn main() -> i32 {
    media::main()
}

#[cfg(not(feature = "media"))]
#[unsafe(no_mangle)]
pub extern "C" fn main() -> i32 {
    // The printer first: it drives the head's strobe low, which the stock firmware leaves high.
    let printer = Printer::init();
    let mut board = Board::init();
    println!("devices: build {}", apx::BUILD_ID);
    let mut palette = Palette::black();
    palette.set(PAPER.0, Rgb::new(12, 20, 44));
    palette.set(INK.0, Rgb::new(225, 230, 240));
    palette.set(TITLE.0, Rgb::new(255, 205, 80));
    palette.set(BAD.0, Rgb::new(255, 110, 90));
    keyicon::palette_shades(&mut palette, ICON[0].0, PAPER.0, INK.0);
    board.display.set_palette(&palette);
    println!("devices: printer {:?}", printer.as_ref().map(|_| "ready"));

    let facts = read_flash();
    match &facts {
        Ok(f) => println!("devices: flash {:06x} \"{}\" crc {:08x} read in {} ms", f.jedec, f.header.escape_ascii(), f.crc, f.ms),
        Err(e) => println!("devices: flash: {e:?}"),
    }
    let camera = Camera::take().expect("one camera");
    let paper = Page::take(1).expect("one page");
    let mut app = App { board, camera, printer, paper, facts, work: apx::webcam::own_buffer(), exposure: Exposure::new(5), mic: Mic::take().expect("one microphone") };
    app.show("STARTING...", TITLE, &[]);
    let _ = app.camera.start(Lens::Front);
    app.run()
}

