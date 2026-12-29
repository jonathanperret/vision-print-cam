//! The Settings page: a list, and for each entry a popup with its choices.
use crate::horloge;
use crate::font::{BIG, SMALL, TEXT};
use crate::icons::Picture;
use crate::theme::{self, Pair};
use crate::lang::Lang;
use crate::settings::{LOOP_MINUTES, OFF_MINUTES, SAVER_MINUTES, Settings, VOLUME_MAX};
use crate::ui;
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
    Hdr,
    Theme,
    Loop,
    Language,
    Saver,
    AutoOff,
    Volume,
    Clock,
    Format,
    Defaults,
    Ticket,
    Keys,
}

const ITEMS: [Item; 16] = [
    Item::Print, Item::Mode, Item::Density, Item::Stamp, Item::Hdr, Item::Theme, Item::Loop, Item::Language, Item::Saver, Item::AutoOff, Item::Volume, Item::Ticket, Item::Clock, Item::Keys, Item::Format, Item::Defaults,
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
const ROWS: usize = 4;
const POPUP_ROWS: usize = 5;

impl Item {
    fn name(self, lang: Lang) -> &'static str {
        let t = lang.text();
        match self {
            Item::Ticket => horloge::words(lang).ticket,
            Item::Keys => crate::calibrate::words(lang).name,
            Item::Print => t.print,
            Item::Mode => t.mode,
            Item::Density => t.density,
            Item::Stamp => t.stamp,
            Item::Hdr => t.hdr,
            Item::Theme => t.theme,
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
    fn picture(self) -> Picture {
        match self {
            Item::Print => Picture::Printer,
            Item::Mode => Picture::Dots,
            Item::Density => Picture::Drop,
            Item::Stamp => Picture::Calendar,
            Item::Hdr => Picture::Sun,
            Item::Theme => Picture::Firework,
            Item::Loop => Picture::Infinity,
            Item::Language => Picture::Speech,
            Item::Saver => Picture::Moon,
            Item::AutoOff => Picture::Power,
            Item::Volume => Picture::Speaker,
            Item::Clock => Picture::Clock,
            Item::Ticket => Picture::Bell,
            Item::Keys => Picture::Apps,
            Item::Format => Picture::Card,
            Item::Defaults => Picture::Reset,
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
            Item::Hdr => (Vec::from([String::from(t.off), String::from(t.on)]), s.hdr as usize),
            Item::Theme => (Vec::from([String::from(horloge::words(s.lang).nothing), String::from(t.new_year)]), s.new_year as usize),
            Item::Clock | Item::Keys => (Vec::new(), 0),
            Item::Ticket => {
                let w = horloge::words(s.lang);
                (Vec::from([w.sun, w.last_photo, w.nothing].map(String::from)), s.ticket as usize)
            }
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
            Item::Hdr => s.hdr = n == 1,
            Item::Theme => s.new_year = n == 1,
            Item::Clock | Item::Keys => {}
            Item::Ticket => s.ticket = n as u8,
            Item::Language => s.lang = Lang::ALL[n],
            Item::Loop => s.looped = LOOP_MINUTES[n],
            Item::Saver => s.saver = SAVER_MINUTES[n],
            Item::AutoOff => s.off = OFF_MINUTES[n],
            Item::Volume => s.volume = VOLUME_MAX - n as u8,
            // the language stays: the one who asks can read it
            Item::Defaults if n == 0 => *s = Settings { lang: s.lang, alarm: s.alarm, ..Settings::DEFAULT },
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
    /// The keys are to be measured.
    pub keys: bool,
    /// How that went.
    pub message: Option<&'static str>,
}

/// What the editor of the date starts from.
fn start_time() -> DateTime {
    clock::now().unwrap_or(DateTime { year: 2027, month: 1, day: 1, hour: 12, minute: 0, second: 0 })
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
    /// The page with the date and time open, as from the Horloge page.
    pub fn at_clock() -> Setup {
        let at = ITEMS.iter().position(|&i| i == Item::Clock).unwrap_or(0);
        Setup { at, top: (at + 1).saturating_sub(ROWS), setting: Some((fields(start_time()), 0)), ..Setup::default() }
    }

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
                    self.setting = Some((fields(start_time()), 0));
                }
                Key::Shutter if item == Item::Keys => self.keys = true,
                Key::Shutter => self.popup = Some(item.choices(s).1),
                Key::Back | Key::M => return false,
                _ => {}
            },
        }
        true
    }

    pub fn draw(&self, frame: &mut Frame, s: &Settings) {
        let t = s.lang.text();
        theme::background(frame);
        theme::picture(frame, Pair::InkOnCream, Picture::Gear, 24, 10, 6);
        theme::text(frame, Pair::InkOnCream, &BIG, t.settings, 42, 6);
        for (row, (i, item)) in ITEMS.iter().enumerate().skip(self.top).take(ROWS).enumerate() {
            let (y, colour) = (37 + 50 * row as i32, (i % theme::HUES) as u8);
            // the chosen row in its colour, the others white with the colour behind the drawing
            let (on, value_y) = if i == self.at {
                theme::round(frame, Pair::HueOnCream(colour), 6, y, 300, 46, 16);
                theme::picture(frame, Pair::OnHue(colour), item.picture(), 24, 17, y + 11);
                (Pair::OnHue(colour), y + 16)
            } else {
                theme::round(frame, Pair::WhiteOnCream, 6, y, 300, 46, 16);
                theme::round(frame, Pair::HueOnWhite(colour), 12, y + 6, 34, 34, 12);
                theme::picture(frame, Pair::OnHue(colour), item.picture(), 24, 17, y + 11);
                (Pair::InkOnWhite, y + 16)
            };
            theme::text(frame, on, &TEXT, item.name(s.lang), 52, y + 13);
            let value = match item {
                Item::Clock => match clock::now() {
                    // the time does not fit beside the longest name; the date says whether it was set
                    Some(c) => format!("{:04}-{:02}-{:02}", c.year, c.month, c.day),
                    None => String::from(t.not_set),
                },
                Item::Keys | Item::Format | Item::Defaults => String::new(),
                _ => {
                    let (mut choices, now) = item.choices(s);
                    choices.swap_remove(now)
                }
            };
            theme::text(frame, on, &SMALL, &value, 296 - ui::width(&SMALL, &value), value_y);
        }
        // where in the list
        let (length, from) = (196 * ROWS as i32 / ITEMS.len() as i32, 196 * self.top as i32 / ITEMS.len() as i32);
        theme::round(frame, Pair::GreyOnCream, 311, 37, 5, 196, 2);
        theme::round(frame, Pair::InkOnCream, 311, 37 + from, 5, length, 2);
        let colour = (self.at % theme::HUES) as u8;
        if let Some((f, field)) = self.setting {
            panel(frame, colour, 5, 62, 310, 116);
            theme::centred(frame, Pair::InkOnWhite, &TEXT, t.clock, 160, 74);
            let parts = [format!("{:04}", f[0]), format!("{:02}", f[1]), format!("{:02}", f[2]), format!("{:02}", f[3]), format!("{:02}", f[4]), format!("{:02}", f[5])];
            let mut x = 24;
            for (i, part) in parts.iter().enumerate() {
                let w = ui::width(&TEXT, part) + 8;
                let on = if i == field {
                    theme::round(frame, Pair::HueOnWhite(colour), x, 116, w, 26, 8);
                    Pair::OnHue(colour)
                } else {
                    Pair::InkOnWhite
                };
                theme::text(frame, on, &TEXT, part, x + 4, 119);
                x += w;
                let between = ["-", "-", "", ":", ":", ""][i];
                if i == 2 {
                    x += 12;
                } else {
                    theme::text(frame, Pair::InkOnWhite, &TEXT, between, x + 1, 119);
                    x += if between.is_empty() { 0 } else { 9 };
                }
            }
        }
        if let Some(text) = self.message {
            panel(frame, colour, 20, 188, 280, 40);
            theme::centred(frame, Pair::InkOnWhite, &TEXT, text, 160, 198);
        }
        if let Some(n) = self.popup {
            let item = ITEMS[self.at];
            let (choices, _) = item.choices(s);
            let top = (n + 1).saturating_sub(POPUP_ROWS);
            let rows = choices.len().min(POPUP_ROWS) as i32;
            let (w, h) = (220, 34 + 30 * rows + 8);
            let (x, y) = (50, (240 - h) / 2);
            panel(frame, colour, x, y, w, h);
            theme::centred(frame, Pair::InkOnWhite, &TEXT, item.name(s.lang), 160, y + 8);
            for (row, (i, choice)) in choices.iter().enumerate().skip(top).take(POPUP_ROWS).enumerate() {
                let y = y + 36 + 30 * row as i32;
                let on = if i == n {
                    theme::round(frame, Pair::HueOnWhite(colour), x + 10, y, w - 20, 28, 12);
                    Pair::OnHue(colour)
                } else {
                    Pair::InkOnWhite
                };
                theme::centred(frame, on, &TEXT, choice, 160, y + 4);
            }
            // more above or below
            for (more, at) in [(top > 0, y + 30), (top + POPUP_ROWS < choices.len(), y + h - 7)] {
                if more {
                    theme::round(frame, Pair::HueOnWhite(colour), 148, at, 24, 5, 2);
                }
            }
        }
    }
}

/// A white card over the page, its edge in the entry's colour.
fn panel(frame: &mut Frame, colour: u8, x: i32, y: i32, w: i32, h: i32) {
    theme::round(frame, Pair::HueOnCream(colour), x - 4, y - 4, w + 8, h + 8, 18);
    theme::round(frame, Pair::WhiteOnCream, x, y, w, h, 14);
}
