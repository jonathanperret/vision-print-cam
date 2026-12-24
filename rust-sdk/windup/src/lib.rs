//! Windup Post on the camera: keys, screen, speaker, image sensors and printer around the game in `core/`.
#![no_std]
#![forbid(unsafe_op_in_unsafe_fn)]

extern crate alloc;

use alloc::{boxed::Box, format};
use apx::{
    Board, Key,
    camera::{Camera, Lens, State},
    keyicon,
    display::{Palette, Rgb},
    ladder::{Calibration, Decoder, KeySet, Rules, Wiring},
    multikeys, println,
    printer::{Page, PrintError, Printer},
    sound::{self, Note, Tone, Wave, note},
    time::Instant,
};
use embedded_graphics::{
    mono_font::{MonoTextStyleBuilder, iso_8859_1::FONT_9X15_BOLD},
    pixelcolor::Gray8,
    prelude::*,
    primitives::{PrimitiveStyle, Rectangle},
    text::{Alignment, Text},
};
use windup_core::{keys, Album, BesideUp, Cue, Game, Held, STEPS, Screen, SoundState, palette, raster, sheet};

/// Ticks of the 32768 Hz counter in one step of the game.
const STEP: u32 = apx::time::TICK_HZ / STEPS as u32;
const MOTOR: usize = 0;
const VACUUM: usize = 1;
const HORN: usize = 2;
const EFFECT: usize = 3;

static PARCEL: [Note; 3] = [note(587, 70), note(740, 70), note(988, 140)];
static DELIVERED: [Note; 6] = [note(494, 80), note(740, 80), note(622, 80), note(988, 120), note(0, 40), note(1245, 220)];
static ALARM: [Note; 4] = [note(880, 90), note(622, 90), note(880, 90), note(622, 160)];
static CAUGHT: [Note; 4] = [note(440, 120), note(370, 120), note(311, 120), note(220, 320)];
static OVER: [Note; 5] = [note(659, 160), note(554, 200), note(466, 240), note(392, 300), note(196, 500)];

/// The letters and the player's pictures. All zeros (a valid Album), so that it takes no room in the file.
static mut ALBUM: Album = unsafe { core::mem::zeroed() };

fn cue(c: Cue) {
    match c {
        Cue::Bump => sound::play(EFFECT, Tone::new(Wave::Noise, 1500, 110).slide_to(200).volume(170)),
        Cue::Topple => sound::play(EFFECT, Tone::new(Wave::Triangle, 1300, 220).slide_to(300).volume(170)),
        Cue::Door => sound::play(EFFECT, Tone::new(Wave::Square, 300, 60).slide_to(620).volume(110)),
        Cue::Marble => sound::play(EFFECT, Tone::new(Wave::Triangle, 700, 80).slide_to(1700).volume(150)),
        Cue::Shutter => sound::play(EFFECT, Tone::new(Wave::Noise, 5200, 60).slide_to(1800).volume(170)),
        Cue::Low => sound::play(EFFECT, Tone::new(Wave::Square, 1500, 30).volume(90)),
        Cue::Parcel => sound::melody(EFFECT, &PARCEL, Wave::Triangle, 170),
        Cue::Delivered => sound::melody(EFFECT, &DELIVERED, Wave::Triangle, 180),
        Cue::Alarm => sound::melody(EFFECT, &ALARM, Wave::Square, 100),
        Cue::Caught => sound::melody(EFFECT, &CAUGHT, Wave::Triangle, 180),
        Cue::Over => sound::melody(EFFECT, &OVER, Wave::Triangle, 180),
    }
}
/// The sounds that last.
fn follow(s: SoundState, was: &mut SoundState) {
    if s.motor_hz > 0 {
        if was.motor_hz == 0 {
            sound::hold(MOTOR, Wave::Saw, s.motor_hz, 60);
        }
        sound::glide(MOTOR, s.motor_hz, 60);
    } else if was.motor_hz > 0 {
        sound::release(MOTOR, 80);
    }
    // the vacuums: louder as they come, in steps so that the voice is not started again at every frame
    let vacuum = s.vacuum / 8 * 8;
    if vacuum != was.vacuum {
        if vacuum > 0 {
            sound::hold(VACUUM, Wave::Noise, 2600, vacuum);
        } else {
            sound::release(VACUUM, 100);
        }
    }
    if s.horn && !was.horn {
        sound::hold(HORN, Wave::Pulse, 523, 140);
    } else if !s.horn && was.horn {
        sound::release(HORN, 40);
    }
    *was = SoundState { vacuum, ..s };
}

const _: () = assert!(
    KeySet::UP.0 == Held::UP && KeySet::DOWN.0 == Held::DOWN && KeySet::BACK.0 == Held::BACK && KeySet::M.0 == Held::M
        && KeySet::SHUTTER.0 == Held::SHUTTER && KeySet::PRINT.0 == Held::PRINT && KeySet::POWER.0 == Held::POWER
);
/// The keys down. Beside UP the ladder's decoder cannot tell a second key: `BesideUp` reads it (as in ../drive). Beside POWER and SHUTTER
/// nothing else counts.
struct Pad {
    decoder: Decoder,
    last: Instant,
    held: Held,
    beside: BesideUp,
}
impl Pad {
    fn new() -> Self {
        let decoder = Decoder::new(&Calibration::this_camera(Wiring::OwnResistors), KeySet::ALL, 2, Rules::DEFAULT);
        Pad { decoder, last: Instant::now(), held: Held(0), beside: BesideUp::new() }
    }
    fn poll(&mut self, keys: &apx::Keys) {
        let Some(raw) = multikeys::next_reading(&mut self.last, keys) else { return };
        self.decoder.feed(raw);
        let set = self.decoder.keys();
        self.held = Held(if set.has(KeySet::UP) && !set.has(KeySet::POWER) {
            Held::UP | self.beside.reading(raw, self.held.0)
        } else {
            self.beside.release();
            if set.has(KeySet::POWER) {
                Held::POWER
            } else if set.has(KeySet::SHUTTER) {
                Held::SHUTTER
            } else {
                set.0
            }
        });
    }
}

/// The viewfinder, one turn of the main loop: the sensors' picture goes to the screen instead of the town's.
fn viewfinder(board: &mut Board, camera: &mut Camera, game: &mut Game) {
    let lens = if game.selfie { Lens::Selfie } else { Lens::Front };
    if camera.lens() != lens || !matches!(camera.state(), State::Live) {
        // it was only paused if this lens has been used already
        let ready = if camera.lens() == lens && camera.state() == State::Paused {
            camera.resume()
        } else {
            say(board, game, game.tr("ONE MOMENT", "UN INSTANT"), "");
            camera.start(lens)
        };
        if let Err(e) = ready {
            println!("WINDUP: no picture: {e:?}");
            game.no_picture(true);
            return;
        }
    }
    let portrait = game.portrait;
    let (title, help) = if portrait {
        (game.tr("YOUR STAMP", "TON TIMBRE"), format!("{} {}   {} {}", keys::SHUTTER, game.tr("take", "photo"), keys::NO, game.tr("no", "non")))
    } else {
        (game.tr("A PICTURE TO POST", "UNE PHOTO À POSTER"), format!("{} {}   {} {}", keys::SHUTTER, game.tr("take", "photo"), keys::LENS, game.tr("lens", "objectif")))
    };
    if let Some(mut picture) = camera.poll() {
        if game.snap {
            game.photographed(picture.luma(), picture.chroma());
        } else {
            let white = Gray8::new(250);
            let _ = Rectangle::new(Point::new(15, 11), Size::new(290, 218)).into_styled(PrimitiveStyle::with_stroke(white, 2)).draw(&mut picture);
            let style = MonoTextStyleBuilder::new().font(&FONT_9X15_BOLD).text_color(white).background_color(Gray8::new(30)).build();
            let _ = Text::with_alignment(title, Point::new(160, 28), style, Alignment::Center).draw(&mut picture);
            // the line with the keys' icons, on the same dark ground
            let (w, top) = (keyicon::text_width(&help, &FONT_9X15_BOLD), 222 - FONT_9X15_BOLD.baseline as i32);
            let _ = Rectangle::new(Point::new(160 - w / 2 - 2, top), Size::new(w as u32 + 4, 15)).into_styled(PrimitiveStyle::with_fill(Gray8::new(30))).draw(&mut picture);
            let grays = [Gray8::new(103), Gray8::new(176), white];
            keyicon::text_center_shaded(&mut picture, &help, 160, top, &FONT_9X15_BOLD, grays);
            board.display.present_live(&picture);
        }
    }
    if let State::Failed(_) = camera.state() {
        game.no_picture(true);
    }
    if game.screen != Screen::Camera {
        camera.pause();
    }
}
/// Prints the sheet, with a word on the screen before and after.
fn print(board: &mut Board, game: &mut Game, printer: &mut Printer, page: &mut Page) {
    sound::stop_all();
    game.draw_town(board.frame.pixels_mut());
    page.reset(sheet::lines(game));
    sheet::compose(game, board.frame.pixels(), &mut |x, y, c| page.set(x, y, c));
    say(board, game, game.tr("PRINTING...", "IMPRESSION..."), game.tr("tear it off when done", "déchire quand c'est fini"));
    println!("WINDUP: sheet, {} lines, {}% heated", page.lines(), page.heat_percent());
    let result = printer.print(page);
    println!("WINDUP: sheet {result:?}");
    let text = match result {
        Ok(_) => game.tr("THERE YOU ARE!", "ET VOILÀ !"),
        Err(PrintError::NoPaper) => game.tr("NO PAPER", "PLUS DE PAPIER"),
        Err(PrintError::TooHot) => game.tr("PRINTER TOO HOT", "TÊTE TROP CHAUDE"),
        Err(_) => game.tr("PRINTER NOT READY", "IMPRIMANTE PAS PRÊTE"),
    };
    say(board, game, text, "");
    let t = Instant::now();
    while t.ms_since() < 1500 || board.keys.held(Key::Print) {
        apx::service();
    }
}
fn say(board: &mut Board, game: &Game, a: &str, b: &str) {
    let px = board.frame.pixels_mut();
    raster::rect(px, 40, 88, 240, 60, palette::BRASS);
    raster::rect(px, 42, 90, 236, 56, palette::RUG3);
    game.album.text(px, a, 160 - a.chars().count() as i32 * 5, 98, true, palette::HEART);
    game.album.text(px, b, 160 - b.chars().count() as i32 * 7 / 2, 124, false, palette::WHITE);
    board.display.present(&board.frame);
    board.display.wait_idle();
}

#[unsafe(no_mangle)]
pub extern "C" fn main() -> i32 {
    apx::load_internal_code!();
    let mut board = Board::init();
    println!("WINDUP: build {}", apx::BUILD_ID);
    // first of all: this drives the print head's strobe low
    let mut printer = Printer::init();
    if let Err(e) = &printer {
        println!("WINDUP: no printer: {e:?}");
    }
    let mut page = Page::take(0);
    let mut camera = Camera::take().expect("one camera");
    let mut p = Palette::black();
    for i in 0..=255 {
        let c = palette::colour(i);
        p.set(i, Rgb::new(c.0, c.1, c.2));
    }
    board.display.set_palette(&p);
    // SAFETY: main runs once, and nothing else uses it.
    let album = unsafe { &mut *(&raw mut ALBUM) };
    let mut game = Box::new(Game::new(apx::time::ticks() ^ 0x9e37_79b9, album));
    let mut pad = Pad::new();
    let mut sounding = SoundState::default();
    let mut held_power: Option<Instant> = None;
    let (mut last, mut since, mut owed) = (Instant::now(), Instant::now(), 0);
    let (mut frames, mut slowest, mut stepping, mut drawing, mut polygons) = (0u32, 0u32, 0u32, 0u32, 0u32);
    loop {
        let frame = last.ticks_since();
        last = Instant::now();
        owed = (owed + frame).min(8 * STEP);
        frames += 1;
        slowest = slowest.max(frame * 1000 / apx::time::TICK_HZ);

        apx::service();
        pad.poll(&board.keys);
        while board.keys.next_event().is_some() {} // the decoder reads the ladder itself
        let t = Instant::now();
        while owed >= STEP {
            owed -= STEP;
            game.step(pad.held);
            game.cues.into_iter().flatten().for_each(cue);
        }
        stepping += t.us_since();
        follow(game.sound(), &mut sounding);
        apx::service();

        if pad.held == Held(Held::POWER) {
            if held_power.get_or_insert_with(Instant::now).ms_since() >= 3000 {
                println!("WINDUP: end");
                sound::stop_all();
                apx::exit();
            }
        } else {
            held_power = None;
        }

        if game.wants_print() {
            if let (Ok(printer), Some(page)) = (&mut printer, &mut page) {
                print(&mut board, &mut game, printer, page);
            } else {
                say(&mut board, &game, game.tr("PRINTER NOT READY", "IMPRIMANTE PAS PRÊTE"), "");
                apx::time::delay_ms(1500);
            }
            sounding = SoundState::default();
            pad = Pad::new();
            (last, owed) = (Instant::now(), 0);
        }
        if game.screen == Screen::Camera {
            viewfinder(&mut board, &mut camera, &mut game);
            game.cues.iter_mut().filter_map(Option::take).for_each(cue);
            // not a frame of the game: the figures start again after it
            (frames, slowest, stepping, drawing, polygons) = (0, 0, 0, 0, 0);
            since = Instant::now();
            continue;
        }

        let t = Instant::now();
        polygons = polygons.max(game.draw(board.frame.pixels_mut()));
        drawing += t.us_since();
        apx::service();
        pad.poll(&board.keys);
        board.display.present(&board.frame);

        if since.ms_since() >= 5000 {
            let ms = since.ms_since();
            let (blocks, dry) = sound::stats();
            println!(
                "WINDUP: {}.{} fps, longest {slowest} ms; rules {} us, drawing {} us, conversion {} us, up to {polygons} polygons; sound {blocks} blocks, {dry} underruns; {:?} at {} {}, riding {:?}, score {}",
                frames * 1000 / ms, frames * 10_000 / ms % 10, stepping / frames, drawing / frames, board.display.stats().convert_us, game.screen, game.x >> 16, game.y >> 16, game.riding, game.score
            );
            (frames, slowest, stepping, drawing, polygons) = (0, 0, 0, 0, 0);
            since = Instant::now();
        }
    }
}
