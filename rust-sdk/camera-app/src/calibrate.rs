//! The page that measures this camera's keys, from the settings: `apx::calibrator` says what to hold; the values go to the card, where the games find
//! them. Then the keys can be tried. A short press of POWER leaves it, since every other key is asked for. Its own loop: 30 s, and it gives up alone.
use crate::font::{BIG, SMALL, TEXT};
use crate::lang::Lang;
use crate::store::Store;
use crate::theme::{self, Pair};
use alloc::{string::String, vec::Vec};
use apx::{
    Board, Frame, Key,
    calibrator::{Calibrator, IDLE, Step},
    keyicon::Icon,
    ladder::KeySet,
    multikeys::{HeldKeys, next_reading},
    println,
    time::Instant,
};

/// Without a key for this long the page is left.
const ALONE_MS: u32 = 60_000;
const BAR: (i32, i32, i32, i32) = (70, 150, 180, 14);

pub struct Words {
    pub name: &'static str,
    hold: &'static str,
    both: &'static str,
    other: &'static str,
    saved: &'static str,
    not_saved: &'static str,
    /// The keys can be tried, several at once too.
    test: &'static str,
}
pub fn words(lang: Lang) -> &'static Words {
    &[
        Words { name: "Calibrate keys", hold: "Hold", both: "Hold both", other: "Another key?", saved: "Saved", not_saved: "Not saved", test: "Try the keys" },
        Words { name: "Tasten kalibrieren", hold: "Halten", both: "Beide halten", other: "Andere Taste?", saved: "Gespeichert", not_saved: "Nicht gespeichert", test: "Tasten testen" },
        Words { name: "Toetsen kalibreren", hold: "Houd vast", both: "Houd beide vast", other: "Andere toets?", saved: "Opgeslagen", not_saved: "Niet opgeslagen", test: "Probeer de toetsen" },
        Words { name: "Calibrer les touches", hold: "Maintenez", both: "Maintenez les deux", other: "Autre touche ?", saved: "Enregistré", not_saved: "Pas enregistré", test: "Essayez les touches" },
    ][lang as usize]
}

/// Whether a point is in the arrow at the edge of the screen towards this key, as in `../../keycal`: `u` from its tip on, `v` across.
fn in_arrow(key: Key, x: i32, y: i32) -> bool {
    let (u, v, head, wide, end) = match key {
        Key::Up => (x - 2, y - 62, 22, 14, 44),
        Key::Down => (x - 2, y - 150, 22, 14, 44),
        Key::Power => (x - 2, y - 223, 22, 14, 44),
        Key::Back => (317 - x, y - 62, 22, 14, 44),
        Key::M => (317 - x, y - 150, 22, 14, 44),
        Key::Print => (317 - x, y - 223, 22, 14, 44),
        // 69 degrees up to the right
        Key::Shutter => (((312 - x) * 92 + (y - 2) * 239) / 256, ((x - 312) * 239 + (y - 2) * 92) / 256, 19, 10, 40),
    };
    u >= 0 && if u < head { v.abs() * head <= u * wide } else { u <= end && v.abs() <= 5 }
}
/// Full for a key that is held, else an outline.
fn arrow(f: &mut Frame, key: Key, full: bool) {
    let xs = match key {
        Key::Up | Key::Down | Key::Power => 0..50,
        Key::Shutter => 280..320,
        _ => 270..320,
    };
    let ys = match key {
        Key::Up | Key::Back => 46..79,
        Key::Down | Key::M => 134..167,
        Key::Shutter => 0..45,
        _ => 207..240,
    };
    for y in ys {
        for x in xs.clone() {
            if in_arrow(key, x, y) {
                let edge = [(-2, 0), (2, 0), (0, -2), (0, 2)].iter().any(|(dx, dy)| !in_arrow(key, x + dx, y + dy));
                f.set(x, y, Pair::InkOnCream.entry(if full || edge { 3 } else { 0 }));
            }
        }
    }
}

fn names(keys: KeySet) -> String {
    let mut s = String::new();
    for key in Key::ALL.into_iter().filter(|&k| keys.held(k)) {
        if !s.is_empty() {
            s += " + ";
        }
        s.push(Icon::from(key).marker());
    }
    s
}

/// A page: a title, a line, keys, and the arrows of `shown` (full for those `held`).
fn page(f: &mut Frame, title: &str, line: &str, keys: KeySet, shown: KeySet, held: KeySet, leave: &str) {
    theme::background(f);
    theme::centred(f, Pair::InkOnCream, &TEXT, title, 150, 10);
    theme::centred(f, Pair::InkOnCream, &TEXT, line, 160, 62);
    theme::centred(f, Pair::InkOnCream, &BIG, &names(keys), 160, 100);
    for key in Key::ALL.into_iter().filter(|&k| shown.held(k)) {
        arrow(f, key, held.held(key));
    }
    let mut out = String::from(Icon::from(Key::Power).marker());
    out += " ";
    out += leave;
    theme::centred(f, Pair::InkOnCream, &SMALL, &out, 160, 212);
}
fn bar(f: &mut Frame, done: u32) {
    let (x, y, w, h) = BAR;
    theme::round(f, Pair::GreyOnCream, x, y, w, h, 7);
    let full = w * done as i32 / 1000;
    if full >= h {
        theme::round(f, Pair::InkOnCream, x, y, full, h, 7);
    }
}

struct Keys<'a> {
    board: &'a mut Board,
    last: Instant,
    /// Readings taken while a picture was made.
    waiting: Vec<u16>,
    /// The last time a key was down, and readings of POWER in a row.
    used: Instant,
    power: u32,
}
impl Keys<'_> {
    /// The next reading, every 6 ms; `None` when the page is to be left.
    fn next(&mut self) -> Option<u16> {
        loop {
            self.serve();
            let raw = if self.waiting.is_empty() { next_reading(&mut self.last) } else { Some(self.waiting.remove(0)) };
            let Some(raw) = raw else { continue };
            if raw <= IDLE {
                self.used = Instant::now();
            }
            self.power = if raw < 40 { self.power + 1 } else { 0 };
            return if self.power >= 5 || self.used.ms_since() > ALONE_MS { None } else { Some(raw) };
        }
    }
    fn serve(&mut self) {
        apx::service();
        while self.board.keys.next_event().is_some() {}
        if self.board.quit_asked() {
            apx::exit();
        }
    }
    fn show(&mut self) {
        let Keys { board, last, waiting, .. } = self;
        board.display.present_and(&board.frame, &mut || waiting.extend(next_reading(last)));
    }
    /// Until every key is up, so that none acts on the page that follows.
    fn let_go(&mut self) {
        let mut quiet = 0;
        while quiet < 10 {
            self.serve();
            if let Some(raw) = next_reading(&mut self.last) {
                quiet = if raw > IDLE { quiet + 1 } else { 0 };
            }
        }
        // the keys' own driver takes 20 ms to see it
        let since = Instant::now();
        while since.ms_since() < 60 {
            self.serve();
        }
    }
}

/// The whole of it. Nothing is written when it is left before the end.
pub fn run(board: &mut Board, lang: Lang, store: &mut Store) {
    let mut keys = Keys { board, last: Instant::now(), waiting: Vec::with_capacity(16), used: Instant::now(), power: 0 };
    keys.let_go();
    calibrate(&mut keys, lang, store);
    keys.let_go();
}

fn calibrate(keys: &mut Keys<'_>, lang: Lang, store: &mut Store) {
    let (w, t) = (words(lang), lang.text());
    let mut c = Calibrator::new();
    let start = Instant::now();
    // the step, another key held, held at all; and the bar
    let (mut shown, mut done, mut drawn) = (None, 0, Instant::now());
    while !c.finished() {
        let now = (c.step(), c.odd(), c.done() > 0);
        if shown != Some(now) {
            let asked = c.keys();
            let title = alloc::format!("{}  {}/{}", w.name, c.step() + 1, apx::calibrator::STEPS);
            let line = if c.odd() { w.other } else if asked.count() > 1 { w.both } else { w.hold };
            page(&mut keys.board.frame, &title, line, asked, asked, if now.2 { asked } else { KeySet::NONE }, t.cancel);
            bar(&mut keys.board.frame, c.done());
            keys.show();
            (shown, done, drawn) = (Some(now), c.done(), Instant::now());
        } else if c.done() != done && drawn.ms_since() >= 25 {
            bar(&mut keys.board.frame, c.done());
            keys.show();
            (done, drawn) = (c.done(), Instant::now());
        }
        let Some(raw) = keys.next() else {
            println!("camera: keys: left at step {}", c.step() + 1);
            return;
        };
        match c.feed(raw, start.ms_since()) {
            Some(Step::Measured { mean, unclear, .. }) => println!("camera: keys: step {} read {}/16{}", c.step(), mean, if unclear { ", not clear" } else { "" }),
            Some(Step::NotFound { last, .. }) => println!("camera: keys: step {} not found, last {last}/16", c.step()),
            None => {}
        }
    }
    let cal = c.calibration();
    let saved = store.save_keys(&cal);
    println!("camera: keys: saved {saved:?}");
    let title = if saved.is_ok() { w.saved } else { w.not_saved };
    let mut held = HeldKeys::new(&cal);
    let mut found = KeySet::NONE;
    let all = KeySet::ALL.without(KeySet::POWER);
    page(&mut keys.board.frame, title, w.test, found, all, found, t.ok);
    keys.show();
    while keys.next().is_some() {
        let now = held.read();
        if now != found {
            found = now;
            println!("camera: keys: {:07b}", found.0);
            page(&mut keys.board.frame, title, w.test, found, all, found, t.ok);
            keys.show();
        }
    }
}
