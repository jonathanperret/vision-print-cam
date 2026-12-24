//! Measures what the key ladder reads when several keys are held together, which nobody has read on this camera yet (`re/keys/README.md`).
//!
//! It asks for one thing at a time ("HOLD UP + BACK"), waits until something is pressed, gives the fingers 1.5 s to settle, then
//! records for one second. At the end: the table, on the screen and in the log (`tools/apxd.py logs`), which wiring it fits, and a live
//! page to try the decoder. SHUTTER there writes the table to the log again. POWER is never asked for; held 3 s at any time it turns
//! the camera off. Nothing but the screen, the keys and the USB link is used.
#![no_std]
#![no_main]

extern crate alloc;

use alloc::{format, string::String, vec, vec::Vec};
use apx::{
    Board, Frame, Key,
    display::{Idx, Palette, Rgb},
    keyicon::{self, Icon},
    ladder::{Calibration, Decoder, KeySet, Rules, Wiring},
    multikeys::next_reading,
    println,
    time::Instant,
};
use embedded_graphics::{
    mono_font::{MonoFont, MonoTextStyle, ascii::{FONT_6X10, FONT_9X15, FONT_10X20}},
    prelude::*,
    primitives::{PrimitiveStyle, Rectangle},
    text::{Alignment, Text},
};

const BG: Idx = Idx(0);
const INK: Idx = Idx(1);
const TITLE: Idx = Idx(2);
const DIM: Idx = Idx(3);
const BAR: Idx = Idx(4);
/// The keys' icons: two shades from the background to the colour of the letters they go with.
const TITLE_ICON: keyicon::Shades<Idx> = [Idx(5), Idx(6), TITLE];
const DIM_ICON: keyicon::Shades<Idx> = [Idx(7), Idx(8), DIM];

/// Above this no key is down (DOWN, the highest, reads 916).
const IDLE: u16 = 980;
const SETTLE_MS: u32 = 1500;
const RECORD_MS: u32 = 1000;
/// A recording that moves more than this is taken once more: a finger slipped.
const SLIPPED: u16 = 24;

const KEYS: [Key; 6] = [Key::Up, Key::Shutter, Key::Back, Key::M, Key::Print, Key::Down];

fn name(set: KeySet) -> String {
    let mut s = String::new();
    for k in KEYS.iter().chain([Key::Power].iter()) {
        if set.held(*k) {
            if !s.is_empty() {
                s += "+";
            }
            s += k.name();
        }
    }
    if s.is_empty() { "NOTHING".into() } else { s }
}

/// The names with each key's icon before it, for the screen; M's icon says it all.
fn marked(names: &str) -> String {
    let mut s = String::new();
    for (i, k) in names.split('+').enumerate() {
        if i > 0 {
            s += " + ";
        }
        if let Some(icon) = KEYS.iter().chain([Key::Power].iter()).find(|key| key.name() == k).map(|&key| Icon::from(key)) {
            s.push(icon.marker());
            if icon == Icon::M {
                continue;
            }
            s += " ";
        }
        s += k;
    }
    s
}

/// What to ask for: nothing, the six keys, their fifteen pairs, three triples.
fn steps() -> Vec<KeySet> {
    let mut v = vec![KeySet::NONE];
    v.extend(KEYS.iter().map(|k| KeySet::of(*k)));
    for (i, a) in KEYS.iter().enumerate() {
        for b in &KEYS[i + 1..] {
            v.push(KeySet::of(*a).with(KeySet::of(*b)));
        }
    }
    v.push(KeySet::DOWN.with(KeySet::BACK).with(KeySet::M));
    v.push(KeySet::DOWN.with(KeySet::BACK).with(KeySet::PRINT));
    v.push(KeySet::BACK.with(KeySet::M).with(KeySet::PRINT));
    v
}

#[derive(Clone, Copy)]
struct Reading {
    keys: KeySet,
    n: u32,
    min: u16,
    max: u16,
    /// Mean in sixteenths.
    mean16: u32,
}

struct App {
    board: Board,
    last: Instant,
    power: Option<Instant>,
}

impl App {
    /// The next reading. Serves the board while it waits, and ends the program when POWER alone is held for 3 s.
    fn reading(&mut self) -> u16 {
        loop {
            apx::service();
            while self.board.keys.next_event().is_some() {}
            if let Some(v) = next_reading(&mut self.last, &self.board.keys) {
                if v < 40 {
                    if self.power.get_or_insert_with(Instant::now).ms_since() > 3000 {
                        apx::exit();
                    }
                } else {
                    self.power = None;
                }
                return v;
            }
        }
    }
    fn wait_idle(&mut self) {
        let mut quiet = 0;
        while quiet < 40 {
            quiet = if self.reading() > IDLE { quiet + 1 } else { 0 };
        }
    }
    fn show(&mut self) {
        self.board.display.present(&self.board.frame);
    }
    fn ask(&mut self, head: &str, what: &str, step: usize, of: usize, value: Option<u16>, done: u32) {
        let f = &mut self.board.frame;
        let _ = f.clear(BG);
        text(f, &format!("KEY MEASURE  {step}/{of}"), 10, 20, &FONT_9X15, DIM);
        centred(f, head, 160, 70, &FONT_9X15, INK);
        for (i, k) in what.split('+').enumerate() {
            let top = 105 + 26 * i as i32 - FONT_10X20.baseline as i32;
            keyicon::text_center_shaded(f, &marked(k), 160, top, &FONT_10X20, TITLE_ICON);
        }
        let _ = Rectangle::new(Point::new(40, 190), Size::new(240, 14)).into_styled(PrimitiveStyle::with_stroke(DIM, 1)).draw(f);
        let _ = Rectangle::new(Point::new(42, 192), Size::new(236 * done.min(100) / 100, 10)).into_styled(PrimitiveStyle::with_fill(BAR)).draw(f);
        if let Some(v) = value {
            centred(f, &format!("{v}"), 160, 228, &FONT_9X15, DIM);
        }
        self.show();
    }

    fn measure(&mut self, keys: KeySet, step: usize, of: usize) -> Reading {
        let what = name(keys);
        if keys != KeySet::NONE {
            self.ask("LET GO OF EVERY KEY", "", step, of, None, 0);
            self.wait_idle();
        }
        let head = match keys.count() {
            0 => "TOUCH",
            1 => "HOLD",
            _ => "HOLD TOGETHER",
        };
        self.ask(head, &what, step, of, None, 0);
        // the readings on the way down, for the settle rule: value and ms since the first
        let mut down: Vec<(u32, u16)> = Vec::new();
        if keys != KeySet::NONE {
            let first = loop {
                let v = self.reading();
                if v <= IDLE {
                    break v;
                }
            };
            down.push((0, first));
        }
        let start = Instant::now();
        let mut r = Reading { keys, n: 0, min: u16::MAX, max: 0, mean16: 0 };
        let (mut sum, mut drawn) = (0u32, 0);
        loop {
            let v = self.reading();
            let ms = start.ms_since();
            if ms >= SETTLE_MS + RECORD_MS {
                break;
            }
            if ms >= SETTLE_MS {
                r.n += 1;
                r.min = r.min.min(v);
                r.max = r.max.max(v);
                sum += v as u32;
            } else if down.last().is_some_and(|l| l.1.abs_diff(v) > 6) && down.len() < 12 {
                down.push((ms, v));
            }
            if ms / 250 != drawn {
                drawn = ms / 250;
                self.ask("KEEP HOLDING", &what, step, of, Some(v), ms * 100 / (SETTLE_MS + RECORD_MS));
            }
        }
        r.mean16 = sum * 16 / r.n.max(1);
        if keys.count() > 1 {
            let mut s = String::new();
            for (t, v) in &down {
                s += &format!(" {t}:{v}");
            }
            println!("KM down {what}{s}");
        }
        r
    }
}

fn text(d: &mut Frame, s: &str, x: i32, y: i32, font: &MonoFont<'_>, color: Idx) {
    let _ = Text::new(s, Point::new(x, y), MonoTextStyle::new(font, color)).draw(d);
}
fn centred(d: &mut Frame, s: &str, x: i32, y: i32, font: &MonoFont<'_>, color: Idx) {
    let _ = Text::with_alignment(s, Point::new(x, y), MonoTextStyle::new(font, color), Alignment::Center).draw(d);
}

struct Result {
    rows: Vec<Reading>,
    own: Calibration,
    chain: Calibration,
    /// Mean error of each prediction, in sixteenths, over the combinations where the two differ by 10 counts or more.
    error: [u32; 2],
    noise: u16,
}

impl Result {
    fn new(rows: Vec<Reading>) -> Self {
        let mut single = apx::ladder::MEASURED;
        for r in rows.iter().filter(|r| r.keys.count() == 1) {
            single[r.keys.0.trailing_zeros() as usize] = ((r.mean16 + 8) / 16) as u16;
        }
        let (own, chain) = (Calibration::new(single, Wiring::OwnResistors), Calibration::new(single, Wiring::Chain));
        let (mut error, mut n) = ([0, 0], 0);
        for r in rows.iter().filter(|r| r.keys.count() > 1) {
            let p = [own.value16(r.keys) as u32, chain.value16(r.keys) as u32];
            if p[0].abs_diff(p[1]) >= 160 {
                n += 1;
                error[0] += p[0].abs_diff(r.mean16);
                error[1] += p[1].abs_diff(r.mean16);
            }
        }
        let noise = rows.iter().map(|r| r.max - r.min).max().unwrap_or(0);
        Result { rows, own, chain, error: error.map(|e| e / n.max(1)), noise }
    }
    fn wiring(&self) -> Option<Wiring> {
        let [own, chain] = self.error;
        if own < 96 && own * 2 < chain {
            Some(Wiring::OwnResistors)
        } else if chain < 96 && chain * 2 < own {
            Some(Wiring::Chain)
        } else {
            None
        }
    }
    fn verdict(&self) -> &'static str {
        match self.wiring() {
            Some(Wiring::OwnResistors) => "OWN RESISTORS",
            Some(Wiring::Chain) => "CHAIN",
            None => "NEITHER MODEL",
        }
    }
    fn log(&self) {
        println!("KM table: keys n min max mean own chain (build {})", apx::BUILD_ID);
        for r in &self.rows {
            println!("KM {} {} {} {} {} {} {}", name(r.keys), r.n, r.min, r.max, tenths(r.mean16), tenths(self.own.value16(r.keys) as u32), tenths(self.chain.value16(r.keys) as u32));
        }
        println!("KM verdict {}; mean error own {} chain {}; widest reading {}", self.verdict(), tenths(self.error[0]), tenths(self.error[1]), self.noise);
    }
    fn draw(&self, f: &mut Frame) {
        let _ = f.clear(BG);
        text(f, self.verdict(), 6, 18, &FONT_10X20, TITLE);
        text(f, &format!("err own {} chain {} spread {}", tenths(self.error[0]), tenths(self.error[1]), self.noise), 6, 32, &FONT_6X10, DIM);
        for (i, r) in self.rows.iter().enumerate() {
            let (x, y) = (6 + 160 * (i as i32 / 13), 46 + 11 * (i as i32 % 13));
            text(f, &format!("{:15}{:>6} {:>4}", name(r.keys), tenths(r.mean16), self.own.value16(r.keys) / 16), x, y, &FONT_6X10, INK);
        }
    }
}

fn tenths(v16: u32) -> String {
    let t = (v16 * 10 + 8) / 16;
    format!("{}.{}", t / 10, t % 10)
}

#[unsafe(no_mangle)]
pub extern "C" fn main() -> i32 {
    let mut board = Board::init();
    println!("keymeasure {}", apx::BUILD_ID);
    let mut p = Palette::black();
    p.set(1, Rgb::new(232, 236, 242));
    p.set(2, Rgb::new(250, 212, 72));
    p.set(3, Rgb::new(140, 150, 170));
    p.set(4, Rgb::new(90, 214, 120));
    keyicon::palette_shades(&mut p, TITLE_ICON[0].0, BG.0, TITLE.0);
    keyicon::palette_shades(&mut p, DIM_ICON[0].0, BG.0, DIM.0);
    board.display.set_palette(&p);
    let mut app = App { board, last: Instant::now(), power: None };

    let steps = steps();
    let mut rows = Vec::new();
    for (i, keys) in steps.iter().enumerate() {
        let mut r = app.measure(*keys, i + 1, steps.len());
        if r.max - r.min > SLIPPED {
            println!("KM {} moved {}..{}: again", name(*keys), r.min, r.max);
            r = app.measure(*keys, i + 1, steps.len());
        }
        println!("KM {} {} {} {}", name(*keys), r.min, r.max, tenths(r.mean16));
        rows.push(r);
    }
    let result = Result::new(rows);
    result.log();

    // the decoder, live, with what was just measured
    let mut cal = if result.wiring() == Some(Wiring::Chain) { result.chain } else { result.own };
    for r in result.rows.iter().filter(|r| r.keys.count() > 1) {
        cal = cal.with_measured(r.keys, ((r.mean16 + 8) / 16) as u16);
    }
    let mut decoder = Decoder::new(&cal, KeySet::CLEAR_FOUR.with(KeySet::SHUTTER), 2, Rules::DEFAULT);
    app.wait_idle();
    let (mut drawn, mut fresh) = (Instant::now(), true);
    loop {
        let v = app.reading();
        if let Some(keys) = decoder.feed(v) {
            println!("KM live {v} {}", name(keys));
            if keys == KeySet::SHUTTER {
                result.log();
            }
            fresh = true;
        }
        if fresh || drawn.ms_since() > 300 {
            fresh = false;
            drawn = Instant::now();
            let f = &mut app.board.frame;
            result.draw(f);
            let baseline = FONT_6X10.baseline as i32;
            keyicon::text_shaded(f, "TRY: ▽ ↩ Ⓜ ⎙  ONE OR TWO", Point::new(6, 200 - baseline), &FONT_6X10, DIM_ICON);
            keyicon::text_shaded(f, "📷 TABLE TO THE LOG   HOLD ⏻ 3S: END", Point::new(6, 234 - baseline), &FONT_6X10, DIM_ICON);
            let live = format!("{v:4} {}", marked(&name(decoder.keys())));
            keyicon::text_shaded(f, &live, Point::new(6, 219 - FONT_9X15.baseline as i32), &FONT_9X15, TITLE_ICON);
            app.show();
        }
    }
}
