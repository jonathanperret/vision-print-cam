//! Calibrates the keys: asks for each of them, then for the pairs that the games tell apart by a few counts (UP with M, BACK, PRINT and DOWN), and keeps what they read in `/KEYS.CFG` on the card (`apx::ladder::PATH`), where the games find it. Then a page to try the keys, which
//! shows what a game finds with the calibration and what it found without. POWER held 3 s ends it at any time; nothing is written before the
//! last step.
#![no_std]
#![no_main]

extern crate alloc;

use alloc::{format, string::String, string::ToString, vec::Vec};
use apx::{
    Board, Frame, Key,
    card::{Card, CardError, Mode},
    display::{Idx, Palette, Rgb},
    keyicon::{self, Icon},
    ladder::{Calibration, Decoder, KeySet, MEASURED, PATH, PLAUSIBLE, PLAUSIBLE_TOGETHER16, Rules, Wiring},
    multikeys::{HeldKeys, next_reading},
    println,
    time::Instant,
};
use drive_core::{BesideUp, Held};
use embedded_graphics::{
    mono_font::{MonoFont, ascii::{FONT_6X10, FONT_9X15, FONT_10X20}},
    prelude::*,
    primitives::{Polyline, PrimitiveStyle, Rectangle, Triangle},
};

const BG: Idx = Idx(0);
const INK: Idx = Idx(1);
const TITLE: Idx = Idx(2);
const DIM: Idx = Idx(3);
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
/// Between two pictures of the bar. Sooner, the second waits for the first to be sent, and two readings in three are lost (measured in the emulator:
/// 54 readings a second at 15 ms, 164 at 20).
const DRAW_MS: u32 = 20;
/// The length of the full bar, in pixels.
const FULL: u32 = 196;
/// A pair that is not found this long after it is first pressed (some key down) is computed from the single keys, and the last page says so.
const PAIR_MS: u32 = 30_000;

const SINGLE: [Key; 6] = [Key::Up, Key::Down, Key::Back, Key::M, Key::Print, Key::Shutter];
const WITH_UP: [Key; 4] = [Key::M, Key::Back, Key::Print, Key::Down];
/// UP with PRINT is kept only if it stays this far above UP with M, and UP with DOWN if it does above those and below UP alone, in sums of four readings, which is what the games look at: one count. Else a game
/// would turn when PRINT is pressed, or brake for nothing. On the first camera the two overlap; on the second, 126 and 128, with a 127 now and then.
const CLEAR: u16 = 4;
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

/// The keys as the driving games read them, for the log.
struct Reads {
    decoder: Decoder,
    beside: BesideUp,
    held: u8,
}
impl Reads {
    fn new(cal: &Calibration) -> Self {
        let up = |key| cal.value16(KeySet::UP.with(key));
        let beside = BesideUp::calibrated(up(KeySet::NONE), up(KeySet::BACK), up(KeySet::M), up(KeySet::SHUTTER), cal.up_print16(), cal.up_down16());
        Reads { decoder: Decoder::new(cal, KeySet::ALL, 2, Rules::DEFAULT), beside, held: 0 }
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
    }
}

/// An arrow at the edge of the screen, towards where the key is on the camera (positions from emu/web/style.css, which has them from a picture
/// of it): the lowest keys are level with the screen's lower edge, SHUTTER is on top, 69 degrees up from
/// its right corner (emu/web/camera.png: 148 to the right and 389 up from the arrow's tip). An outline, or full for a key that is
/// held: no two colours to tell apart.
fn arrow(f: &mut Frame, key: Key, full: bool) {
    // the tip, then round the arrow, back to the tip
    let side = |left: bool, y: i32| {
        [(2, 0), (24, -14), (24, -5), (46, -5), (46, 5), (24, 5), (24, 14), (2, 0)].map(|(x, dy)| Point::new(if left { x } else { 319 - x }, y + dy))
    };
    let p = match key {
        Key::Up => side(true, 62),
        Key::Down => side(true, 150),
        Key::Power => side(true, 225),
        Key::Back => side(false, 62),
        Key::M => side(false, 150),
        Key::Print => side(false, 225),
        Key::Shutter => [(312, 2), (291, 18), (300, 21), (293, 38), (302, 41), (309, 24), (317, 28), (312, 2)].map(|(x, y)| Point::new(x, y)),
    };
    if full {
        for t in [[p[0], p[1], p[6]], [p[2], p[3], p[4]], [p[2], p[4], p[5]]] {
            let _ = Triangle::new(t[0], t[1], t[2]).into_styled(PrimitiveStyle::with_fill(TITLE)).draw(f);
        }
    }
    let _ = Polyline::new(&p).into_styled(PrimitiveStyle::with_stroke(TITLE, 2)).draw(f);
}

/// The arrows as pictures, outline and full: drawing one takes long enough to be felt.
struct Arrows([[Vec<u8>; 2]; 7]);
impl Arrows {
    /// Left, top, width and height.
    fn place(key: Key) -> (usize, usize, usize, usize) {
        match key {
            Key::Up => (0, 46, 49, 32),
            Key::Down => (0, 134, 49, 32),
            Key::Power => (0, 208, 49, 32),
            Key::Back => (271, 46, 49, 32),
            Key::M => (271, 134, 49, 32),
            Key::Print => (271, 208, 49, 32),
            Key::Shutter => (286, 0, 34, 45),
        }
    }
    /// Uses the frame.
    fn new(f: &mut Frame) -> Arrows {
        Arrows(Key::ALL.map(|key| {
            [false, true].map(|full| {
                let _ = f.clear(BG);
                arrow(f, key, full);
                let (x, y, w, h) = Self::place(key);
                (y..y + h).flat_map(|y| f.pixels()[y * 320 + x..][..w].to_vec()).collect()
            })
        }))
    }
    fn put(&self, f: &mut Frame, key: Key, full: bool) {
        let (x, y, w, h) = Self::place(key);
        for (row, line) in self.0[key as usize][full as usize].chunks(w).enumerate().take(h) {
            f.pixels_mut()[(y + row) * 320 + x..][..w].copy_from_slice(line);
        }
    }
}
/// Empties these rows between the arrows.
fn empty(f: &mut Frame, rows: core::ops::Range<usize>) {
    for y in rows {
        f.pixels_mut()[y * 320 + 50..y * 320 + 270].fill(BG.0);
    }
}

/// A key's mean, in sixteenths, and the lowest and highest sum of four readings one after the other.
struct Reading {
    mean: u16,
    low4: u16,
    high4: u16,
}

struct App {
    board: Board,
    last: Instant,
    /// What the key of the step before reads.
    before: u16,
    arrows: Arrows,
    /// Readings taken while a picture was made, the oldest first.
    waiting: Vec<u16>,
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
            if !self.waiting.is_empty() {
                return self.waiting.remove(0);
            }
            if let Some(v) = next_reading(&mut self.last, &self.board.keys) {
                return v;
            }
        }
    }
    /// Sends the picture; the readings go on meanwhile.
    fn show(&mut self) {
        let App { board, last, waiting, .. } = self;
        board.display.present_and(&board.frame, &mut || {
            if let Some(v) = next_reading(last, &board.keys) {
                waiting.push(v);
            }
        });
    }
    /// Only the bar, grown to `done`.
    fn grow(&mut self, done: u32) {
        let _ = Rectangle::new(Point::new(62, 145), Size::new(done, 10)).into_styled(PrimitiveStyle::with_fill(TITLE)).draw(&mut self.board.frame);
        self.show();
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
            self.arrows.put(f, key, done > 0);
        }
        let _ = Rectangle::new(Point::new(60, 143), Size::new(200, 14)).into_styled(PrimitiveStyle::with_stroke(DIM, 1)).draw(f);
        let _ = Rectangle::new(Point::new(62, 145), Size::new(done, 10)).into_styled(PrimitiveStyle::with_fill(TITLE)).draw(f);
        centred(f, foot, 186, &FONT_9X15, INK_ICON);
        centred(f, "HOLD ⏻ 3 S: LEAVE, NOTHING SAVED", 222, &FONT_6X10, DIM_ICON);
        self.show();
    }

    /// What the keys of this step read, in sixteenths: the mean of one second. `expected` and `tolerance` in sixteenths too. `None` if the
    /// value never came near in `within` ms.
    fn measure(&mut self, step: usize, keys: KeySet, expected: u16, tolerance: u16, within: Option<u32>) -> Option<Reading> {
        let head = if keys.count() > 1 { "HOLD BOTH" } else { "HOLD" };
        self.ask(step, head, keys, "", 0);
        let mut pressed: Option<Instant> = None;
        // the key of the step before may still be down: its value is far from the one asked for, so it cannot be recorded, and nothing is said of it
        let mut left = false;
        let (mut window, mut n) = ([0u16; WINDOW], 0usize);
        // since when the reading is steady and likely; then sum, count, lowest and highest of the recording
        let mut steady: Option<Instant> = None;
        let (mut sum, mut count, mut low, mut high) = (0u32, 0u32, u16::MAX, 0u16);
        let (mut low4, mut high4) = (u16::MAX, 0u16);
        let (mut drawn, mut shown) = (Instant::now(), (0, false));
        loop {
            let raw = self.reading();
            window[n % WINDOW] = raw;
            n += 1;
            left |= n >= WINDOW && raw.abs_diff(self.before) > 4;
            if left && raw <= IDLE {
                pressed.get_or_insert_with(Instant::now);
            }
            let (lo, hi) = window.iter().fold((u16::MAX, 0), |(l, h), &v| (l.min(v), h.max(v)));
            let still = n >= WINDOW && hi <= IDLE && hi - lo <= STEADY;
            let mean16 = window.iter().map(|&v| v as u32).sum::<u32>() * 16 / WINDOW as u32;
            let likely = mean16.abs_diff(expected as u32) <= tolerance as u32;
            if !still || !likely {
                steady = None;
                (sum, count, low, high) = (0, 0, u16::MAX, 0);
                (low4, high4) = (u16::MAX, 0);
            } else if steady.get_or_insert_with(Instant::now).ms_since() >= SETTLE_MS {
                sum += raw as u32;
                count += 1;
                (low, high) = (low.min(raw), high.max(raw));
                let four = (1..=4).map(|i| window[(n - i) % WINDOW]).sum::<u16>();
                (low4, high4) = (low4.min(four), high4.max(four));
            }
            let ms = steady.map_or(0, |t| t.ms_since());
            if ms >= SETTLE_MS + RECORD_MS && count > 0 {
                let mean = ((sum * 16 + count / 2) / count) as u16;
                println!("KC {} = {} ({low} to {high}, {count} readings; expected {})", plain(keys), tenths(mean), tenths(expected));
                self.before = (mean + 8) / 16;
                if step + 1 == STEPS {
                    // it stays while the card is written
                    self.ask(step, head, keys, "SAVING...", FULL);
                }
                return Some(Reading { mean, low4, high4 });
            }
            if within.is_some_and(|w| pressed.is_some_and(|t| t.ms_since() > w)) && steady.is_none() {
                println!("KC {} not found: last {}, expected {}", plain(keys), tenths(mean16 as u16), tenths(expected));
                return None;
            }
            // redrawn when something changes, the bar as it grows
            let odd = left && still && !likely;
            let now = ((ms * FULL / (SETTLE_MS + RECORD_MS)).min(FULL), odd);
            if now != shown && drawn.ms_since() >= DRAW_MS {
                let same = now.0 > shown.0 && shown.0 > 0 && now.1 == shown.1;
                (drawn, shown) = (Instant::now(), now);
                if same {
                    self.grow(now.0);
                    continue;
                }
                let foot = match (odd, ms > 0, keys.count() > 1) {
                    (true, _, true) => format!("PRESS BOTH FIRMLY ({})", tenths(mean16 as u16)),
                    (true, _, false) => format!("ANOTHER KEY? ({})", tenths(mean16 as u16)),
                    (_, true, _) => "KEEP HOLDING".into(),
                    _ => String::new(),
                };
                self.ask(step, head, keys, &foot, now.0);
            }
        }
    }

    /// And what became of the pairs.
    fn calibrate(&mut self) -> (Calibration, [Pair; WITH_UP.len()]) {
        let mut single = MEASURED.map(|v| v * 16);
        let mut up_low = 0;
        for (step, key) in SINGLE.into_iter().enumerate() {
            let i = key as usize;
            // without a time limit there is always a value
            if let Some(r) = self.measure(step, KeySet::of(key), MEASURED[i] * 16, PLAUSIBLE * 16, None) {
                single[i] = r.mean;
                if key == Key::Up {
                    up_low = r.low4;
                }
            }
        }
        let computed = Calibration::new16(single, Wiring::OwnResistors);
        let (mut cal, mut measured) = (computed, [Pair::Computed; WITH_UP.len()]);
        let mut highest = None;
        for (i, key) in WITH_UP.into_iter().enumerate() {
            let keys = KeySet::UP.with(KeySet::of(key));
            // UP alone is 2 counts above UP with DOWN, and UP with PRINT 3 below: neither may be taken for it
            let tolerance = if key == Key::Down { 19 } else { PLAUSIBLE_TOGETHER16 };
            let Some(r) = self.measure(SINGLE.len() + i, keys, computed.value16(keys), tolerance, Some(PAIR_MS)) else { continue };
            // PRINT and DOWN are close to what was measured below them, and DOWN to UP alone
            if matches!(key, Key::Print | Key::Down) {
                let Some(below) = highest else { continue }; // nothing to compare it with: as if not measured
                if r.low4 < below + CLEAR || r.high4 + CLEAR > up_low {
                    println!("KC {} is not clear of the others: not kept", plain(keys));
                    measured[i] = Pair::Unclear;
                    highest = highest.map(|h: u16| h.max(r.high4));
                    continue;
                }
            }
            if key != Key::Back {
                highest = Some(r.high4);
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
    for shades in [INK_ICON, TITLE_ICON, DIM_ICON] {
        keyicon::palette_shades(&mut p, shades[0].0, BG.0, shades[2].0);
    }
    board.display.set_palette(&p);
    let arrows = Arrows::new(&mut board.frame);
    let mut app = App { board, arrows, last: Instant::now(), before: 1023, waiting: Vec::with_capacity(32) };

    let (cal, measured) = app.calibrate();
    let from = Instant::now();
    let saved = save(&cal);
    println!("KC saved: {saved:?} in {} ms", from.ms_since());
    for line in cal.to_string().lines() {
        println!("KC {line}");
    }

    // what is shown is found with `HeldKeys`, which tells the most apart; the log has the driving games' way too, and theirs without the calibration
    let mut keys = HeldKeys::new(&cal);
    let (mut with, mut without) = (Reads::new(&cal), Reads::new(&Calibration::FIRST_CAMERA));
    let message = match saved {
        Ok(()) if measured.contains(&Pair::Computed) => "SAVED".into(),
        Ok(()) => "SAVED ON THE CARD".into(),
        Err(CardError::NoCard) => "NOT SAVED: NO CARD".into(),
        Err(e) => format!("NOT SAVED: {e:?}"),
    };
    // what a pair's step has to be told of
    let notes: Vec<String> = WITH_UP.into_iter().zip(measured).filter_map(|(key, m)| {
        let pair = format!("{} + {}", Icon::from(Key::Up).marker(), Icon::from(key).marker());
        match m {
            Pair::Measured => None,
            Pair::Computed => Some(format!("{pair} NOT MEASURED")),
            Pair::Unclear => Some(format!("{pair} CANNOT BE TOLD APART")),
        }
    }).collect();
    app.wait_idle();
    let f = &mut app.board.frame;
    let _ = f.clear(BG);
    text(f, &message, 10, 8, &FONT_9X15, if saved.is_ok() { DIM_ICON } else { INK_ICON });
    centred(f, "TRY THE KEYS,", 52, &FONT_9X15, INK_ICON);
    centred(f, "ALSO SEVERAL TOGETHER", 68, &FONT_9X15, INK_ICON);
    for (i, note) in notes.iter().enumerate() {
        centred(f, note, 164 + 14 * i as i32, &FONT_6X10, INK_ICON);
    }
    centred(f, "HOLD ⏻ 3 S: LEAVE", 224, &FONT_6X10, DIM_ICON);
    for key in Key::ALL {
        app.arrows.put(f, key, false);
    }
    app.board.display.present(&app.board.frame);

    // Only what changes is drawn, and the arrows are sent first: a whole picture takes a fifth of a second.
    let (mut arrows, mut named, mut number) = (KeySet::NONE, KeySet::NONE, 0);
    let (mut numbered, mut logged) = (Instant::now(), None);
    loop {
        apx::service();
        while app.board.keys.next_event().is_some() {}
        if app.board.quit_asked() {
            apx::exit();
        }
        let found = keys.read();
        let raw = keys.raw();
        if let Some(v) = next_reading(&mut app.last, &app.board.keys) {
            with.feed(v);
            without.feed(v);
        }
        let f = &mut app.board.frame;
        if found != arrows {
            for key in Key::ALL.into_iter().filter(|&k| found.held(k) != arrows.held(k)) {
                app.arrows.put(f, key, found.held(key));
            }
            arrows = found;
            app.board.display.present(&app.board.frame);
        } else if found != named {
            named = found;
            // three names are too wide for one line: icons alone then
            let what = match found.count() {
                0 => String::new(),
                1 | 2 => names(found),
                _ => Key::ALL.into_iter().filter(|&k| found.held(k)).map(|k| format!("{} ", Icon::from(k).marker())).collect(),
            };
            empty(f, 104..132);
            centred(f, what.trim_end(), 108, &FONT_10X20, TITLE_ICON);
            app.board.display.present(&app.board.frame);
        } else if raw != number && numbered.ms_since() >= 100 {
            (number, numbered) = (raw, Instant::now());
            empty(f, 140..158);
            centred(f, &format!("{raw}"), 142, &FONT_9X15, DIM_ICON);
            app.board.display.present(&app.board.frame);
        }
        let now = (with.held, found.0, without.held);
        if logged != Some(now) {
            logged = Some(now);
            println!("KC try {raw}: {}; doom {}; without calibration {}", plain(KeySet(now.0)), plain(KeySet(now.1)), plain(KeySet(now.2)));
        }
    }
}
