//! Calibrates the keys: asks for each of them, then for the pairs that the games tell apart by a few counts (UP with M, with BACK, with PRINT), and keeps what they read in `/KEYS.CFG` on the card (`apx::ladder::PATH`), where the games find it. Then a page to try the keys, which
//! shows what a game finds with the calibration and what it found without. POWER held 3 s ends it at any time; nothing is written before the
//! last step.
#![no_std]
#![no_main]

extern crate alloc;

use alloc::{format, string::String, string::ToString};
use apx::{
    Board, Frame, Key,
    card::{Card, CardError, Mode},
    display::{Idx, Palette, Rgb},
    keyicon::{self, Icon},
    ladder::{Calibration, Decoder, KeySet, MEASURED, PATH, PLAUSIBLE, PLAUSIBLE_TOGETHER16, Rules, Wiring},
    multikeys::next_reading,
    println,
    time::Instant,
    together::{BURST, Together},
};
use drive_core::{BesideUp, Held};
use embedded_graphics::{
    mono_font::{MonoFont, ascii::{FONT_6X10, FONT_9X15, FONT_10X20}},
    prelude::*,
    primitives::{Line, PrimitiveStyle, Rectangle, Triangle},
};

const BG: Idx = Idx(0);
const INK: Idx = Idx(1);
const TITLE: Idx = Idx(2);
const DIM: Idx = Idx(3);
const BAR: Idx = Idx(4);
/// Two shades from the background to each colour of text, for the keys' icons.
const INK_ICON: keyicon::Shades<Idx> = [Idx(5), Idx(6), INK];
const TITLE_ICON: keyicon::Shades<Idx> = [Idx(7), Idx(8), TITLE];
const DIM_ICON: keyicon::Shades<Idx> = [Idx(9), Idx(10), DIM];

/// Above this no key is down (DOWN, the highest, reads 914).
const IDLE: u16 = 980;
/// Readings looked at to say that the finger is steady (about 0.1 s), and how far apart they may be.
const WINDOW: usize = 16;
const STEADY: u16 = 8;
const SETTLE_MS: u32 = 300;
const RECORD_MS: u32 = 1000;
/// A pair that is not found this long after it is first pressed (some key down) is computed from the single keys, and the last page says so.
const PAIR_MS: u32 = 30_000;

const SINGLE: [Key; 6] = [Key::Up, Key::Down, Key::Back, Key::M, Key::Print, Key::Shutter];
const WITH_UP: [Key; 3] = [Key::M, Key::Back, Key::Print];
/// UP with PRINT is kept only if its lowest reading is this far above the highest of UP with M, 2 counts apart: else a game would turn when PRINT is
/// pressed. On the first camera the two overlap.
const CLEAR: u16 = 2;
const STEPS: usize = SINGLE.len() + WITH_UP.len();

/// The key's icon and name; M's icon says it all.
fn label(key: Key) -> String {
    let icon = Icon::from(key);
    if icon == Icon::M { String::from(icon.marker()) } else { format!("{} {}", icon.marker(), key.name()) }
}
fn names(keys: KeySet) -> String {
    let mut s = String::new();
    for key in Key::ALL.into_iter().filter(|&k| keys.held(k)) {
        if !s.is_empty() {
            s += " + ";
        }
        s += &label(key);
    }
    if s.is_empty() { "-".into() } else { s }
}
fn tenths(v16: u16) -> String {
    let t = (v16 as u32 * 10 + 8) / 16;
    format!("{}.{}", t / 10, t % 10)
}

/// The keys as the driving games read them.
struct Reads {
    decoder: Decoder,
    beside: BesideUp,
    held: u8,
    /// As DOOM reads them.
    together: Together,
    burst: [u16; BURST],
    n: usize,
}
impl Reads {
    fn new(cal: &Calibration) -> Self {
        let up = |key| cal.value16(KeySet::UP.with(key));
        let beside = BesideUp::calibrated(up(KeySet::NONE), up(KeySet::BACK), up(KeySet::M), up(KeySet::SHUTTER), cal.up_print16());
        Reads { decoder: Decoder::new(cal, KeySet::ALL, 2, Rules::DEFAULT), beside, held: 0, together: Together::new(cal), burst: [0; BURST], n: 0 }
    }
    fn feed(&mut self, raw: u16) {
        self.decoder.feed(raw);
        let set = self.decoder.keys();
        self.held = if set.has(KeySet::UP) && !set.has(KeySet::POWER) {
            Held::UP | self.beside.reading(raw, self.held)
        } else {
            self.beside.release();
            set.0
        };
        self.burst[self.n] = raw;
        self.n = (self.n + 1) % BURST;
        if self.n == 0 {
            self.together.feed(self.burst);
        }
    }
}

/// An arrow at the edge of the screen, towards where the key is on the camera (positions from emu/web/style.css, which has them from a picture
/// of it): the lowest keys are level with the screen's lower edge, SHUTTER is on top, 69 degrees up from
/// its right corner (emu/web/camera.png: 148 to the right and 389 up from the arrow's tip).
fn arrow(f: &mut Frame, key: Key, colour: Idx) {
    let fill = PrimitiveStyle::with_fill(colour);
    let (left, y) = match key {
        Key::Up => (true, 62),
        Key::Down => (true, 150),
        Key::Power => (true, 225),
        Key::Back => (false, 62),
        Key::M => (false, 150),
        Key::Print => (false, 225),
        Key::Shutter => {
            let _ = Triangle::new(Point::new(312, 2), Point::new(291, 18), Point::new(317, 28)).into_styled(fill).draw(f);
            let _ = Line::new(Point::new(304, 22), Point::new(296, 45)).into_styled(PrimitiveStyle::with_stroke(colour, 11)).draw(f);
            return;
        }
    };
    // drawn for the left, and mirrored
    let x = |x: i32| if left { x } else { 319 - x };
    let _ = Triangle::new(Point::new(x(2), y), Point::new(x(24), y - 14), Point::new(x(24), y + 14)).into_styled(fill).draw(f);
    let _ = Rectangle::with_corners(Point::new(x(24), y - 5), Point::new(x(46), y + 5)).into_styled(fill).draw(f);
}

/// A key's mean, in sixteenths, and its lowest and highest reading.
struct Reading {
    mean: u16,
    low: u16,
    high: u16,
}

struct App {
    board: Board,
    last: Instant,
}

impl App {
    /// The next reading, every 6 ms. Ends the program when POWER is held for 3 s.
    fn reading(&mut self) -> u16 {
        loop {
            apx::service();
            while self.board.keys.next_event().is_some() {}
            if self.board.quit_asked() {
                apx::exit();
            }
            if let Some(v) = next_reading(&mut self.last, &self.board.keys) {
                return v;
            }
        }
    }
    fn wait_idle(&mut self) {
        let mut quiet = 0;
        while quiet < 30 {
            quiet = if self.reading() > IDLE { quiet + 1 } else { 0 };
        }
    }
    fn ask(&mut self, step: usize, head: &str, keys: KeySet, foot: &str, done: u32) {
        let what = if keys.is_empty() { String::new() } else { names(keys) };
        let f = &mut self.board.frame;
        let _ = f.clear(BG);
        text(f, &format!("KEY CALIBRATION  {}/{STEPS}", step + 1), 10, 8, &FONT_9X15, DIM_ICON);
        centred(f, head, 62, &FONT_9X15, INK_ICON);
        centred(f, &what, 98, &FONT_10X20, TITLE_ICON);
        for key in Key::ALL.into_iter().filter(|&k| keys.held(k)) {
            arrow(f, key, if done > 0 { BAR } else { TITLE });
        }
        let _ = Rectangle::new(Point::new(60, 143), Size::new(200, 14)).into_styled(PrimitiveStyle::with_stroke(DIM, 1)).draw(f);
        let _ = Rectangle::new(Point::new(62, 145), Size::new(196 * done.min(100) / 100, 10)).into_styled(PrimitiveStyle::with_fill(BAR)).draw(f);
        centred(f, foot, 186, &FONT_9X15, INK_ICON);
        centred(f, "HOLD ⏻ 3 S: LEAVE, NOTHING SAVED", 222, &FONT_6X10, DIM_ICON);
        self.board.display.present(&self.board.frame);
    }

    /// What the keys of this step read, in sixteenths: the mean of one second. `expected` and `tolerance` in sixteenths too. `None` if the
    /// value never came near in `within` ms.
    fn measure(&mut self, step: usize, keys: KeySet, expected: u16, tolerance: u16, within: Option<u32>) -> Option<Reading> {
        // the full bar of the step before is seen for a moment
        let done = Instant::now();
        while step > 0 && done.ms_since() < 250 {
            self.reading();
        }
        self.ask(step, "LET GO OF EVERY KEY", KeySet::NONE, "", 0);
        self.wait_idle();
        let head = if keys.count() > 1 { "HOLD BOTH" } else { "HOLD" };
        self.ask(step, head, keys, "", 0);
        let mut pressed: Option<Instant> = None;
        let (mut window, mut n) = ([0u16; WINDOW], 0usize);
        // since when the reading is steady and likely; then sum, count, lowest and highest of the recording
        let mut steady: Option<Instant> = None;
        let (mut sum, mut count, mut low, mut high) = (0u32, 0u32, u16::MAX, 0u16);
        let (mut drawn, mut shown) = (Instant::now(), (0, false));
        loop {
            let raw = self.reading();
            window[n % WINDOW] = raw;
            n += 1;
            if raw <= IDLE {
                pressed.get_or_insert_with(Instant::now);
            }
            let (lo, hi) = window.iter().fold((u16::MAX, 0), |(l, h), &v| (l.min(v), h.max(v)));
            let still = n >= WINDOW && hi <= IDLE && hi - lo <= STEADY;
            let mean16 = window.iter().map(|&v| v as u32).sum::<u32>() * 16 / WINDOW as u32;
            let likely = mean16.abs_diff(expected as u32) <= tolerance as u32;
            if !still || !likely {
                steady = None;
                (sum, count, low, high) = (0, 0, u16::MAX, 0);
            } else if steady.get_or_insert_with(Instant::now).ms_since() >= SETTLE_MS {
                sum += raw as u32;
                count += 1;
                (low, high) = (low.min(raw), high.max(raw));
            }
            let ms = steady.map_or(0, |t| t.ms_since());
            if ms >= SETTLE_MS + RECORD_MS && count > 0 {
                let mean = ((sum * 16 + count / 2) / count) as u16;
                println!("KC {} = {} ({low} to {high}, {count} readings; expected {})", plain(keys), tenths(mean), tenths(expected));
                // the full bar; it stays while the card is written after the last step
                self.ask(step, head, keys, if step + 1 == STEPS { "SAVING..." } else { "DONE" }, 100);
                return Some(Reading { mean, low, high });
            }
            if within.is_some_and(|w| pressed.is_some_and(|t| t.ms_since() > w)) && steady.is_none() {
                println!("KC {} not found: last {}, expected {}", plain(keys), tenths(mean16 as u16), tenths(expected));
                return None;
            }
            // redrawn only when something changes: each picture takes some readings' time
            let odd = still && !likely;
            let now = (ms * 100 / (SETTLE_MS + RECORD_MS) / 10, odd);
            if now != shown && drawn.ms_since() > 80 {
                (drawn, shown) = (Instant::now(), now);
                let foot = match (odd, ms > 0, keys.count() > 1) {
                    (true, _, true) => format!("PRESS BOTH FIRMLY ({})", tenths(mean16 as u16)),
                    (true, _, false) => format!("ANOTHER KEY? ({})", tenths(mean16 as u16)),
                    (_, true, _) => "KEEP HOLDING".into(),
                    _ => String::new(),
                };
                self.ask(step, head, keys, &foot, now.0 * 10);
            }
        }
    }

    /// And what became of the pairs.
    fn calibrate(&mut self) -> (Calibration, [Pair; WITH_UP.len()]) {
        let mut single = MEASURED.map(|v| v * 16);
        for (step, key) in SINGLE.into_iter().enumerate() {
            let i = key as usize;
            // without a time limit there is always a value
            single[i] = self.measure(step, KeySet::of(key), MEASURED[i] * 16, PLAUSIBLE * 16, None).map_or(single[i], |r| r.mean);
        }
        let computed = Calibration::new16(single, Wiring::OwnResistors);
        let (mut cal, mut measured) = (computed, [Pair::Computed; WITH_UP.len()]);
        let mut m_high = None;
        for (i, key) in WITH_UP.into_iter().enumerate() {
            let keys = KeySet::UP.with(KeySet::of(key));
            let Some(r) = self.measure(SINGLE.len() + i, keys, computed.value16(keys), PLAUSIBLE_TOGETHER16, Some(PAIR_MS)) else { continue };
            if key == Key::M {
                m_high = Some(r.high);
            }
            if key == Key::Print && m_high.is_none_or(|m| r.low < m + CLEAR) {
                println!("KC UP+PRINT is not clear of UP+M: not kept");
                measured[i] = Pair::Unclear;
                continue;
            }
            cal = cal.with_measured16(keys, r.mean);
            measured[i] = Pair::Measured;
        }
        (cal, measured)
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Pair {
    Measured,
    Computed,
    /// Measured, and too near another: not in the file.
    Unclear,
}

/// For the log, which has no icons.
fn plain(keys: KeySet) -> String {
    let mut s = String::new();
    for key in Key::ALL.into_iter().filter(|&k| keys.held(k)) {
        if !s.is_empty() {
            s += "+";
        }
        s += key.name();
    }
    if s.is_empty() { "nothing".into() } else { s }
}

fn save(cal: &Calibration) -> Result<(), CardError> {
    let card = Card::mount()?;
    let mut f = card.open_with(PATH, Mode::Replace)?;
    f.write(cal.to_string().as_bytes())?;
    f.close()?;
    card.unmount()
}

fn text(f: &mut Frame, s: &str, x: i32, y: i32, font: &MonoFont<'_>, shades: keyicon::Shades<Idx>) {
    keyicon::text_shaded(f, s, Point::new(x, y), font, shades);
}
fn centred(f: &mut Frame, s: &str, y: i32, font: &MonoFont<'_>, shades: keyicon::Shades<Idx>) {
    keyicon::text_center_shaded(f, s, 160, y, font, shades);
}

#[unsafe(no_mangle)]
pub extern "C" fn main() -> i32 {
    let mut board = Board::init();
    println!("keycal {}", apx::BUILD_ID);
    let mut p = Palette::black();
    p.set(1, Rgb::new(232, 236, 242));
    p.set(2, Rgb::new(250, 212, 72));
    p.set(3, Rgb::new(140, 150, 170));
    p.set(4, Rgb::new(90, 214, 120));
    for shades in [INK_ICON, TITLE_ICON, DIM_ICON] {
        keyicon::palette_shades(&mut p, shades[0].0, BG.0, shades[2].0);
    }
    board.display.set_palette(&p);
    let mut app = App { board, last: Instant::now() };

    let (cal, measured) = app.calibrate();
    let from = Instant::now();
    let saved = save(&cal);
    println!("KC saved: {saved:?} in {} ms", from.ms_since());
    for line in cal.to_string().lines() {
        println!("KC {line}");
    }

    let usual = Calibration::FIRST_CAMERA;
    let (mut with, mut without) = (Reads::new(&cal), Reads::new(&usual));
    let message = match saved {
        Ok(()) if measured.contains(&Pair::Computed) => "SAVED, NOT ALL MEASURED".into(),
        Ok(()) => "SAVED ON THE CARD".into(),
        Err(CardError::NoCard) => "NOT SAVED: NO CARD".into(),
        Err(e) => format!("NOT SAVED: {e:?}"),
    };
    let up_and = |key: Key| KeySet::UP.with(KeySet::of(key));
    let rows = SINGLE.map(KeySet::of).into_iter().chain(WITH_UP.map(up_and));
    let mut drawn = Instant::now();
    let mut shown = None;
    app.wait_idle();
    loop {
        let raw = app.reading();
        with.feed(raw);
        without.feed(raw);
        let now = (with.held, with.together.keys().0, without.held);
        if shown == Some(now) && drawn.ms_since() < 300 {
            continue;
        }
        if shown != Some(now) {
            println!("KC try {raw}: {}; doom {}; without calibration {}", plain(KeySet(now.0)), plain(KeySet(now.1)), plain(KeySet(now.2)));
        }
        (shown, drawn) = (Some(now), Instant::now());
        let f = &mut app.board.frame;
        let _ = f.clear(BG);
        text(f, &message, 10, 6, &FONT_10X20, if saved.is_ok() { TITLE_ICON } else { INK_ICON });
        text(f, "THIS CAMERA (FIRST CAMERA)", 10, 30, &FONT_6X10, DIM_ICON);
        for (i, keys) in rows.clone().enumerate() {
            // a pair that was not measured, or is too near another, is marked
            let mark = match i.checked_sub(SINGLE.len()).map(|i| measured[i]) {
                Some(Pair::Computed) => "?",
                Some(Pair::Unclear) => "x",
                _ => "",
            };
            let line = format!("{:<6}({})", format!("{}{mark}", tenths(cal.value16(keys))), tenths(usual.value16(keys)));
            let (x, y) = (10 + 150 * (i as i32 / 5), 43 + 14 * (i as i32 % 5));
            // the pairs as icons alone, there is no room for their names
            let name = if keys.count() > 1 { Key::ALL.into_iter().filter(|&k| keys.held(k)).map(|k| Icon::from(k).marker()).collect() } else { names(keys) };
            text(f, &name, x, y, &FONT_6X10, INK_ICON);
            text(f, &line, x + 64, y, &FONT_6X10, INK_ICON);
        }
        text(f, &format!("TRY THE KEYS, SEVERAL TOGETHER TOO      {raw}"), 10, 118, &FONT_6X10, DIM_ICON);
        text(f, "FOUND BY THE DRIVING GAMES (TWO KEYS AT MOST)", 10, 132, &FONT_6X10, DIM_ICON);
        text(f, &names(KeySet(with.held)), 10, 143, &FONT_9X15, TITLE_ICON);
        text(f, "FOUND BY DOOM", 10, 163, &FONT_6X10, DIM_ICON);
        text(f, &names(with.together.keys()), 10, 174, &FONT_9X15, TITLE_ICON);
        text(f, "DRIVING GAMES WITHOUT CALIBRATION", 10, 194, &FONT_6X10, DIM_ICON);
        text(f, &names(KeySet(without.held)), 10, 205, &FONT_9X15, INK_ICON);
        text(f, "HOLD ⏻ 3 S: LEAVE", 10, 226, &FONT_6X10, DIM_ICON);
        app.board.display.present(&app.board.frame);
    }
}
