//! The camera's application: the stock firmware's functions, in Rust on `apx`.
//!
//!   menu       UP, DOWN choose; SHUTTER opens
//!   Photo      SHUTTER take a photo (saved on the card, printed if printing is on), PRINT printing on or off, M the other lens,
//!              UP, DOWN zoom, BACK menu
//!   Settings   UP, DOWN choose; SHUTTER opens and confirms; BACK or M goes back
//!   anywhere   POWER held two seconds: off
#![no_std]
#![forbid(unsafe_op_in_unsafe_fn)]

extern crate alloc;

mod font;
mod lang;
mod photo;
mod settings;
mod setup;
mod store;
mod ui;

use apx::{
    Board, Key, println,
    sound::{self, Tone, Wave},
    time::Instant,
};
use photo::Photography;
use settings::{Settings, VOLUME_MAX};
use setup::Setup;
use store::Store;
use ui::{Icon, Style};

#[derive(Clone, Copy, PartialEq, Eq)]
enum Page {
    Menu,
    Photo,
    Settings,
}

struct App {
    board: Board,
    settings: Settings,
    store: Store,
    photography: Photography,
    setup: Setup,
    page: Page,
    /// The menu's selected entry.
    at: usize,
    /// The screen picture has to be drawn again.
    stale: bool,
    /// The last key, for the screen saver and the power-off.
    used: Instant,
    /// The last time a computer was on the cable: the power-off counts from then too.
    plugged: Instant,
    /// The battery as last logged (level, external power), and when.
    logged: (Option<(u8, bool)>, Instant),
    /// The screen is dark: the next key only wakes it.
    dark: bool,
    power_down: Option<Instant>,
}

const ENTRIES: [(Page, Icon); 2] = [(Page::Photo, Icon::Camera), (Page::Settings, Icon::Gear)];

impl App {
    fn new() -> App {
        let board = Board::init();
        let photography = Photography::new();
        if !apx::battery::start() {
            println!("camera: battery not measured: no calibration");
        }
        let mut app = App {
            board,
            settings: Settings::DEFAULT,
            store: Store::new(),
            photography,
            setup: Setup::default(),
            page: Page::Menu,
            at: 0,
            stale: true,
            used: Instant::now(),
            plugged: Instant::now(),
            logged: (None, Instant::now()),
            dark: false,
            power_down: None,
        };
        app.board.display.set_palette(&ui::palette());
        // every page is drawn on a change only: in step with the panel, as the live picture is
        app.board.display.set_tear_free(true);
        app.look_for_card();
        app.apply_volume();
        app
    }

    fn look_for_card(&mut self) {
        if let Some(found) = self.store.look() {
            self.settings = found;
            self.apply_volume();
        }
    }
    fn apply_volume(&self) {
        sound::set_volume(self.settings.volume as u32 * 100 / VOLUME_MAX as u32);
    }

    fn draw_menu(&mut self) {
        let t = self.settings.lang.text();
        let frame = &mut self.board.frame;
        ui::clear(frame, 0, 0, 320, 240, Style::Text);
        for (i, &(page, icon)) in ENTRIES.iter().enumerate() {
            let x = 16 + 152 * i as i32;
            let style = if i == self.at { Style::Selected } else { Style::Card };
            ui::clear(frame, x, 56, 136, 128, style);
            ui::icon(frame, icon, x + 36, 78, 4, style);
            let name = if page == Page::Photo { t.photo } else { t.settings };
            ui::centred(frame, &font::TEXT, name, x + 68, 154, style);
        }
    }

    fn go(&mut self, page: Page) {
        println!("camera: page {}", match page { Page::Menu => "menu", Page::Photo => "photo", Page::Settings => "settings" });
        if self.page == Page::Photo {
            self.photography.close();
        }
        self.page = page;
        self.stale = true;
        self.look_for_card();
        match page {
            Page::Photo => {
                self.store.prepare();
                self.photography.open(&mut self.board, &self.settings)
            }
            Page::Settings => self.setup = Setup::default(),
            Page::Menu => {}
        }
    }

    fn key(&mut self, key: Key) {
        match self.page {
            Page::Menu => match key {
                Key::Up | Key::Down => self.at = setup::step(self.at, ENTRIES.len(), key),
                Key::Shutter => self.go(ENTRIES[self.at].0),
                _ => {}
            },
            Page::Photo => match key {
                Key::Shutter => self.photography.shoot = true,
                Key::Print => {
                    self.settings.print = !self.settings.print;
                    self.photography.toggled_print(&self.settings);
                    self.store.save_settings(self.settings);
                }
                Key::M => self.photography.other_lens(&mut self.board, &self.settings),
                Key::Back => self.go(Page::Menu),
                Key::Up | Key::Down => self.photography.zoom(key == Key::Up),
                _ => {}
            },
            Page::Settings => {
                let before = self.settings;
                let stay = self.setup.key(key, &mut self.settings);
                if self.settings != before {
                    self.apply_volume();
                    self.store.save_settings(self.settings);
                }
                if !stay {
                    self.go(Page::Menu);
                }
            }
        }
        self.stale = true;
    }

    fn sleep(&mut self, dark: bool) {
        println!("camera: screen {}", if dark { "off" } else { "on" });
        self.dark = dark;
        apx::backlight(!dark);
        if self.page == Page::Photo {
            if dark { self.photography.close() } else { self.photography.open(&mut self.board, &self.settings) }
        }
        self.stale = true;
    }

    fn step(&mut self) {
        apx::service();
        while let Some(event) = self.board.keys.next_event() {
            if event.key == Key::Power {
                self.power_down = event.pressed.then(Instant::now);
            }
            if !event.pressed {
                continue;
            }
            self.used = Instant::now();
            println!("camera: key {}", event.key.name());
            if self.dark {
                self.sleep(false);
            } else if event.key != Key::Power {
                sound::play(1, Tone::new(Wave::Triangle, 1200, 30).volume(100));
                self.key(event.key);
                self.used = Instant::now(); // a print takes a while
            }
        }
        if self.power_down.is_some_and(|since| since.ms_since() >= 2000) {
            apx::power_off();
        }
        // ticks wrap after 36 hours, far past the longest wait here
        let idle = self.used.ticks_since() / apx::time::TICK_HZ;
        // never while a computer is connected
        if apx::computer_connected() {
            self.plugged = Instant::now();
        }
        let unplugged = self.plugged.ticks_since() / apx::time::TICK_HZ;
        if self.settings.off != 0 && idle.min(unplugged) >= 60 * self.settings.off as u32 {
            println!("camera: unused for {} min", self.settings.off);
            apx::power_off();
        }
        if !self.dark && self.settings.saver != 0 && idle >= 60 * self.settings.saver as u32 {
            self.sleep(true);
        }
        if let Some(b) = apx::battery::read()
            && self.logged.0 != Some((b.level, b.external))
            && (self.logged.0.is_none() || self.logged.1.ms_since() > 5000)
        {
            println!("camera: battery {} mV, level {}, external power {}", b.millivolts, b.level, b.external);
            self.logged = (Some((b.level, b.external)), Instant::now());
            self.stale = true;
        }
        if self.dark {
            return;
        }
        match self.page {
            Page::Photo => self.photography.run(&mut self.board, &self.settings, &mut self.store),
            _ if !self.stale => {}
            _ => {
                if self.page == Page::Menu {
                    self.draw_menu();
                } else {
                    self.setup.draw(&mut self.board.frame, &self.settings);
                }
                self.stale = !self.board.display.present(&self.board.frame);
            }
        }
    }
}

#[unsafe(no_mangle)]
pub extern "C" fn main() -> ! {
    let mut app = App::new();
    println!("camera: build {}, printing {}", apx::BUILD_ID, if app.settings.print { "on" } else { "off" });
    loop {
        app.step();
    }
}
