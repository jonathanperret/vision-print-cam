//! The camera's application: the stock firmware's functions, in Rust on `apx`.
//!
//!   menu       UP, DOWN choose; SHUTTER opens
//!   Photo      SHUTTER take a photo (saved on the card, printed if printing is on), PRINT printing on or off, M the other lens,
//!              UP, DOWN zoom, BACK menu
//!   Settings   UP, DOWN choose; SHUTTER opens and confirms; BACK or M goes back
//!   USB disk   (in the menu while a computer is connected) BACK, or ejecting on the computer, ends it
//!   anywhere   POWER held two seconds: back to the card launcher if it started the program, else off
#![no_std]
#![forbid(unsafe_op_in_unsafe_fn)]

extern crate alloc;

mod font;
mod lang;
mod photo;
mod playback;
mod settings;
mod setup;
mod store;
mod ui;
mod usb;

use apx::{
    Board, Key, Repeat,
    livedisk::{self, Notice},
    println,
    sound::{self, Tone, Wave},
    time::Instant,
};
use photo::Photography;
use playback::Playback;
use settings::{Settings, VOLUME_MAX};
use setup::Setup;
use store::Store;
use ui::{Icon, Style};

#[derive(Clone, Copy, PartialEq, Eq)]
enum Page {
    Menu,
    Photo,
    Play,
    Settings,
    Usb,
}

struct App {
    board: Board,
    settings: Settings,
    store: Store,
    photography: Photography,
    setup: Setup,
    playback: Playback,
    /// The card on the computer.
    disk: Option<usb::Disk>,
    /// Whether a computer is on the cable: the menu then has an entry for it.
    computer: bool,
    page: Page,
    /// The menu's selected entry.
    at: usize,
    /// The screen picture has to be drawn again.
    stale: bool,
    /// UP or DOWN held.
    repeat: Repeat,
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

/// The menu; the last entry only while a computer is connected.
const ENTRIES: [(Page, Icon); 4] = [(Page::Photo, Icon::Camera), (Page::Play, Icon::Play), (Page::Settings, Icon::Gear), (Page::Usb, Icon::Usb)];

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
            playback: Playback::new(),
            disk: None,
            computer: false,
            page: Page::Menu,
            at: 0,
            stale: true,
            repeat: Repeat::new(),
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
        // from here on the card is a read-only disk of whatever computer is plugged in
        livedisk::start();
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

    fn entries(&self) -> &'static [(Page, Icon)] {
        &ENTRIES[..if self.computer { 4 } else { 3 }]
    }

    fn draw_menu(&mut self) {
        let t = self.settings.lang.text();
        let entries = self.entries();
        let frame = &mut self.board.frame;
        ui::clear(frame, 0, 0, 320, 240, Style::Text);
        let width = 320 / entries.len() as i32;
        for (i, &(page, icon)) in entries.iter().enumerate() {
            let x = width * i as i32 + 6;
            let style = if i == self.at { Style::Selected } else { Style::Card };
            ui::clear(frame, x, 56, width - 12, 128, style);
            ui::icon(frame, icon, x + (width - 12) / 2 - 32, 78, 4, style);
            let name = match page {
                Page::Photo => t.photo,
                Page::Play => t.play,
                Page::Usb => t.usb_disk,
                _ => t.settings,
            };
            let font = if ui::width(&font::TEXT, name) < width - 12 { &font::TEXT } else { &font::SMALL };
            let centre = x + (width - 12) / 2;
            // a name too wide for its tile takes two lines
            match name.split_once(' ').filter(|_| ui::width(font, name) > width - 14) {
                Some((first, second)) => {
                    ui::centred(frame, font, first, centre, 148, style);
                    ui::centred(frame, font, second, centre, 164, style);
                }
                None => ui::centred(frame, font, name, centre, 154, style),
            }
        }
        if self.computer {
            // M: when the computer is told of new files on its disk
            let value = match livedisk::notice() {
                Notice::Never => t.notice_never,
                Notice::EachFile => t.notice_each,
                Notice::WhenQuiet => t.notice_quiet,
            };
            let line = alloc::format!("Ⓜ {}: {value}", t.disk_notice);
            let font = if ui::width(&font::TEXT, &line) < 316 { &font::TEXT } else { &font::SMALL };
            ui::centred(frame, font, &line, 160, 204, Style::Text);
        }
    }

    fn go(&mut self, page: Page) {
        println!("camera: page {}", match page { Page::Menu => "menu", Page::Photo => "photo", Page::Play => "play back", Page::Settings => "settings", Page::Usb => "usb disk" });
        if self.page == Page::Photo {
            self.photography.close();
        }
        self.page = page;
        self.stale = true;
        if page == Page::Usb || page == Page::Play {
            if self.store.pending() > 1 {
                photo::notice(&mut self.board, self.settings.lang.text().saving);
            }
            self.photography.finish(&self.settings, &mut self.store);
        }
        self.look_for_card();
        match page {
            Page::Photo => {
                self.store.prepare();
                self.photography.open(&mut self.board, &self.settings)
            }
            Page::Settings => self.setup = Setup::default(),
            Page::Play => self.playback.open(&self.settings, &mut self.store),
            Page::Usb => match self.store.take().and_then(|card| {
                // the page first: leaving the bus and joining it again takes a while
                usb::page(&mut self.board.frame, self.settings.lang, false);
                self.board.display.present(&self.board.frame);
                // this page's disk is another one, which the computer may write
                livedisk::stop();
                usb::Disk::start(card)
            }) {
                Ok(disk) => self.disk = Some(disk),
                Err(e) => {
                    println!("camera: usb disk: {e:?}");
                    self.page = Page::Menu;
                    livedisk::start();
                }
            },
            Page::Menu => {}
        }
    }

    /// Gives the card back: the computer may have changed the settings file and the photos.
    fn leave_disk(&mut self) {
        if let Some(disk) = self.disk.take() {
            match disk.stop() {
                Ok(card) => self.store.give(card),
                Err(e) => println!("camera: card after the usb disk: {e:?}"),
            }
            livedisk::start();
            if let Some(found) = self.store.reread() {
                self.settings = found;
                self.apply_volume();
            }
        }
        self.go(Page::Menu);
    }

    fn key(&mut self, key: Key) {
        match self.page {
            Page::Menu => match key {
                Key::Up | Key::Down => self.at = setup::step(self.at, self.entries().len(), key),
                Key::Shutter => self.go(self.entries()[self.at].0),
                Key::M if self.computer => livedisk::set_notice(match livedisk::notice() {
                    Notice::Never => Notice::EachFile,
                    Notice::EachFile => Notice::WhenQuiet,
                    Notice::WhenQuiet => Notice::Never,
                }),
                _ => {}
            },
            Page::Photo => match key {
                Key::Shutter => self.photography.shoot = self.photography.shoot.saturating_add(1),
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
            Page::Play => {
                if !self.playback.key(key, &mut self.board, &self.settings, &mut self.store, &mut self.photography) {
                    self.go(Page::Menu);
                }
            }
            Page::Usb => {
                if key == Key::Back {
                    self.leave_disk();
                }
            }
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

    /// Turns the camera off; on a POWER key, back to the card launcher if that started the program.
    fn off(&mut self, asked: bool) -> ! {
        self.photography.finish(&self.settings, &mut self.store);
        if asked {
            apx::exit();
        }
        apx::power_off();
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
        // the computer's reads of the card; short turns while a live picture runs
        let turn = if self.page == Page::Photo { livedisk::TURN } else { 4 * livedisk::TURN };
        livedisk::serve(turn, self.store.saving());
        while let Some(event) = self.board.keys.next_event() {
            self.repeat.event(&event);
            if event.key == Key::Power {
                self.power_down = event.pressed.then(Instant::now);
            }
            if !event.pressed {
                continue;
            }
            self.used = Instant::now();
            println!("camera: key {}", event.key.name());
            if self.dark {
                self.repeat = Repeat::new(); // it only wakes
                self.sleep(false);
            } else if event.key != Key::Power {
                sound::play(1, Tone::new(Wave::Triangle, 1200, 30).volume(100));
                self.key(event.key);
                self.used = Instant::now(); // a print takes a while
            }
        }
        // zoom in small steps; lists and fields slower at first, then fast (the year and the minutes are long ways)
        let page = self.page;
        let pace = move |n| match page {
            Page::Photo => 80,
            _ if n < 8 => 160,
            _ => 60,
        };
        if let Some(key) = self.repeat.poll(pace) {
            self.used = Instant::now();
            self.key(key);
        }
        self.photography.zooming = self.repeat.held();
        self.photography.save(&self.settings, &mut self.store);
        if self.power_down.is_some_and(|since| since.ms_since() >= 2000) {
            self.off(true);
        }
        // ticks wrap after 36 hours, far past the longest wait here
        let idle = self.used.ticks_since() / apx::time::TICK_HZ;
        // never while a computer is connected
        // (two seconds of grace: the bus is left and joined again around the USB disk, which looks after the cable itself)
        let computer = apx::computer_connected() || self.disk.is_some() || (self.computer && self.plugged.ms_since() < 2000);
        if computer != self.computer {
            self.computer = computer;
            self.at = self.at.min(self.entries().len() - 1);
            self.stale = true;
        }
        if apx::computer_connected() || self.disk.is_some() {
            self.plugged = Instant::now();
        }
        let unplugged = self.plugged.ticks_since() / apx::time::TICK_HZ;
        if self.settings.off != 0 && idle.min(unplugged) >= 60 * self.settings.off as u32 {
            println!("camera: unused for {} min", self.settings.off);
            self.off(false);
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
        if let Some(disk) = &mut self.disk {
            let (changed, over) = disk.poll();
            self.stale |= changed;
            if over {
                self.leave_disk();
            }
        }
        if self.dark {
            return;
        }
        if self.page == Page::Play {
            self.stale |= self.playback.expired();
        }
        match self.page {
            Page::Photo => self.photography.run(&mut self.board, &self.settings, &mut self.store),
            Page::Play if self.stale => {
                let picture = self.playback.draw(&self.settings, &mut self.store, &mut self.photography);
                self.stale = !self.board.display.present_picture(picture);
            }
            _ if !self.stale => {}
            _ => {
                match (&self.disk, self.page) {
                    (Some(disk), _) => disk.draw(&mut self.board.frame, self.settings.lang),
                    (None, Page::Menu) => self.draw_menu(),
                    _ => self.setup.draw(&mut self.board.frame, &self.settings),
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
