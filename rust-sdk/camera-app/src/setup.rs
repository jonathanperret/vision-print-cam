//! The Settings page: a list, and for each entry a popup with its choices.
use crate::font::{SMALL, TEXT};
use crate::lang::{Lang, Texts};
use crate::settings::{LOOP_MINUTES, OFF_MINUTES, SAVER_MINUTES, Settings, VOLUME_MAX};
use crate::ui::{self, Style};
use alloc::{format, string::String, vec::Vec};
use apx::{
    Frame, Key,
    clock::{self, DateTime},
    println,
};

#[derive(Clone, Copy, PartialEq, Eq)]
enum Item {
    Print,
    Mode,
    Density,
    Stamp,
    Loop,
    Language,
    Saver,
    AutoOff,
    Volume,
    Clock,
    Format,
    Defaults,
}

const ITEMS: [Item; 12] = [
    Item::Print, Item::Mode, Item::Density, Item::Stamp, Item::Loop, Item::Language, Item::Saver, Item::AutoOff, Item::Volume, Item::Clock, Item::Format, Item::Defaults,
];
/// The fields of the date and time: the year, then as printed.
const FIELDS: usize = 6;
fn fields(t: DateTime) -> [u16; FIELDS] {
    [t.year, t.month as u16, t.day as u16, t.hour as u16, t.minute as u16, t.second as u16]
}
fn date(f: [u16; FIELDS]) -> DateTime {
    let day = f[2].min(clock::days_in_month(f[0], f[1] as u8) as u16);
    DateTime { year: f[0], month: f[1] as u8, day: day as u8, hour: f[3] as u8, minute: f[4] as u8, second: f[5] as u8 }
}
/// Rows of the list and of a popup that fit on the screen.
const ROWS: usize = 6;
const POPUP_ROWS: usize = 5;

impl Item {
    fn name(self, t: &Texts) -> &'static str {
        match self {
            Item::Print => t.print,
            Item::Mode => t.mode,
            Item::Density => t.density,
            Item::Stamp => t.stamp,
            Item::Loop => t.looped,
            Item::Clock => t.clock,
            Item::Language => t.language,
            Item::Saver => t.saver,
            Item::AutoOff => t.auto_off,
            Item::Volume => t.volume,
            Item::Format => t.format,
            Item::Defaults => t.defaults,
        }
    }
    /// The popup's lines, and the one that holds now.
    fn choices(self, s: &Settings) -> (Vec<String>, usize) {
        let t = s.lang.text();
        let minutes = |all: &[u8; 4], now: u8| {
            let names = all.iter().map(|&m| if m == 0 { String::from(t.off) } else { format!("{m} {}", t.minute) }).collect();
            (names, all.iter().position(|&m| m == now).unwrap_or(0))
        };
        match self {
            Item::Print => (Vec::from([String::from(t.off), String::from(t.on)]), s.print as usize),
            Item::Mode => (Vec::from([String::from(t.greys), String::from(t.dots)]), s.dots as usize),
            Item::Density => (Vec::from([String::from(t.high), String::from(t.normal), String::from(t.low)]), 3 - s.density as usize),
            Item::Stamp => (Vec::from([String::from(t.off), String::from(t.on)]), s.stamp as usize),
            Item::Clock => (Vec::new(), 0),
            Item::Language => (Lang::ALL.iter().map(|l| String::from(l.name())).collect(), s.lang as usize),
            Item::Loop => minutes(&LOOP_MINUTES, s.looped),
            Item::Saver => minutes(&SAVER_MINUTES, s.saver),
            Item::AutoOff => minutes(&OFF_MINUTES, s.off),
            Item::Volume => ((0..=VOLUME_MAX).rev().map(|v| format!("{v}")).collect(), (VOLUME_MAX - s.volume) as usize),
            // Cancel is chosen at first
            Item::Format | Item::Defaults => (Vec::from([String::from(t.ok), String::from(t.cancel)]), 1),
        }
    }
    fn choose(self, s: &mut Settings, n: usize) {
        match self {
            Item::Print => s.print = n == 1,
            Item::Mode => s.dots = n == 1,
            Item::Density => s.density = 3 - n as u8,
            Item::Stamp => s.stamp = n == 1,
            Item::Clock => {}
            Item::Language => s.lang = Lang::ALL[n],
            Item::Loop => s.looped = LOOP_MINUTES[n],
            Item::Saver => s.saver = SAVER_MINUTES[n],
            Item::AutoOff => s.off = OFF_MINUTES[n],
            Item::Volume => s.volume = VOLUME_MAX - n as u8,
            // the language stays: the one who asks can read it
            Item::Defaults if n == 0 => *s = Settings { lang: s.lang, ..Settings::DEFAULT },
            Item::Format | Item::Defaults => {}
        }
    }
}

#[derive(Default)]
pub struct Setup {
    at: usize,
    top: usize,
    /// The popup's selected line, when it is open.
    popup: Option<usize>,
    /// The date being set, and the field at work.
    setting: Option<([u16; FIELDS], usize)>,
    /// Formatting the card was asked for and confirmed.
    pub format: bool,
    /// How that went.
    pub message: Option<&'static str>,
}

/// The next place in a list of `n` for UP and DOWN, round the ends.
pub fn step(at: usize, n: usize, key: Key) -> usize {
    match key {
        Key::Up => (at + n - 1) % n,
        Key::Down => (at + 1) % n,
        _ => at,
    }
}

impl Setup {
    /// Returns false when the page is left.
    pub fn key(&mut self, key: Key, s: &mut Settings) -> bool {
        let item = ITEMS[self.at];
        self.message = None;
        if let Some((mut f, field)) = self.setting {
            let (first, last) = match field {
                0 => (2000, 2099),
                1 => (1, 12),
                2 => (1, clock::days_in_month(f[0], f[1] as u8) as u16),
                3 => (0, 23),
                _ => (0, 59),
            };
            match key {
                // round the ends
                Key::Up => f[field] = if f[field] >= last { first } else { f[field] + 1 },
                Key::Down => f[field] = if f[field] <= first || f[field] > last { last } else { f[field] - 1 },
                Key::Back | Key::M => self.setting = None,
                Key::Shutter if field == FIELDS - 1 => {
                    let ok = clock::set_time(date(f));
                    println!("camera: clock set to {:?}: {ok}", date(f));
                    self.setting = None;
                }
                Key::Shutter => self.setting = Some((f, field + 1)),
                _ => {}
            }
            if matches!(key, Key::Up | Key::Down) {
                self.setting = Some((f, field));
            }
            return true;
        }
        match self.popup {
            Some(n) => match key {
                Key::Up | Key::Down => self.popup = Some(step(n, item.choices(s).0.len(), key)),
                Key::Shutter => {
                    self.format = item == Item::Format && n == 0;
                    item.choose(s, n);
                    self.popup = None;
                }
                Key::Back | Key::M => self.popup = None,
                _ => {}
            },
            None => match key {
                Key::Up | Key::Down => {
                    self.at = step(self.at, ITEMS.len(), key);
                    self.top = self.top.clamp((self.at + 1).saturating_sub(ROWS), self.at);
                }
                Key::Shutter if item == Item::Clock => {
                    let now = clock::now().unwrap_or(DateTime { year: 2027, month: 1, day: 1, hour: 12, minute: 0, second: 0 });
                    self.setting = Some((fields(now), 0));
                }
                Key::Shutter => self.popup = Some(item.choices(s).1),
                Key::Back | Key::M => return false,
                _ => {}
            },
        }
        true
    }

    pub fn draw(&self, frame: &mut Frame, s: &Settings) {
        let t = s.lang.text();
        ui::clear(frame, 0, 0, 320, 240, Style::Text);
        ui::clear(frame, 0, 0, 320, 30, Style::Bar);
        ui::icon(frame, ui::Icon::Gear, 10, 8, 1, Style::Bar);
        ui::text(frame, &crate::font::BIG, t.settings, 34, 3, Style::Bar);
        for (row, (i, item)) in ITEMS.iter().enumerate().skip(self.top).take(ROWS).enumerate() {
            let y = 36 + 33 * row as i32;
            let style = if i == self.at { Style::Selected } else { Style::Text };
            ui::clear(frame, 4, y, 312, 30, style);
            ui::text(frame, &TEXT, item.name(t), 12, y + 5, style);
            if *item == Item::Clock {
                let value = match clock::now() {
                    Some(c) => format!("{:04}-{:02}-{:02} {:02}:{:02}", c.year, c.month, c.day, c.hour, c.minute),
                    None => String::from(t.not_set),
                };
                ui::text(frame, &SMALL, &value, 308 - ui::width(&SMALL, &value), y + 8, style);
            } else if !matches!(item, Item::Format | Item::Defaults) {
                let (choices, now) = item.choices(s);
                let value = &choices[now];
                ui::text(frame, &SMALL, value, 308 - ui::width(&SMALL, value), y + 8, style);
            }
        }
        if let Some((f, field)) = self.setting {
            ui::clear(frame, 5, 62, 310, 116, Style::Selected);
            ui::clear(frame, 8, 65, 304, 110, Style::Card);
            ui::centred(frame, &TEXT, t.clock, 160, 74, Style::Card);
            let parts = [format!("{:04}", f[0]), format!("{:02}", f[1]), format!("{:02}", f[2]), format!("{:02}", f[3]), format!("{:02}", f[4]), format!("{:02}", f[5])];
            let mut x = 24;
            for (i, part) in parts.iter().enumerate() {
                let w = ui::width(&TEXT, part) + 8;
                let style = if i == field { Style::Selected } else { Style::Card };
                ui::clear(frame, x, 116, w, 26, style);
                ui::text(frame, &TEXT, part, x + 4, 119, style);
                x += w;
                let between = ["-", "-", "", ":", ":", ""][i];
                if i == 2 {
                    x += 12;
                } else {
                    ui::text(frame, &TEXT, between, x + 1, 119, Style::Card);
                    x += if between.is_empty() { 0 } else { 9 };
                }
            }
        }
        if let Some(text) = self.message {
            ui::clear(frame, 20, 196, 280, 36, Style::Card);
            ui::centred(frame, &TEXT, text, 160, 202, Style::Card);
        }
        if let Some(n) = self.popup {
            let item = ITEMS[self.at];
            let (choices, _) = item.choices(s);
            let top = (n + 1).saturating_sub(POPUP_ROWS);
            let rows = choices.len().min(POPUP_ROWS) as i32;
            let (w, h) = (220, 34 + 28 * rows + 6);
            let (x, y) = (50, (240 - h) / 2);
            ui::clear(frame, x - 3, y - 3, w + 6, h + 6, Style::Selected);
            ui::clear(frame, x, y, w, h, Style::Card);
            ui::centred(frame, &TEXT, item.name(t), 160, y + 6, Style::Card);
            for (row, (i, choice)) in choices.iter().enumerate().skip(top).take(POPUP_ROWS).enumerate() {
                let y = y + 34 + 28 * row as i32;
                let style = if i == n { Style::Selected } else { Style::Card };
                ui::clear(frame, x + 10, y, w - 20, 26, style);
                ui::centred(frame, &TEXT, choice, 160, y + 3, style);
            }
            // more above or below
            for (more, at) in [(top > 0, y + 26), (top + POPUP_ROWS < choices.len(), y + h - 6)] {
                if more {
                    ui::clear(frame, 148, at, 24, 4, Style::Selected);
                }
            }
        }
    }
}
