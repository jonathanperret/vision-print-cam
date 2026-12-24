//! Windup Post on the camera: keys, screen and speaker around the game in `core/`.
#![no_std]
#![forbid(unsafe_op_in_unsafe_fn)]

extern crate alloc;

use alloc::boxed::Box;
use apx::{
    Board,
    display::{Palette, Rgb},
    ladder::{Calibration, Decoder, KeySet, Rules, Wiring},
    multikeys, println,
    sound::{self, Note, Tone, Wave, note},
    time::Instant,
};
use windup_core::{BesideUp, Cue, Game, Held, STEPS, SoundState, palette::COLOURS};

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

fn cue(c: Cue) {
    match c {
        Cue::Bump => sound::play(EFFECT, Tone::new(Wave::Noise, 1500, 110).slide_to(200).volume(170)),
        Cue::Topple => sound::play(EFFECT, Tone::new(Wave::Triangle, 1300, 220).slide_to(300).volume(170)),
        Cue::Door => sound::play(EFFECT, Tone::new(Wave::Square, 300, 60).slide_to(620).volume(110)),
        Cue::Marble => sound::play(EFFECT, Tone::new(Wave::Triangle, 700, 80).slide_to(1700).volume(150)),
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

#[unsafe(no_mangle)]
pub extern "C" fn main() -> i32 {
    let mut board = Board::init();
    println!("WINDUP: build {}", apx::BUILD_ID);
    let mut p = Palette::black();
    for (i, c) in COLOURS.iter().enumerate() {
        p.set(i as u8, Rgb::new(c.0, c.1, c.2));
    }
    board.display.set_palette(&p);
    let mut game = Box::new(Game::new(apx::time::ticks() ^ 0x9e37_79b9));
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
                println!("WINDUP: power off");
                sound::stop_all();
                apx::power_off();
            }
        } else {
            held_power = None;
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
                "WINDUP: {}.{} fps, longest {slowest} ms; rules {} us, drawing {} us, up to {polygons} polygons; sound {blocks} blocks, {dry} underruns; {:?} at {} {}, riding {:?}, score {}",
                frames * 1000 / ms, frames * 10_000 / ms % 10, stepping / frames, drawing / frames, game.screen, game.x >> 16, game.y >> 16, game.riding, game.score
            );
            (frames, slowest, stepping, drawing, polygons) = (0, 0, 0, 0, 0);
            since = Instant::now();
        }
    }
}
