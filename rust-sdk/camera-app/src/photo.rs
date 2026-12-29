//! The Photo page: the live picture of one of the two lenses with a status bar on it, and the shutter.
use crate::font::{SMALL, TEXT};
use crate::iris::Iris;
use crate::newyear::{self, Countdown, Hung};
use crate::settings::Settings;
use crate::store::{Refused, Store};
use crate::torch::Torch;
use crate::zoom::Marks;
use crate::ui::{self, Canvas, Icon, Live, Planes, Style};
use apx::keyicon::{Icon as KeyIcon, IconSize};
use alloc::{format, string::String};
use core::ops::Range;
use apx::{
    Board, Display, Key,
    jpeg::Picture,
    battery::{self, Battery},
    display::LABEL_ROWS,
    camera::{Camera, WIDTH, Lens, PHOTO_HEIGHT, PHOTO_WIDTH, Photo, State, ZOOM_MAX},
    card::CardError,
    clock, println,
    printer::{self, Page, PrintError, Printer},
    sound::{self, Tone, Wave},
    time::Instant,
};

/// The lines at the top of a print's screen with its words; a multiple of 32 ([`apx::Display::uncover`]).
const STRIP: usize = 32;
/// The rows of the status bar.
pub const BAR: usize = 22;
/// The longest wait for a new lens's first picture; the page goes on asking for one after it.
const FIRST_MS: u32 = 800;
const SHUTTER: Tone = Tone::new(Wave::Noise, 5000, 70).volume(200);

pub struct Photography {
    camera: Camera,
    printer: Option<Printer>,
    page: Page,
    pub lens: Lens,
    /// Presses of SHUTTER still to answer, a picture each.
    pub shoot: u8,
    /// Live pictures still to show the flash of a shot.
    flash: u8,
    /// When the last live picture was shown; around a shot, since when it is watched and the longest wait for one.
    shown: Instant,
    watched: Option<(Instant, u32)>,
    marks: Marks,
    /// UP or DOWN is down.
    pub zooming: bool,
    /// Since when the picture of how to take the paper shows.
    torn: Option<Instant>,
    /// A message over the picture, and since when.
    message: Option<(String, Style, Instant)>,
    /// A print has failed: the log is to be written soon.
    pub trouble: bool,
    pub torch: Torch,
    countdown: Countdown,
    /// The New Year theme's frame, while the theme is on.
    hung: Option<Hung>,
}

/// Shows a page with one line in the middle.
pub fn notice(board: &mut Board, text: &str) {
    ui::clear(&mut board.frame, 0, 0, 320, 240, Style::Text);
    ui::centred(&mut board.frame, &crate::font::BIG, text, 160, 106, Style::Text);
    board.display.present(&board.frame);
}

impl Photography {
    pub fn new() -> Photography {
        // Printer::init drives the head's strobe low: before anything else touches the shared pins
        let printer = match Printer::init() {
            Ok(p) => Some(p),
            Err(e) => {
                println!("camera: printer: {e:?}");
                None
            }
        };
        Photography {
            camera: Camera::take().unwrap(),
            printer,
            page: Page::take(1).unwrap(),
            lens: Lens::Front,
            shoot: 0,
            message: None,
            flash: 0,
            shown: Instant::now(),
            watched: None,
            marks: Marks::new(),
            zooming: false,
            torn: None,
            trouble: false,
            torch: Torch::new(),
            countdown: Countdown::default(),
            hung: None,
        }
    }

    fn say(&mut self, text: &str, style: Style) {
        println!("camera: message: {text}");
        self.message = Some((String::from(text), style, Instant::now()));
    }

    /// The live picture, from off or from a pause.
    pub fn open(&mut self, board: &mut Board, s: &Settings, card: bool) {
        self.open_with(board, s, card, false, None);
        if s.new_year && clock::now().is_none() {
            let t = s.lang.text();
            self.say(&format!("{}: {}", t.clock, t.not_set), Style::Bad);
        }
    }
    /// The New Year theme's countdown, on the Photo page: whether midnight is so near, or so fresh, that the camera is to stay on.
    pub fn watch_midnight(&mut self, s: &Settings) -> bool {
        s.new_year && self.countdown.watch()
    }
    /// The same for a page that shows the pictures whole, without the zoom, and has its bar at the bottom.
    pub fn open_whole(&mut self, board: &mut Board, s: &Settings) {
        ui::clear(&mut board.frame, 0, 0, 320, LABEL_ROWS as i32, Style::Text);
        self.open_with(board, s, false, true, None);
    }
    /// `over`: the blades that close over the other lens's picture; else they are shut from the start.
    fn open_with(&mut self, board: &mut Board, s: &Settings, card: bool, whole: bool, over: Option<Iris>) {
        (self.shoot, self.flash, self.watched, self.torn) = (0, 0, None, None);
        if self.camera.state() == State::Paused && self.camera.lens() == self.lens && self.camera.resume().is_ok() {
            return;
        }
        let from = Instant::now();
        let (lens, lit) = (self.lens, self.torch.lit);
        let hung = &mut self.hung;
        let Board { display, frame, .. } = board;
        let label = whole.then_some(&*frame);
        let mut iris = over.unwrap_or_else(|| {
            Iris::shut(display, label, |luma, chroma| {
                if !whole {
                    overlay(&mut Planes(luma, chroma), None, s, card, lens, lit, None);
                }
            })
        });
        if let Err(e) = self.camera.start_and(lens, &mut || iris.close(display)) {
            println!("camera: camera: {e:?}");
            return notice(board, s.lang.text().camera_error);
        }
        let started = from.ms_since();
        let mut poll = |camera: &mut Camera| {
            if whole {
                return camera.poll_video().is_some();
            }
            let Some(mut picture) = camera.poll_zoomed() else { return false };
            hang(hung, s);
            let (luma, chroma) = picture.planes_mut();
            overlay(&mut Planes(luma, chroma), hung.as_ref(), s, card, lens, lit, None);
            true
        };
        // Open on the first picture: in a dim room it is nearly black, and brightens in sight.
        let waiting = Instant::now();
        while waiting.ms_since() < FIRST_MS && !matches!(self.camera.state(), State::Failed(_)) {
            apx::service();
            iris.close(display);
            // shut first: the first call sets the capture up for the large pictures, and the blades would stop on their way
            if iris.shut && poll(&mut self.camera) {
                break;
            }
        }
        let (shown, count, gap, longest) = (from.ms_since(), iris.count, iris.gap, iris.longest);
        let opened = iris.open(display, &mut self.camera, label, &mut poll);
        println!("camera: lens {lens:?}: started in {started} ms, shown after {shown}; blades: {count} pictures to close, {gap} ms apart at most, {longest} each; {opened} to open");
    }
    /// The sensor for a page that does not show its pictures.
    pub fn open_unseen(&mut self) {
        let camera = &mut self.camera;
        if camera.state() == State::Paused && camera.lens() == self.lens && camera.resume().is_ok() {
            return;
        }
        if let Err(e) = camera.start(self.lens) {
            println!("camera: camera: {e:?}");
        }
    }
    pub fn close(&mut self) {
        self.hung = None; // a film needs the memory in one piece
        self.shoot = 0;
        self.message = None;
        self.torch.off();
        self.camera.pause();
    }
    /// `whole`: for a page of [`open_whole`](Self::open_whole).
    pub fn other_lens(&mut self, board: &mut Board, s: &Settings, card: bool, whole: bool) {
        let iris = Iris::over_picture(&mut board.display, &self.camera, whole.then_some(&board.frame));
        self.camera.pause();
        self.lens = self.lens.other();
        self.open_with(board, s, card, whole, iris);
    }
    /// UP and DOWN: the digital zoom, 1.0 to 4.0 in tenths.
    pub fn zoom(&mut self, up: bool) {
        let now = self.camera.zoom();
        self.marks.changed(now);
        self.camera.set_zoom(if up { now + 1 } else { now.saturating_sub(1) }.clamp(10, ZOOM_MAX));
        println!("camera: zoom {}.{}", self.camera.zoom() / 10, self.camera.zoom() % 10);
    }
    pub fn toggled_print(&mut self, s: &Settings) {
        let t = s.lang.text();
        self.say(if s.print { t.print_on } else { t.print_off }, Style::Good);
    }

    pub fn toggled_hdr(&mut self, s: &Settings) {
        let t = s.lang.text();
        self.say(if s.hdr { t.hdr_on } else { t.hdr_off }, Style::Good);
    }

    /// Shows the next picture, if one has come, and takes the photo asked for.
    pub fn run(&mut self, board: &mut Board, s: &Settings, store: &mut Store) {
        if matches!(self.camera.state(), State::Failed(_)) {
            return;
        }
        let zoom = self.camera.zoom();
        let Some(mut picture) = self.camera.poll_zoomed() else { return };
        hang(&mut self.hung, s);
        if self.message.as_ref().is_some_and(|m| m.2.ms_since() > 2500) {
            self.message = None;
        }
        // an HDR photo needs the queue's memory: it waits for the photos before it to be written
        let ready = self.shoot > 0 && !(s.hdr && store.saving());
        let message = if ready && s.hdr { Some((s.lang.text().hold_still, Style::Good)) } else { self.message.as_ref().map(|m| (m.0.as_str(), m.1)) };

        let (luma, chroma) = picture.planes_mut();
        overlay(&mut Planes(luma, chroma), self.hung.as_ref(), s, store.present(), self.lens, self.torch.lit, message);
        // how many are still to be written
        if store.saving() {
            let d = &mut Live(&mut picture);
            ui::icon(d, Icon::Save, 182, 4, 1, Style::Title);
            let count = format!("{}", store.pending());
            ui::text(d, &SMALL, &count, 179 - ui::width(&SMALL, &count), 4, Style::Title);
        }
        if s.new_year {
            let (luma, chroma) = picture.planes_mut();
            self.countdown.draw(&mut Planes(luma, chroma), s);
        }
        self.marks.show(&mut Live(&mut picture), zoom, self.zooming);
        if self.torn.is_some_and(|t| t.ms_since() < 3000) {
            let (luma, chroma) = picture.planes_mut();
            tear_off(&mut Planes(luma, chroma));
        }
        // a white frame for a moment says that the photo is taken
        if self.flash > 0 {
            self.flash -= 1;
            let d = &mut Live(&mut picture);
            for (x, y, w, h) in [(0, 0, 320, 8), (0, 232, 320, 8), (0, 8, 8, 224), (312, 8, 8, 224)] {
                d.rect(x, y, w, h, Style::Text);
            }
        }
        board.display.present_live(&picture);
        drop(picture);
        let gap = self.shown.ms_since();
        self.shown = Instant::now();
        if let Some((since, longest)) = &mut self.watched {
            *longest = gap.max(*longest);
            if since.ms_since() > 2000 {
                println!("camera: around the shot, longest wait between two live pictures: {longest} ms");
                self.watched = None;
            }
        }
        if ready {
            self.shoot -= 1;
            self.take(board, s, store);
        }
    }

    /// The one camera, for the Video page.
    pub fn camera(&mut self) -> &mut Camera {
        &mut self.camera
    }
    /// The same with the torch, whose key works while filming.
    pub fn camera_and_torch(&mut self) -> (&mut Camera, &mut Torch) {
        (&mut self.camera, &mut self.torch)
    }
    /// The printer's page, for a caller that fills it before [`Photography::print_picture`].
    pub fn page(&mut self) -> &mut Page {
        &mut self.page
    }
    /// After a print: the picture of the paper being torn off shows for a while.
    pub fn printed(&mut self) {
        self.torn = Some(Instant::now());
    }
    pub fn tearing(&self) -> bool {
        self.torn.is_some_and(|t| t.ms_since() < 3000)
    }

    /// Prints the page with `picture` on the screen. The words of a failure, if any.
    pub fn print_picture(&mut self, board: &mut Board, s: &Settings, picture: &mut Picture) -> Option<String> {
        let (luma, chroma) = picture.planes_mut_both();
        for v in &mut luma[..STRIP * 320] {
            *v /= 5;
        }
        strip(&mut Planes(luma, chroma));
        let picture = &*picture;
        let failure = print_page(&mut self.printer, &mut self.page, board, s, |display, from, to, rows, dim| {
            display.uncover_picture(picture, from, to, rows, dim);
        });
        self.trouble |= failure.is_some();
        failure
    }

    /// Prints a page that `fill` draws, the screen left as it is. A failure is returned in words.
    pub fn print_ticket(&mut self, board: &mut Board, s: &Settings, fill: impl FnOnce(&mut Page)) -> Option<String> {
        fill(&mut self.page);
        let failure = print_page(&mut self.printer, &mut self.page, board, s, |_, _, _, _, _| {});
        self.trouble |= failure.is_some();
        failure
    }

    /// The next pieces of the photos being saved, on any page: as many as a few milliseconds hold.
    pub fn save(&mut self, s: &Settings, store: &mut Store) {
        if !store.saving() {
            return;
        }
        let from = Instant::now();
        let mut done = store.step();
        while done.is_none() && from.ms_since() < 20 {
            apx::service();
            done = store.step();
        }
        if let Some(Err((e, lost))) = done {
            let t = s.lang.text();
            self.say(&format!("{} - {lost} {}", card_trouble(t, e), t.lost), Style::Bad);
        }
    }
    /// Writes all the photos still to be written: before anything else takes the card, the camera or the power.
    pub fn finish(&mut self, s: &Settings, store: &mut Store) {
        while store.saving() {
            apx::service();
            apx::livedisk::serve(apx::livedisk::TURN, true, false);
            self.save(s, store);
        }
    }

    fn take(&mut self, board: &mut Board, s: &Settings, store: &mut Store) {
        let t = s.lang.text();
        self.watched = Some((Instant::now(), 0));
        let from = Instant::now();
        let taken = if s.hdr {
            // the live picture stands still from here on, with the words to hold the camera still
            self.watched = None;
            self.hung = None; // the merge needs the memory in one piece
            let camera = &mut self.camera;
            let taken = store.without_queue(|| camera.take_hdr(&mut || {
                sound::play(0, SHUTTER);
                notice(board, t.wait);
            }));
            match taken {
                Ok((photo, report)) => {
                    println!("camera: hdr: shots in {} ms, merged in {} ms, exposure {}", report.shots_ms, report.merge_ms, report.used);
                    Some(photo)
                }
                Err(e) => {
                    println!("camera: hdr: {e:?}");
                    None
                }
            }
        } else {
            self.camera.shoot()
        };
        let Some(mut photo) = taken else {
            println!("camera: no photo");
            let _ = self.camera.resume();
            return self.say(t.camera_error, Style::Bad);
        };
        if s.new_year {
            let (luma, chroma) = photo.planes_mut();
            newyear::frame(&mut ui::Large(luma, chroma), 2);
            apx::service();
        }
        if s.stamp {
            stamp(&mut photo, s.new_year);
        }
        if s.print {
            self.page.photo(&photo);
            if s.new_year {
                apx::service();
                newyear::footer(&mut self.page, s, clock::now());
            }
        }
        let mut failure: Option<String> = None;
        match store.start_photo(&photo) {
            Ok(()) => {
                if !s.hdr {
                    sound::play(0, SHUTTER);
                }
                println!("camera: photo ready to be written after {} ms", from.ms_since());
            }
            Err(Refused::Full) => {
                println!("camera: no room for another photo yet");
                sound::play(0, Tone::new(Wave::Square, 220, 120).volume(150));
                self.shoot = 0;
                return self.say(t.wait, Style::Bad);
            }
            Err(Refused::Failed(e)) => {
                println!("camera: photo not saved: {e:?}");
                failure = Some(card_trouble(t, e).into());
            }
        }
        if s.print {
            // the file first: nothing is written while the head heats
            self.finish(s, store);
            // nothing else moves while the head heats
            self.camera.pause();
            self.watched = None;
            if let Some(mut photo) = self.camera.last_photo() {
                let (luma, chroma) = photo.planes_mut();
                for v in &mut luma[..2 * STRIP * PHOTO_WIDTH] {
                    *v /= 5;
                }
                strip(&mut ui::Doubled(ui::Stamp(luma, chroma)));
                let result = print_page(&mut self.printer, &mut self.page, board, s, |display, from, to, rows, dim| {
                    display.uncover(&photo, from, to, rows, dim);
                });
                self.trouble |= result.is_some();
                failure = result.or(failure);
            }
        }
        if s.print || s.hdr {
            let _ = self.camera.resume();
        }
        match failure {
            Some(f) => self.say(&f, Style::Bad),
            None if s.print => self.torn = Some(Instant::now()),
            None => self.flash = 2,
        }
    }
}

/// Prints the page: the picture dim on the screen and uncovering as the paper comes out, along the paper, its left edge first.
/// BACK or POWER stops the job. `uncover` shows columns of the picture: `from`, `to`, the lines, dimmed or not.
fn print_page(printer: &mut Option<Printer>, page: &mut Page, board: &mut Board, s: &Settings, mut uncover: impl FnMut(&mut Display, usize, usize, Range<usize>, bool)) -> Option<String> {
    let t = s.lang.text();
    // the lowest level: the print's current would take the voltage lower still
    if battery::read().is_some_and(|b| b.level == 0 && !b.external) {
        println!("camera: not printed: battery low");
        return Some(t.battery_low.into());
    }
    let Some(printer) = printer.as_mut() else { return Some(format!("{} (INIT)", t.print_error)) };
    // asked first, so that what is refused never looks like a print that began: nothing heats and nothing moves
    if let Err(e) = printer.feed(0) {
        println!("camera: print refused: {e:?}");
        return Some(why(t, e));
    }
    if s.dots {
        page.dither();
    }
    printer::set_style(s.density, s.dots);
    let Board { display, keys, .. } = board;
    uncover(display, 0, 320, 0..STRIP, false);
    uncover(display, 0, 320, STRIP..240, true);
    let (lines, mut shown, mut stop) = (page.lines(), 0, false);
    // what a computer is reading now, before nothing can read the card for a while
    apx::livedisk::serve(apx::livedisk::TURN * 20, false, false);
    apx::usblink::busy_with(Some(apx::usblink::Handover::Printing));
    let result = printer.print_with(&page, &mut |done, may_draw| {
        // USB only: a computer with the disk gives up on a camera that is silent for 10 s
        apx::livedisk::answer();
        while let Some(e) = keys.next_event() {
            stop |= e.pressed && matches!(e.key, Key::Back | Key::Power);
        }
        // four columns at a time: the screen is half as wide as the page is long
        let to = done as usize * 320 / lines & !3;
        if may_draw && to > shown {
            uncover(display, shown, to.min(shown + 8), STRIP..240, false);
            shown = to.min(shown + 8);
        }
        !stop
    });
    apx::usblink::busy_with(None);
    println!("camera: print {result:?}");
    match result {
        Ok(_) => None,
        Err(e) => {
            if e == PrintError::Stopped {
                board.keys.next_event(); // and whatever follows it in the queue is for the page
            }
            Some(why(t, e))
        }
    }
}

/// The words for a print that did not happen or did not end, with a short code where they do not say why.
fn why(t: &crate::lang::Texts, e: PrintError) -> String {
    let code = match e {
        PrintError::NoPaper => return t.no_paper.into(),
        PrintError::TooHot => return t.too_hot.into(),
        PrintError::Stopped => return t.stopped.into(),
        PrintError::Pins(_) => "PIN",
        PrintError::CameraRunning => "CAM",
        PrintError::ScreenBusy => "LCD",
        PrintError::Thermistor => "THM",
        PrintError::TooLong => "TIM",
        PrintError::Strobe => "STB",
        PrintError::InUse | PrintError::Empty => "INIT",
    };
    format!("{} ({code})", t.print_error)
}

pub fn card_trouble(t: &'static crate::lang::Texts, e: CardError) -> &'static str {
    match e {
        CardError::NoCard | CardError::NoFilesystem => t.no_card,
        CardError::Full => t.card_full,
        _ => t.card_error,
    }
}

/// Over the photo while it prints: a printer on the left; on the right, the side of that key, BACK and a stop sign.
fn strip(d: &mut impl Canvas) {
    ui::icon(d, Icon::Printer, 8, 9, 1, Style::Text);
    d.key(KeyIcon::Back, IconSize::Large, 262, 6, Style::Text);
    d.rect(292, 8, 16, 16, Style::Text);
}

/// The date and time at the bottom right of a photo, if the clock is set; `framed`: clear of the theme's frame.
fn stamp(photo: &mut Photo<'_>, framed: bool) {
    let Some(c) = clock::now() else {
        println!("camera: no date: the clock is not set");
        return;
    };
    let text = format!("{:04}-{:02}-{:02} {:02}:{:02}", c.year, c.month, c.day, c.hour, c.minute);
    let (right, up) = if framed { (76, 56) } else { (16, 36) };
    let (x, y) = (PHOTO_WIDTH as i32 - right - ui::width(&crate::font::BIG, &text), PHOTO_HEIGHT as i32 - up);
    let (luma, chroma) = photo.planes_mut();
    let d = &mut ui::Stamp(luma, chroma);
    for (dx, dy) in [(-2, 0), (2, 0), (0, -2), (0, 2), (-1, -1), (1, 1), (-1, 1), (1, -1)] {
        ui::text(d, &crate::font::BIG, &text, x + dx, y + dy, Style::Dim);
    }
    ui::text(d, &crate::font::BIG, &text, x, y, Style::Text);
}

/// Has the theme's frame ready while the theme is on. For after a live picture has come: made before the camera has its own memory, it would
/// leave a hole there once it is let go, and a film or an HDR photo would find no piece large enough.
fn hang(hung: &mut Option<Hung>, s: &Settings) {
    if !s.new_year {
        *hung = None;
    } else if hung.is_none() {
        *hung = Some(Hung::new());
    }
}

/// The status bar, and a message in the lower part.
fn overlay(d: &mut Planes<'_>, hung: Option<&Hung>, s: &Settings, card: bool, lens: Lens, lit: bool, message: Option<(&str, Style)>) {
    if let Some(hung) = hung {
        hung.draw(d);
    }
    d.shade(0, 0, WIDTH, BAR);
    if message.is_some() {
        d.shade(0, 190, WIDTH, 26);
    }
    let power = battery::read();
    ui::battery(d, 290, 4, power.filter(|b: &Battery| !b.external).map(|b| b.level), power.is_some_and(|b| b.external));
    ui::icon(d, Icon::Camera, 6, 4, 1, Style::Text);
    ui::text(d, &SMALL, s.lang.text().photo, 28, 4, Style::Title);
    if s.hdr {
        ui::text(d, &SMALL, "HDR", 100, 4, Style::Good);
    }
    if lit {
        ui::icon(d, Icon::Torch, 136, 4, 1, Style::Title);
    }
    if lens == Lens::Selfie {
        ui::icon(d, Icon::Face, 208, 4, 1, Style::Text);
    }
    ui::icon(d, Icon::Printer, 236, 4, 1, if s.print { Style::Text } else { Style::Dim });
    if !s.print {
        ui::strike(d, 236, 4, Style::Bad);
    }
    ui::icon(d, Icon::Card, 262, 4, 1, if card { Style::Text } else { Style::Dim });
    if !card {
        ui::strike(d, 262, 4, Style::Bad);
    }
    if let Some((text, style)) = message {
        ui::centred(d, &TEXT, text, 160, 193, style);
    }
}

/// After a print: paper torn off where it comes out, drawn.
pub fn tear_off(d: &mut Planes<'_>) {
    d.shade(104, 128, 112, 108);
    // the slot, and the paper left in it, its edge jagged
    d.rect(118, 136, 84, 7, Style::Text);
    d.rect(132, 143, 52, 24, Style::Text);
    // the piece torn off, lower and to the side, its edge to match
    d.rect(140, 196, 52, 32, Style::Text);
    for i in 0..52 {
        let tooth = 6 - (i % 12 - 6i32).abs();
        d.rect(132 + i, 167, 1, tooth, Style::Text);
        d.rect(140 + i, 190 + tooth, 1, 6 - tooth, Style::Text);
    }
    // a little picture on it
    for i in 0..14 {
        d.rect(152 + i, 220 - i, 2 * (14 - i), 1, Style::Dim);
    }
    // pull
    d.rect(204, 160, 5, 26, Style::Title);
    for i in 0..9 {
        d.rect(198 + i, 186 + i, 17 - 2 * i, 1, Style::Title);
    }
}
