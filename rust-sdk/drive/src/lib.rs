//! Sunday Drive on the camera: keys, screen, speaker and printer around the game in `core/`.
//!
//! One key at a time is enough; two are read where the ladder allows it. BACK and M steer (near a junction: choose the way), UP goes and cruises faster, DOWN brakes and backs, SHUTTER is the horn, PRINT the
//! view, POWER the menu; held three seconds it ends the game (back to the launcher, or off).
#![no_std]
#![forbid(unsafe_op_in_unsafe_fn)]

extern crate alloc;

use alloc::boxed::Box;
use apx::{
    Board, Key,
    display::{Palette, Rgb},
    ladder::{Calibration, Decoder, KeySet, Rules, Wiring},
    multikeys,
    println,
    printer::{Page, PrintError, Printer},
    sound::{self, Note, Tone, Wave, note},
    time::Instant,
};
use drive_core::{BesideUp, Cue, Game, Held, STEPS, Screen, SoundState, hud, palette, postcard};

/// Ticks of the 32768 Hz counter in one step of the game.
const STEP: u32 = apx::time::TICK_HZ / STEPS as u32;
const ENGINE: usize = 0;
const ROAD: usize = 1;
const HORN: usize = 2;
const EFFECT: usize = 3;

static PARCEL: [Note; 2] = [note(660, 90), note(880, 160)];
static DELIVERED: [Note; 5] = [note(523, 100), note(659, 100), note(784, 100), note(0, 50), note(1047, 260)];
static BELL: [Note; 3] = [note(784, 260), note(622, 260), note(0, 1)];

struct Audio {
    last: SoundState,
    /// The engine's pitch as last asked for.
    pitch: u16,
}
impl Audio {
    fn follow(&mut self, s: SoundState) {
        let was = self.last;
        if s.engine != 0 {
            if s.engine.abs_diff(was.engine) > 3 || was.engine == 0 {
                sound::hold(ENGINE, Wave::Saw, (self.pitch.max(40)) as u32, s.engine);
            } else {
                self.last.engine = was.engine;
            }
            // (each change has the sound mixed anew: not for less than a sixth of a semitone)
            if s.engine_hz.abs_diff(self.pitch) > self.pitch / 100 || was.engine == 0 {
                sound::glide(ENGINE, s.engine_hz as u32, 60);
                self.pitch = s.engine_hz;
            }
        } else if was.engine != 0 {
            sound::release(ENGINE, 80);
        }
        // tyres: noise that gets sharp when they slide
        let noise = |s: &SoundState| if s.skid > 8 { (5200, s.skid) } else { (900 + s.road as u32 * 12, s.road / 2) };
        let (now, before) = (noise(&s), noise(&was));
        if now.1 > 2 {
            if now.1.abs_diff(before.1) > 3 || now.0.abs_diff(before.0) > 100 || before.1 <= 2 {
                sound::hold(ROAD, Wave::Noise, now.0, now.1);
            } else {
                self.last = SoundState { engine: self.last.engine, engine_hz: s.engine_hz, horn: s.horn, ..was };
                self.horn(s.horn, was.horn);
                return;
            }
        } else if before.1 > 2 {
            sound::release(ROAD, 100);
        }
        self.horn(s.horn, was.horn);
        let engine = if s.engine == 0 || s.engine.abs_diff(was.engine) > 3 || was.engine == 0 { s.engine } else { was.engine };
        self.last = SoundState { engine, ..s };
    }
    /// The horn alone, now, in the middle of the work for a picture.
    #[inline(always)]
    fn now(&mut self, keys: &mut Wheel, driving: bool) {
        keys.poll();
        let now = driving && keys.horn();
        if now != self.last.horn {
            self.horn(now, self.last.horn);
            self.last.horn = now;
            apx::service();
        }
    }
    fn horn(&self, now: bool, was: bool) {
        if now && !was {
            sound::hold(HORN, Wave::Pulse, 415, 150);
        } else if was && !now {
            sound::release(HORN, 40);
        }
    }
    fn cue(&self, c: Cue) {
        match c {
            Cue::Click => sound::play(EFFECT, Tone::new(Wave::Square, 1200, 18).volume(70)),
            Cue::Deny => sound::play(EFFECT, Tone::new(Wave::Square, 180, 120).volume(90)),
            Cue::Tick(on) => sound::play(EFFECT, Tone::new(Wave::Square, if on { 1500 } else { 1100 }, 7).volume(60)),
            Cue::Bump(n) => sound::play(EFFECT, Tone::new(Wave::Noise, 700 + n as u32 * 500, 60 + n as u32 * 60).slide_to(150).volume(90 + n * 40)),
            Cue::Parcel => sound::melody(EFFECT, &PARCEL, Wave::Triangle, 170),
            Cue::Delivered => sound::melody(EFFECT, &DELIVERED, Wave::Triangle, 180),
            Cue::Bell => sound::melody(EFFECT, &BELL, Wave::Triangle, 90),
        }
    }
}

const _: () = assert!(
    KeySet::UP.0 == Held::UP && KeySet::DOWN.0 == Held::DOWN && KeySet::BACK.0 == Held::BACK && KeySet::M.0 == Held::M
        && KeySet::SHUTTER.0 == Held::SHUTTER && KeySet::PRINT.0 == Held::PRINT && KeySet::POWER.0 == Held::POWER
);
/// The keys down, for the game. Two at once are told apart for DOWN, BACK, M and PRINT (measured on the camera, re/keys/README.md): brake
/// and steer together. Beside UP, the accelerator, the decoder cannot tell the second key: `core`'s `BesideUp` reads it. Beside POWER only
/// POWER counts; beside SHUTTER only DOWN, and only if it was braking already.
struct Wheel {
    decoder: Decoder,
    last: Instant,
    held: Held,
    beside: BesideUp,
    reader: multikeys::Reader,
    polls: u32,
    /// When the horn found SHUTTER, before the decoder.
    early: Option<Instant>,
}
impl Wheel {
    fn new() -> Self {
        let decoder = Decoder::new(&Calibration::this_camera(Wiring::OwnResistors), KeySet::ALL, 2, Rules::DEFAULT);
        Wheel { decoder, last: Instant::now(), held: Held(0), beside: BesideUp::new(), reader: multikeys::Reader::new(), polls: 0, early: None }
    }
    /// Whether the horn sounds: on within a few milliseconds; off when the decoder says so.
    fn horn(&self) -> bool {
        self.held.has(Held::SHUTTER) || self.early.is_some()
    }
    /// Call it as often as possible, it takes some microseconds. The horn looks at every reading, the decoder at one every 6 ms; three
    /// must agree.
    #[inline(always)]
    fn poll(&mut self) {
        let Some(raw) = self.reader.poll() else { return };
        if self.early.is_none() && !self.held.has(Held::SHUTTER) && self.reader.is_shutter(raw) {
            self.early = Some(Instant::now());
        }
        // (the clock is a call, so not every time)
        self.polls = self.polls.wrapping_add(1);
        if self.polls % 4 == 0 && self.last.ticks_since() >= 180 {
            self.settle(raw);
        }
    }
    #[inline(never)]
    fn settle(&mut self, raw: u16) {
        self.last = Instant::now();
        // the decoder has found SHUTTER within 50 ms, or it was nothing
        self.early = self.early.filter(|t| t.ms_since() < 50);
        self.decoder.feed(raw);
        let set = self.decoder.keys();
        self.held = Held(if set.has(KeySet::UP) && !set.has(KeySet::POWER) {
            Held::UP | self.beside.reading(raw, self.held.0)
        } else {
            self.beside.release();
            if set.has(KeySet::POWER) {
                Held::POWER
            } else if set.has(KeySet::SHUTTER) {
                Held::SHUTTER | (self.held.0 & set.0 & Held::DOWN)
            } else {
                set.0
            }
        });
    }
}

/// Figures of the last five seconds, for the log.
#[derive(Default)]
struct Meter {
    frames: u32,
    slowest: u32,
    draw: u64,
    draw_most: u32,
    send: u64,
    polygons: u32,
    /// Frames by length: under 30, 35, 40, 50, 67 ms, longer.
    lengths: [u32; 6],
}

fn show_palette(board: &mut Board, game: &Game, colours: &mut [palette::Rgb; 256], p: &mut Palette) {
    game.palette(colours);
    for (i, c) in colours.iter().enumerate() {
        p.set(i as u8, Rgb::new(c.0, c.1, c.2));
    }
    board.display.set_palette(p);
}

#[unsafe(no_mangle)]
pub extern "C" fn main() -> i32 {
    unsafe extern "C" {
        // code-inside.ld
        static mut __internal_start: u32;
        static __internal_end: u32;
        static __internal_source: u32;
    }
    unsafe { apx::internal::load(&raw mut __internal_start, &raw const __internal_end, &raw const __internal_source) };
    let mut board = Board::init();
    println!("DRIVE: build {}", apx::BUILD_ID);
    let mut printer = Printer::init();
    if let Err(e) = &printer {
        println!("DRIVE: no printer: {e:?}");
    }
    let mut page = Page::take(0);
    let seed = apx::time::ticks() ^ 0x9e37_79b9;
    let mut game = Box::new(Game::new(seed));
    game.can_print = printer.is_ok();
    let mut p = Palette::black();
    let mut colours = [(0, 0, 0); 256];
    let mut shown = -1;
    let mut audio = Audio { last: SoundState::default(), pitch: 0 };
    let mut keys = Wheel::new();
    let mut held_print: Option<Instant> = None;
    let mut held_power: Option<Instant> = None;

    let mut meter = Meter::default();
    let mut since = Instant::now();
    let mut last = Instant::now();
    let mut owed = 0;
    loop {
        // time
        let frame = last.ticks_since();
        last = Instant::now();
        owed = (owed + frame).min(8 * STEP);
        let ms = frame * 1000 / apx::time::TICK_HZ;
        meter.frames += 1;
        meter.slowest = meter.slowest.max(ms);
        meter.lengths[[30, 35, 40, 50, 67].iter().position(|&l| ms < l).unwrap_or(5)] += 1;

        // keys: read here and while the picture is drawn
        apx::service();
        keys.poll();
        while board.keys.next_event().is_some() {} // the decoder reads the ladder itself
        let held = keys.held;
        let driving = game.screen == Screen::Drive;

        while owed >= STEP {
            owed -= STEP;
            audio.now(&mut keys, driving);
            game.step(held);
            for c in game.cues.into_iter().flatten() {
                audio.cue(c);
            }
        }
        let mut s = game.sound();
        s.horn |= game.screen == Screen::Drive && keys.horn();
        audio.follow(s);
        apx::service();

        // POWER three seconds: the end
        if held == Held(Held::POWER) {
            if held_power.get_or_insert_with(Instant::now).ms_since() >= 3000 {
                println!("DRIVE: end");
                sound::stop_all();
                apx::exit();
            }
        } else {
            held_power = None;
        }
        // the postcard: PRINT held one second on its line of the menu
        if game.screen == Screen::Menu && game.wants_postcard && held == Held(Held::PRINT) {
            if held_print.get_or_insert_with(Instant::now).ms_since() >= 1000 {
                held_print = None;
                if let (Ok(printer), Some(page)) = (&mut printer, &mut page) {
                    keys.reader.stop();
                    print(&mut board, &mut game, printer, page, &colours);
                    audio.last = SoundState::default();
                    keys = Wheel::new();
                    last = Instant::now();
                    since = Instant::now();
                    meter = Meter::default();
                }
            }
        } else {
            held_print = None;
        }

        if game.minutes() != shown {
            shown = game.minutes();
            show_palette(&mut board, &game, &mut colours, &mut p);
        }
        let t = Instant::now();
        // a picture takes up to 80 ms: the keys are read meanwhile, and the horn does not wait for its end
        let driving = game.screen == Screen::Drive;
        game.draw_and(board.frame.pixels_mut(), &mut || {
            audio.now(&mut keys, driving);
        });
        let drawn = t.us_since();
        meter.draw += drawn as u64;
        meter.draw_most = meter.draw_most.max(drawn);
        meter.polygons = meter.polygons.max(game.work().0);
        apx::service();
        keys.poll();
        let t = Instant::now();
        board.display.present_and(&board.frame, &mut || audio.now(&mut keys, driving));
        meter.send += t.us_since() as u64;

        if since.ms_since() >= 5000 {
            let ms = since.ms_since();
            let (n, d) = (meter.frames.max(1), board.display.stats());
            let (blocks, dry) = sound::stats();
            println!(
                "DRIVE: {}.{} fps, longest {} ms, {:?}; draw {} us (most {}), send {} us (convert {}), up to {} polygons; sound {blocks} blocks, {dry} underruns; {} km/h at {} {}, {} m",
                n * 1000 / ms, n * 10_000 / ms % 10, meter.slowest, meter.lengths, meter.draw / n as u64, meter.draw_most, meter.send / n as u64, d.convert_us, meter.polygons,
                game.car.kmh(), game.car.x >> 16, game.car.z >> 16, game.car.driven
            );
            meter = Meter::default();
            since = Instant::now();
        }
    }
}

/// Composes and prints the card, with a word on the screen before and after.
fn print(board: &mut Board, game: &mut Game, printer: &mut Printer, page: &mut Page, colours: &[palette::Rgb; 256]) {
    page.reset(postcard::LINES);
    game.screen = Screen::Drive; // the view without the menu
    game.town(board.frame.pixels_mut());
    apx::service();
    postcard::compose(game, board.frame.pixels(), colours, &mut |x, y, c| page.set(x, y, c));
    game.screen = Screen::Menu;
    say(board, "IMPRESSION...", "déchire quand c'est fini");
    println!("DRIVE: postcard, {}% heated", page.heat_percent());
    let result = printer.print(page);
    println!("DRIVE: postcard {result:?}");
    let text = match result {
        Ok(_) => "BON VOYAGE !",
        Err(PrintError::NoPaper) => "PLUS DE PAPIER",
        Err(PrintError::TooHot) => "TÊTE TROP CHAUDE",
        Err(_) => "IMPRIMANTE PAS PRÊTE",
    };
    say(board, text, "");
    let t = Instant::now();
    while t.ms_since() < 1500 || board.keys.held(Key::Print) {
        apx::service();
    }
}
fn say(board: &mut Board, a: &str, b: &str) {
    let px = board.frame.pixels_mut();
    drive_core::raster::rect(px, 40, 90, 240, 56, palette::hud::PANEL);
    hud::text(px, a, 160 - hud::width(a, &hud::BIG) / 2, 98, &hud::BIG, palette::hud::WHITE);
    hud::text(px, b, 160 - hud::width(b, &hud::SMALL) / 2, 124, &hud::SMALL, palette::hud::LIGHT);
    board.display.present(&board.frame);
    board.display.wait_idle();
}
