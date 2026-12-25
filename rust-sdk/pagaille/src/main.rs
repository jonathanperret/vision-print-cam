//! La Grande Pagaille on the camera: keys, screen, speaker and printer around the game in `core/`.
//!
//! BACK and M steer, DOWN brakes and backs, UP is the turbo (or the accelerator), SHUTTER the horn, PRINT the view, POWER the pause;
//! held three seconds it ends the game (back to the launcher, or off).
#![no_std]
#![no_main]
#![forbid(unsafe_op_in_unsafe_fn)]

extern crate alloc;

use alloc::boxed::Box;
use apx::{
    Board, Key,
    display::{Palette, Rgb},
    ladder::{Calibration, Decoder, KeySet, Rules},
    multikeys, println,
    printer::{Page, PrintError, Printer},
    sound::{self, Note, Tone, Wave, note},
    time::Instant,
};
use pagaille_core::{
    BesideUp, Cue, Game, Held, STEPS, SoundState, diploma,
    hud::Letters,
    palette::{self, hud},
    raster,
    talk::Who,
};

/// Ticks of the 32768 Hz counter in one step of the game.
const STEP: u32 = apx::time::TICK_HZ / STEPS as u32;
const ENGINE: usize = 0;
const NOISE: usize = 1;
/// Horn, bumps, tunes.
const EFFECT: usize = 2;
/// The commentators: nobody understands them on the real circuits either.
const VOICE: usize = 3;

static LAP: [Note; 3] = [note(784, 80), note(988, 80), note(1175, 160)];
static GO: [Note; 4] = [note(392, 90), note(523, 90), note(659, 90), note(784, 200)];
static WON: [Note; 9] = [note(523, 120), note(523, 60), note(523, 60), note(659, 120), note(587, 120), note(659, 120), note(784, 300), note(659, 100), note(1047, 500)];
static LOST: [Note; 4] = [note(392, 220), note(370, 220), note(349, 220), note(330, 600)];
static GEGE: [[Note; 9]; 4] = [
    [note(147, 90), note(165, 70), note(139, 100), note(0, 40), note(156, 80), note(185, 70), note(147, 90), note(131, 110), note(123, 140)],
    [note(165, 70), note(156, 70), note(196, 90), note(147, 80), note(0, 60), note(139, 90), note(165, 60), note(175, 80), note(220, 130)],
    [note(131, 110), note(147, 70), note(147, 60), note(175, 90), note(156, 70), note(0, 50), note(139, 100), note(123, 90), note(117, 160)],
    [note(175, 60), note(165, 60), note(156, 60), note(0, 30), note(185, 100), note(147, 70), note(165, 70), note(139, 80), note(131, 120)],
];
static MONIQUE: [[Note; 9]; 4] = [
    [note(294, 70), note(330, 60), note(392, 90), note(0, 40), note(311, 70), note(349, 60), note(294, 80), note(277, 70), note(262, 130)],
    [note(349, 60), note(330, 60), note(294, 80), note(370, 70), note(0, 50), note(392, 90), note(330, 60), note(349, 70), note(440, 140)],
    [note(277, 80), note(294, 60), note(330, 70), note(311, 60), note(294, 60), note(0, 60), note(349, 90), note(311, 70), note(247, 150)],
    [note(392, 70), note(370, 60), note(349, 70), note(0, 30), note(294, 60), note(330, 70), note(311, 60), note(370, 80), note(330, 120)],
];

struct Audio {
    last: SoundState,
}
impl Audio {
    fn follow(&mut self, s: SoundState) {
        let was = self.last;
        if s.engine != 0 {
            if s.engine != was.engine {
                sound::hold(ENGINE, Wave::Saw, (was.engine_hz as u32).max(30), s.engine);
            }
            if s.engine != was.engine || s.engine_hz != was.engine_hz {
                sound::glide(ENGINE, s.engine_hz as u32, 60);
            }
        } else if was.engine != 0 {
            sound::release(ENGINE, 80);
        }
        // small changes are not worth starting the noise again
        let level = if s.turbo { 110 } else { s.noise };
        let before = if was.turbo { 110 } else { was.noise };
        let mut noise = s.noise;
        if level > 6 {
            if level.abs_diff(before) > 12 || before <= 6 || s.turbo != was.turbo {
                sound::hold(NOISE, Wave::Noise, if s.turbo { 7000 } else { 1500 + level as u32 * 25 }, level);
            } else {
                noise = was.noise;
            }
        } else if before > 6 {
            sound::release(NOISE, 100);
        }
        if s.horn && !was.horn {
            sound::hold(EFFECT, Wave::Pulse, 370, 150);
        } else if was.horn && !s.horn {
            sound::release(EFFECT, 40);
        }
        self.last = SoundState { noise, ..s };
    }
    fn cue(&self, c: Cue) {
        match c {
            Cue::Click => sound::play(EFFECT, Tone::new(Wave::Square, 1200, 18).volume(70)),
            Cue::Go => sound::melody(EFFECT, &GO, Wave::Pulse, 130),
            Cue::Beep(last) => sound::play(EFFECT, Tone::new(Wave::Square, if last { 1047 } else { 523 }, if last { 500 } else { 160 }).volume(130)),
            Cue::Crash(n) => sound::play(EFFECT, Tone::new(Wave::Noise, 900 + n as u32 * 700, 120 + n as u32 * 110).slide_to(120).volume(120 + n * 40)),
            Cue::Knock => sound::play(EFFECT, Tone::new(Wave::Square, 260, 320).slide_to(1300).volume(120)),
            Cue::Land => sound::play(EFFECT, Tone::new(Wave::Triangle, 160, 140).slide_to(50).volume(220)),
            Cue::Splash => sound::play(EFFECT, Tone::new(Wave::Noise, 6000, 500).slide_to(700).volume(170)),
            Cue::Lap => sound::melody(EFFECT, &LAP, Wave::Pulse, 140),
            Cue::Fanfare(good) => sound::melody(EFFECT, if good { &WON } else { &LOST }, Wave::Pulse, 150),
            Cue::Talk(Who::Gege, n) => sound::melody(VOICE, &GEGE[n as usize & 3], Wave::Pulse, 120),
            Cue::Talk(Who::Monique, n) => sound::melody(VOICE, &MONIQUE[n as usize & 3], Wave::Pulse, 100),
        }
    }
}

const _: () = assert!(
    KeySet::UP.0 == Held::UP && KeySet::DOWN.0 == Held::DOWN && KeySet::BACK.0 == Held::BACK && KeySet::M.0 == Held::M
        && KeySet::SHUTTER.0 == Held::SHUTTER && KeySet::PRINT.0 == Held::PRINT && KeySet::POWER.0 == Held::POWER
);
/// The keys down, as Sunday Drive reads them: DOWN, BACK, M and PRINT two at a time (re/keys/README.md); beside UP, `BesideUp`.
struct Wheel {
    decoder: Decoder,
    last: Instant,
    held: Held,
    beside: BesideUp,
    reader: multikeys::Reader,
    polls: u32,
}
impl Wheel {
    fn new(cal: &Calibration) -> Self {
        let decoder = Decoder::new(cal, KeySet::ALL, 2, Rules::DEFAULT);
        let up = |key| cal.value16(KeySet::UP.with(key));
        let beside = BesideUp::calibrated(up(KeySet::NONE), up(KeySet::BACK), up(KeySet::M), up(KeySet::SHUTTER), cal.up_print16(), cal.up_down16());
        Wheel { decoder, last: Instant::now(), held: Held(0), beside, reader: multikeys::Reader::calibrated(cal), polls: 0 }
    }
    /// Call it as often as possible, it takes some microseconds; the decoder gets a reading every 6 ms.
    #[inline(always)]
    fn poll(&mut self) {
        let Some(raw) = self.reader.poll() else { return };
        // (the clock is a call, so not every time)
        self.polls = self.polls.wrapping_add(1);
        if self.polls % 4 == 0 && self.last.ticks_since() >= 180 {
            self.settle(raw);
        }
    }
    #[inline(never)]
    fn settle(&mut self, raw: u16) {
        self.last = Instant::now();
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
}

#[unsafe(no_mangle)]
pub extern "C" fn main() -> i32 {
    let mut board = Board::init();
    println!("PAGAILLE: build {}", apx::BUILD_ID);
    let mut printer = Printer::init();
    if let Err(e) = &printer {
        println!("PAGAILLE: no printer: {e:?}");
    }
    let mut page = Page::take(0);
    let mut game = Box::new(Game::new(apx::time::ticks() ^ 0x9e37_79b9));
    game.can_print = printer.is_ok() && page.is_some();
    let mut p = Palette::black();
    let mut colours = [(0, 0, 0); 256];
    let mut shown = usize::MAX;
    let mut audio = Audio { last: SoundState::default() };
    let cal = multikeys::calibration();
    let mut keys = Wheel::new(&cal);
    let mut held_print: Option<Instant> = None;

    let mut meter = Meter::default();
    let mut since = Instant::now();
    let mut last = Instant::now();
    let mut owed = 0;
    loop {
        let frame = last.ticks_since();
        last = Instant::now();
        owed = (owed + frame).min(8 * STEP);
        meter.frames += 1;
        meter.slowest = meter.slowest.max(frame * 1000 / apx::time::TICK_HZ);

        apx::service();
        keys.poll();
        while board.keys.next_event().is_some() {} // the decoder reads the ladder itself
        let held = keys.held;
        while owed >= STEP {
            owed -= STEP;
            game.step(held);
            for c in game.cues.into_iter().flatten() {
                audio.cue(c);
            }
        }
        audio.follow(game.sound());
        apx::service();

        if board.quit_asked_by(held.has(Held::POWER) || board.keys.held(apx::Key::Power)) {
            println!("PAGAILLE: end");
            sound::stop_all();
            apx::exit();
        }
        // the diploma: PRINT held one second over the results
        if game.wants_print() && held == Held(Held::PRINT) {
            if held_print.get_or_insert_with(Instant::now).ms_since() >= 1000 {
                held_print = None;
                if let (Ok(printer), Some(page)) = (&mut printer, &mut page) {
                    keys.reader.stop();
                    audio.follow(SoundState::default());
                    print(&mut board, &mut game, printer, page, &colours);
                    keys = Wheel::new(&cal);
                    last = Instant::now();
                    since = Instant::now();
                    meter = Meter::default();
                }
            }
        } else {
            held_print = None;
        }

        let t = Instant::now();
        // a picture takes a while, and the land of a new circuit longer: keys and speaker are served meanwhile
        game.draw_and(board.frame.pixels_mut(), &mut || {
            apx::service();
            keys.poll();
        });
        let drawn = t.us_since();
        if shown != game.colours() {
            shown = game.colours();
            game.palette(&mut colours);
            for (i, c) in colours.iter().enumerate() {
                p.set(i as u8, Rgb::new(c.0, c.1, c.2));
            }
            board.display.set_palette(&p);
            println!("PAGAILLE: circuit {shown}, land and picture in {} ms", drawn / 1000);
            last = Instant::now();
        } else {
            meter.draw += drawn as u64;
            meter.draw_most = meter.draw_most.max(drawn);
        }
        meter.polygons = meter.polygons.max(game.polygons());
        let t = Instant::now();
        board.display.present_and(&board.frame, &mut || keys.poll());
        meter.send += t.us_since() as u64;

        if since.ms_since() >= 5000 {
            let ms = since.ms_since();
            let n = meter.frames.max(1);
            let (blocks, dry) = sound::stats();
            let r = &game.race.racers[0];
            println!(
                "PAGAILLE: {:?}: {}.{} fps, longest {} ms; draw {} us (most {}), send {} us, up to {} polygons; sound {blocks} blocks, {dry} underruns; lap {} at {}, place {}, {} km/h",
                game.screen, n * 1000 / ms, n * 10_000 / ms % 10, meter.slowest, meter.draw / n as u64, meter.draw_most, meter.send / n as u64, meter.polygons, r.lap, r.at, r.place + 1, r.kmh()
            );
            meter = Meter::default();
            since = Instant::now();
        }
    }
}

/// Composes and prints the diploma, with a word on the screen before and after.
fn print(board: &mut Board, game: &mut Game, printer: &mut Printer, page: &mut Page, colours: &[palette::Rgb; 256]) {
    page.reset(diploma::LINES);
    game.land(board.frame.pixels_mut(), &mut apx::service);
    diploma::compose(game, board.frame.pixels(), colours, &mut |x, y, c| page.set(x, y, c));
    say(board, game, "IMPRESSION...", "déchire quand c'est fini");
    println!("PAGAILLE: diploma, {}% heated", page.heat_percent());
    let result = printer.print(page);
    println!("PAGAILLE: diploma {result:?}");
    let text = match result {
        Ok(_) => "À ENCADRER !",
        Err(PrintError::NoPaper) => "PLUS DE PAPIER",
        Err(PrintError::TooHot) => "TÊTE TROP CHAUDE",
        Err(_) => "IMPRIMANTE PAS PRÊTE",
    };
    say(board, game, text, "");
    let t = Instant::now();
    while t.ms_since() < 1500 || board.keys.held(Key::Print) {
        apx::service();
    }
}
fn say(board: &mut Board, game: &Game, a: &str, b: &str) {
    let px = board.frame.pixels_mut();
    raster::rect(px, 40, 90, 240, 56, hud::PANEL);
    game.fonts.centred(px, a, 160, 98, Letters::Big, hud::WHITE);
    game.fonts.centred(px, b, 160, 124, Letters::Small, hud::LIGHT);
    board.display.present(&board.frame);
    board.display.wait_idle();
}
