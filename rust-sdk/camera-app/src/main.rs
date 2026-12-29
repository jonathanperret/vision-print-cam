//! The camera's application: the stock firmware's functions, in Rust on `apx`.
//!
//!   menu       UP, DOWN choose; SHUTTER opens
//!   Photo      SHUTTER take a photo (saved on the card, printed if printing is on), PRINT printing on or off, M the other lens (held: HDR on or off),
//!              UP, DOWN zoom, POWER the torch, BACK menu
//!   Video      SHUTTER start and stop (BACK stops too), M the other lens, UP, DOWN zoom, POWER the torch, BACK menu
//!   Applications  UP, DOWN choose a program of the card's `APPS` folder; SHUTTER starts it; BACK or M menu
//!                 `APPS/autostart.elf` is started by itself in place of the menu, unless PRINT is held
//!   Settings   UP, DOWN choose; SHUTTER opens and confirms; BACK or M goes back
//!   USB disk   (in the menu while a computer is connected) BACK, or ejecting on the computer, ends it
//!              A computer can ask for this page (tools/camput.py); the card then comes back by itself after 90 s without traffic
//!   Webcam     (likewise) M the other lens, UP, DOWN zoom; BACK, or unplugging, ends it. It opens by itself on any page, but not while
//!              filming, printing or ringing, when a program on the computer opens the camera, and goes back there when that is over
//!   anywhere   POWER held 1 s (the picture closes into the eye of a face): back to the camera application if it started the program, else off (in a program started from
//!              Applications, POWER held comes back here)
#![no_std]
#![no_main]
#![forbid(unsafe_op_in_unsafe_fn)]

extern crate alloc;

mod apps;
mod calibrate;
mod font;
mod horloge;
mod icons;
mod iris;
mod lang;
mod newyear;
mod order;
mod photo;
mod playback;
/// For flashwrite's spi.rs (saved.rs): what may be changed.
#[allow(dead_code)]
#[path = "../../flashwrite/src/guard.rs"]
mod guard;
mod saved;
mod settings;
mod setup;
mod store;
mod theme;
mod torch;
mod ui;
mod usb;
mod video;
mod webcam;
mod zoom;

use alloc::vec::Vec;
use apx::{
    Board, Key, Repeat,
    livedisk,
    println,
    usblink::{self, Handover},
    sound::{self, Note, Tone, Wave, note},
    time::Instant,
};
use photo::Photography;
use playback::Playback;
use settings::{Settings, VOLUME_MAX};
use setup::Setup;
use store::Store;
use icons::Picture;
use video::Video;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Page {
    Menu,
    Photo,
    Video,
    Play,
    Apps,
    Clock,
    Settings,
    /// The choice between the two things a computer can have.
    Computer,
    Usb,
    Webcam,
}

struct App {
    board: Board,
    settings: Settings,
    store: Store,
    photography: Photography,
    setup: Setup,
    playback: Playback,
    video: Video,
    apps: apps::Apps,
    clock: horloge::Horloge,
    /// The card on the computer.
    disk: Option<usb::Disk>,
    /// How many times the computer had asked for the camera's video when that was last seen to.
    opened: u32,
    /// The page to go back to from the webcam's, when the computer opened that.
    before: Option<Page>,
    /// Whether a computer is on the cable: the menu then has an entry for it.
    computer: bool,
    page: Page,
    /// The menu's selected entry, and the computer page's.
    at: usize,
    other: usize,
    /// The screen picture has to be drawn again.
    stale: bool,
    /// The starter's face is still on the screen: the menu opens out of its eye.
    opening: bool,
    /// The kernel has brought us back from a program, whose last picture is still on the screen: the menu opens out of the eye then too.
    back: bool,
    /// UP or DOWN held.
    repeat: Repeat,
    /// Since when M is down on the Photo page: released, it changes the lens; held, it switches HDR.
    lens_key: Option<Instant>,
    /// The last key, for the screen saver and the power-off.
    used: Instant,
    /// The last time a computer was on the cable: the power-off counts from then too.
    plugged: Instant,
    /// The battery as last logged (level, external power), and when.
    logged: (Option<(u8, bool)>, Instant),
    /// When the log last went to the card.
    logged_at: Instant,
    /// The screen is dark: the next key only wakes it.
    dark: bool,
}

fn step(next: &str) {
    println!("camera: starting: {next}");
    for _ in 0..50 {
        apx::service();
    }
}

/// How long a computer, or PRINT, has to call off `APPS/autostart.elf`; and how long a computer has to be there at all.
const CALL_OFF_MS: u32 = 1000;
const COMPUTER_MS: u32 = 700;

/// When the camera is switched on, as the menu opens out of the eye.
/// The starter plays it earlier if it finds the settings in the flash.
const CHIME: &[Note] = &{
    let (from, mut notes, mut i) = (splash::chime::NOTES, [note(0, 0); 4], 0);
    while i < notes.len() {
        notes[i] = note(from[i].0, from[i].1);
        i += 1;
    }
    notes
};

/// M held this long on the Photo page switches HDR.
const HDR_HOLD_MS: u32 = 700;

/// The menu's tiles, four to a row (three with six or fewer): the page, its drawing and its colour.
/// The last one needs a computer on the cable.
const ENTRIES: [(Page, Picture, u8); 7] = [
    (Page::Photo, Picture::Camera, 0), (Page::Video, Picture::Video, 1), (Page::Play, Picture::Play, 2),
    (Page::Apps, Picture::Apps, 5), (Page::Clock, Picture::Clock, 1), (Page::Settings, Picture::Gear, 3), (Page::Computer, Picture::Computer, 4),
];
/// The two tiles of the computer's page.
const WITH_COMPUTER: [(Page, Picture, u8); 2] = [(Page::Usb, Picture::Usb, 4), (Page::Webcam, Picture::Webcam, 5)];

impl App {
    fn new() -> App {
        let origin = apps::origin();
        let opening = jt5295::rt::starter_shows();
        if origin.shown || opening {
            jt5295::lcd::already_up();
        }
        if let Some(period) = jt5295::rt::starter_period().filter(|_| opening) {
            jt5295::lcd::period_known(period);
        }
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
            video: Video::new(),
            apps: apps::Apps::new(origin),
            clock: Default::default(),
            disk: None,
            opened: 0,
            before: None,
            computer: false,
            page: Page::Menu,
            // the return from a program started on the Applications page: its tile is chosen
            at: if origin.returned { ENTRIES.iter().position(|e| e.0 == Page::Apps).unwrap_or(0) } else { 0 },
            other: 0,
            stale: true,
            opening,
            back: origin.shown,
            repeat: Repeat::new(),
            lens_key: None,
            used: Instant::now(),
            plugged: Instant::now(),
            logged: (None, Instant::now()),
            logged_at: Instant::now(),
            dark: false,
        };
        // every page is drawn on a change only: in step with the panel, as the live picture is
        app.board.display.set_tear_free(true);
        // (each step said and sent before it is tried: a computer following the log then has the last one of a start that fails)
        step("the card");
        app.look_for_card();
        if let Some(kept) = app.store.settings() {
            app.settings = kept;
        }
        app.apply_settings();
        app.clock.start(&app.settings, jt5295::cold::alarm_at_start());
        app
    }

    /// From here on the card is a read-only disk of whatever computer is plugged in.
    fn open_to_computer(&mut self) {
        if !livedisk::running() {
            step("the disk");
            livedisk::start(true);
        }
        usblink::offer_handover();
    }

    fn look_for_card(&mut self) {
        if let Some(found) = self.store.look() {
            self.settings = found;
            self.apply_settings();
        }
    }
    /// The volume and the theme's colours.
    fn apply_settings(&mut self) {
        self.board.display.set_palette(&ui::palette(self.settings.new_year));
        sound::set_volume(self.settings.volume as u32 * 100 / VOLUME_MAX as u32);
    }

    /// How many of the menu's tiles can be chosen.
    fn entries(&self) -> usize {
        ENTRIES.len() - !self.computer as usize
    }

    fn draw_menu(&mut self) {
        let t = self.settings.lang.text();
        let frame = &mut self.board.frame;
        theme::background(frame);
        let per_row = if ENTRIES.len() > 6 { 4 } else { 3 };
        let w = 320 / per_row - 6;
        let tiles: Vec<theme::Tile> = ENTRIES.iter().enumerate().map(|(i, &(page, picture, colour))| {
            let (row, column) = (i as i32 / per_row, i as i32 % per_row);
            let columns = (ENTRIES.len() as i32 - per_row * row).min(per_row);
            let name = match page {
                Page::Photo => t.photo,
                Page::Video => t.video,
                Page::Play => t.play,
                Page::Apps => t.apps,
                Page::Clock => horloge::words(self.settings.lang).clock,
                Page::Computer => t.computer,
                _ => t.settings,
            };
            theme::Tile {
                x: 160 - ((w + 6) * columns - 6) / 2 + (w + 6) * column,
                y: 6 + 118 * row,
                w,
                h: 110,
                picture,
                name,
                colour: (page != Page::Computer || self.computer).then_some(colour),
            }
        }).collect();
        // the chosen one last: its ring goes over what is beside it
        for (i, tile) in tiles.iter().enumerate().filter(|&(i, _)| i != self.at) {
            tile.draw(frame, i == self.at);
        }
        tiles[self.at].draw(frame, true);
    }

    fn draw_computer(&mut self) {
        let t = self.settings.lang.text();
        let frame = &mut self.board.frame;
        theme::background(frame);
        theme::centred(frame, theme::Pair::InkOnCream, &font::BIG, t.computer, 160, 10);
        for (i, ((_, picture, colour), name)) in WITH_COMPUTER.into_iter().zip([t.usb_disk, t.webcam]).enumerate() {
            let tile = theme::Tile { x: 10 + 156 * i as i32, y: 52, w: 144, h: 150, picture, name, colour: Some(colour) };
            tile.draw(frame, i == self.other);
        }
    }

    fn go(&mut self, page: Page) {
        println!("camera: page {}", match page { Page::Menu => "menu", Page::Video => "video", Page::Photo => "photo", Page::Play => "play back", Page::Apps => "applications", Page::Clock => "clock", Page::Settings => "settings", Page::Computer => "computer", Page::Usb => "usb disk", Page::Webcam => "webcam" });
        if self.page == Page::Video {
            self.video.close(self.photography.camera());
        }
        if self.page == Page::Photo || self.page == Page::Video {
            self.photography.close();
        }
        if self.page == Page::Apps {
            self.apps.close();
        }
        self.page = page;
        self.lens_key = None;
        self.stale = true;
        if matches!(page, Page::Usb | Page::Play | Page::Video | Page::Webcam | Page::Apps) {
            if self.store.pending() > 1 {
                photo::notice(&mut self.board, self.settings.lang.text().saving);
            }
            self.photography.finish(&self.settings, &mut self.store);
        }
        self.look_for_card();
        match page {
            Page::Photo => {
                self.store.prepare();
                self.photography.open(&mut self.board, &self.settings, self.store.present())
            }
            Page::Video => {
                self.photography.open_whole(&mut self.board, &self.settings);
                self.video.open(self.photography.camera());
            }
            Page::Settings => self.setup = Setup::default(),
            Page::Clock => self.clock.open(),
            Page::Apps => self.apps.open(&mut self.store),
            Page::Computer => self.other = 0,
            Page::Play => self.playback.open(&self.settings, &mut self.store),
            Page::Usb => match { self.store.save_log(); self.store.take() }.and_then(|card| {
                // the computer sees the camera go and come back, with a card it may write
                usb::Disk::start(card)
            }) {
                Ok(disk) => {
                    self.disk = Some(disk);
                    usblink::card_given(true);
                }
                Err(e) => {
                    println!("camera: usb disk: {e:?}");
                    self.page = Page::Menu;
                    usblink::card_given(false);
                }
            },
            Page::Webcam => {
                self.photography.open_whole(&mut self.board, &self.settings);
                let before = self.before.take();
                usblink::busy_with(Some(Handover::Webcam));
                let why = if before.is_some() { webcam::Why::Asked } else { webcam::Why::Chosen };
                let end = self.video.webcam(&mut self.board, &self.settings, &mut self.store, &mut self.photography, why);
                usblink::busy_with(None);
                self.after_webcam(&end);
                self.go(before.unwrap_or(Page::Menu));
            }
            Page::Menu => {}
        }
    }

    /// A program on the computer has opened the camera: it gets pictures and sound, on the webcam's page or beside its card.
    fn stream(&mut self) {
        println!("camera: the computer opens the camera");
        if self.dark {
            self.sleep(false);
        }
        let Some(disk) = &mut self.disk else {
            self.before = Some(self.page);
            return self.go(Page::Webcam);
        };
        let end = self.video.webcam(&mut self.board, &self.settings, &mut self.store, &mut self.photography, webcam::Why::Beside(disk));
        self.after_webcam(&end);
        self.stale = true;
        // the card is back: a computer that looks goes on doing so, on the webcam's page; unless it had not ejected the card, and then
        // it has seen the camera leave
        if let webcam::End::Left | webcam::End::CardBack = end {
            self.leave_disk();
            if apx::computer_connected() {
                self.stream();
            }
        }
    }
    fn after_webcam(&mut self, end: &webcam::End) {
        if let webcam::End::Off = end {
            self.off(true);
        }
        self.opened = apx::webcam::opened();
        self.repeat = Repeat::new();
        self.used = Instant::now();
        self.photography.close();
    }

    /// Gives the card back: the computer may have changed the settings file and the photos.
    fn leave_disk(&mut self) {
        if let Some(disk) = self.disk.take() {
            match disk.stop() {
                Ok(card) => self.store.give(card),
                Err(e) => println!("camera: card after the usb disk: {e:?}"),
            }
            usblink::card_given(false);
            if let Some(found) = self.store.reread() {
                self.settings = found;
                self.apply_settings();
            }
        }
        self.go(Page::Menu);
    }

    /// A computer has asked for the card: the USB disk page, as from the menu.
    fn lend(&mut self) {
        if self.dark {
            self.sleep(false);
        }
        self.used = Instant::now();
        self.repeat = Repeat::new();
        if self.page != Page::Usb {
            self.go(Page::Usb);
        }
        match &mut self.disk {
            Some(disk) => disk.asked(),
            None => usblink::card_given(false),
        }
    }

    fn format(&mut self) {
        let t = self.settings.lang.text();
        self.photography.finish(&self.settings, &mut self.store);
        photo::notice(&mut self.board, t.formatting);
        // whatever the computer remembers of the card is of no use afterwards
        livedisk::stale();
        self.setup.message = Some(match self.store.format() {
            Ok(()) => {
                println!("camera: card formatted");
                self.store.save_settings(self.settings); // the one file that was worth keeping
                t.formatted
            }
            Err(e) => {
                println!("camera: card not formatted: {e:?}");
                photo::card_trouble(t, e)
            }
        });
    }

    fn key(&mut self, key: Key) {
        match self.page {
            Page::Webcam => {}
            Page::Menu => match key {
                Key::Up | Key::Down => self.at = setup::step(self.at, self.entries(), key),
                Key::Shutter => self.go(ENTRIES[self.at].0),
                _ => {}
            },
            Page::Computer => match key {
                Key::Up | Key::Down => self.other = 1 - self.other,
                Key::Shutter => self.go(WITH_COMPUTER[self.other].0),
                Key::Back | Key::M => self.go(Page::Menu),
                _ => {}
            },
            Page::Photo => match key {
                Key::Shutter => self.photography.shoot = self.photography.shoot.saturating_add(1),
                Key::Print => {
                    self.settings.print = !self.settings.print;
                    self.photography.toggled_print(&self.settings);
                    self.store.save_settings(self.settings);
                }
                Key::M => self.photography.other_lens(&mut self.board, &self.settings, self.store.present(), false),
                Key::Back => self.go(Page::Menu),
                Key::Up | Key::Down => self.photography.zoom(key == Key::Up),
                _ => {}
            },
            Page::Video => match key {
                Key::Shutter => {
                    if let video::End::Off = self.video.record(&mut self.board, &self.settings, &mut self.store, &mut self.photography) {
                        self.off(true);
                    }
                    self.repeat = Repeat::new();
                }
                Key::M => self.photography.other_lens(&mut self.board, &self.settings, false, true),
                Key::Back => self.go(Page::Menu),
                Key::Up | Key::Down => self.video.marks.video(key == Key::Up, self.photography.camera()),
                _ => {}
            },
            Page::Play => {
                if !self.playback.key(key, &mut self.board, &self.settings, &mut self.store, &mut self.photography) {
                    self.go(Page::Menu);
                }
            }
            Page::Apps => match self.apps.key(key) {
                apps::Do::Stay => {}
                apps::Do::Leave => self.go(Page::Menu),
                apps::Do::Start => match self.clock.soon() {
                    Some((hour, minute)) if self.apps.warn(hour, minute) => self.stale = true,
                    _ => self.start_program(),
                },
                apps::Do::Reveal => self.apps.reveal(&mut self.store),
            },
            Page::Usb => {
                if key == Key::Back {
                    self.leave_disk();
                }
            }
            Page::Clock => match self.clock.key(key, &self.settings) {
                horloge::Do::Stay => {}
                horloge::Do::Leave => self.go(Page::Menu),
                horloge::Do::SetTime => {
                    self.go(Page::Settings);
                    self.setup = Setup::at_clock();
                }
                horloge::Do::Save(alarm) => {
                    self.settings.alarm = alarm;
                    self.settings.alarm_done = horloge::now().unwrap_or(0);
                    self.store.save_settings(self.settings);
                    self.clock.schedule(alarm);
                }
            },
            Page::Settings => {
                let before = self.settings;
                let stay = self.setup.key(key, &mut self.settings);
                if self.settings != before {
                    self.apply_settings();
                    self.store.save_settings(self.settings);
                }
                if core::mem::take(&mut self.setup.format) {
                    self.format();
                }
                if core::mem::take(&mut self.setup.keys) {
                    self.photography.finish(&self.settings, &mut self.store);
                    calibrate::run(&mut self.board, self.settings.lang, &mut self.store);
                    self.used = Instant::now();
                    self.repeat = Repeat::new();
                }
                if !stay {
                    self.go(Page::Menu);
                }
            }
        }
        self.stale = true;
    }

    /// The alarm: started when its time comes, whatever the page.
    fn watch_clock(&mut self) {
        match self.clock.poll(self.settings.alarm) {
            Some(true) => {
                self.used = Instant::now();
                if self.dark {
                    self.sleep(false);
                }
                if self.page == Page::Usb {
                    self.leave_disk();
                } else if self.page != Page::Menu {
                    self.go(Page::Menu);
                }
                self.repeat = Repeat::new();
                self.stale = true;
            }
            Some(false) => self.stale |= self.page == Page::Clock,
            None => {}
        }
    }

    fn ring_over(&mut self, end: horloge::End) {
        match end {
            horloge::End::Snooze => {
                self.clock.snooze();
                self.settings.alarm_snooze = self.clock.next().unwrap_or(0);
                self.store.save_settings(self.settings);
            }
            horloge::End::Stop | horloge::End::GiveUp => {
                let before = self.settings.alarm;
                self.settings.alarm = self.clock.stop(before);
                self.settings.alarm_done = horloge::now().unwrap_or(0);
                self.store.save_settings(self.settings);
                if let horloge::End::Stop = end {
                    self.apply_settings();
                    self.ticket();
                }
            }
        }
        self.apply_settings();
        self.used = Instant::now();
        self.repeat = Repeat::new();
        self.stale = true;
    }

    /// Prints the alarm's ticket, if one is wanted.
    fn ticket(&mut self) {
        if self.settings.ticket == settings::TICKET_NONE {
            return;
        }
        self.photography.finish(&self.settings, &mut self.store);
        let frame = &mut self.board.frame;
        theme::background(frame);
        theme::picture(frame, theme::Pair::InkOnCream, Picture::Printer, 48, 136, 70);
        let line = alloc::format!("{} {}", apx::keyicon::Icon::Back.marker(), self.settings.lang.text().cancel);
        theme::centred(frame, theme::Pair::InkOnCream, &font::TEXT, &line, 160, 150);
        self.board.display.present(&self.board.frame);
        let photo = if self.settings.ticket == settings::TICKET_PHOTO { self.playback.newest_photo(&mut self.store) } else { None };
        let s = self.settings;
        match self.photography.print_ticket(&mut self.board, &s, |page| horloge::ticket(page, &s, photo)) {
            None => println!("alarm: ticket printed"),
            Some(why) => {
                println!("alarm: ticket not printed: {why}");
                photo::notice(&mut self.board, &why);
                let from = Instant::now();
                while from.ms_since() < 2500 {
                    apx::service();
                }
            }
        }
    }

    /// Lets the chosen program take our place. Comes back only if it could not be started.
    fn start_program(&mut self) {
        self.photography.finish(&self.settings, &mut self.store);
        println!("camera: leaving for a program");
        self.store.save_log();
        // whatever runs next starts USB afresh
        livedisk::stop();
        self.store.release();
        self.apps.start(&mut self.board, self.settings.lang.text());
        self.look_for_card();
        livedisk::start(true);
        self.repeat = Repeat::new();
    }

    /// `APPS/autostart.elf` takes the menu's place when the application starts, for whoever tries a program again and again: not on the way
    /// back from a program (it would never end), nor with PRINT held, by a finger or by a computer
    /// (`stay` of tools/camtest.py), which has a moment for it. One that cannot be started leaves the Applications page saying so.
    fn autostart(&mut self) {
        if self.apps.returned {
            println!("camera: autostart: not after a program");
        } else if !self.apps.autostart(&mut self.store) {
            println!("camera: autostart: no APPS/autostart.elf");
        } else if self.called_off() {
            println!("camera: autostart: skipped, PRINT is held");
        } else {
            println!("camera: autostart: APPS/autostart.elf");
            self.start_program();
            self.page = Page::Apps;
        }
    }

    /// The camera has just been switched on with SHUTTER held, POWER let go before: while it is down it hides every other key. (Let go only once the menu is
    /// there, SHUTTER counts as pressed on the menu, whose first tile is the Photo page.)
    fn shutter_held(&self) -> bool {
        self.opening && (0..3).all(|_| {
            jt5295::time::delay_ms(1);
            jt5295::keys::read_ladder().and_then(Key::from_ladder) == Some(Key::Shutter)
        })
    }
    fn straight_to_photo(&mut self) {
        println!("camera: SHUTTER is held: the Photo page");
        self.opening = false;
        self.go(Page::Photo);
        // it has done its work: not a photo
        let start = Instant::now();
        while !self.board.keys.held(Key::Shutter) && start.ms_since() < 60 {
            apx::service();
        }
        while self.board.keys.next_event().is_some() {}
    }

    /// Whether PRINT is held within the next second.
    fn called_off(&mut self) -> bool {
        let start = Instant::now();
        println!("camera: autostart: PRINT calls it off");
        loop {
            apx::service();
            if self.board.keys.held(Key::Print) {
                // the press has done its work
                while self.board.keys.next_event().is_some() {}
                return true;
            }
            let ms = start.ms_since();
            if ms >= CALL_OFF_MS || ms >= COMPUTER_MS && !apx::computer_connected() {
                return false;
            }
        }
    }

    /// Turns the camera off; on a POWER key, back to the camera application if that started the program.
    fn off(&mut self, asked: bool) -> ! {
        if self.disk.is_some() {
            self.leave_disk();
        }
        self.photography.finish(&self.settings, &mut self.store);
        println!("camera: turning off");
        self.photography.torch.off();
        self.store.save_log();
        if asked {
            apx::exit();
        }
        apx::power_off();
    }

    fn sleep(&mut self, dark: bool) {
        println!("camera: screen {}", if dark { "off" } else { "on" });
        self.dark = dark;
        apx::backlight(!dark);
        if self.page == Page::Photo || self.page == Page::Video {
            if dark { self.photography.close() } else { self.photography.open(&mut self.board, &self.settings, self.store.present()) }
        }
        self.stale = true;
    }

    fn step(&mut self) {
        apx::service();
        if usblink::handover_asked() {
            self.lend();
        }
        if apx::webcam::opened() != self.opened && !self.clock.ringing() {
            self.opened = apx::webcam::opened();
            // (unless it was closed again meanwhile, during a print say)
            if apx::webcam::watched() {
                self.stream();
            }
        }
        // what the computer reads and writes on the card; short turns while a live picture runs
        let turn = if self.page == Page::Photo { livedisk::TURN } else { 4 * livedisk::TURN };
        // new and deleted files are shown to the computer on the menu, once all are written
        livedisk::serve(turn, self.store.saving(), self.page == Page::Menu);
        self.watch_clock();
        if let Some(end) = self.clock.unanswered() {
            println!("alarm: unanswered");
            self.ring_over(end);
        }
        while let Some(event) = self.board.keys.next_event() {
            if self.clock.ringing() {
                if event.pressed && let Some(end) = self.clock.ring_key(event.key) {
                    println!("camera: key {}", event.key.name());
                    self.ring_over(end);
                }
                continue;
            }
            if (self.page == Page::Photo || self.page == Page::Video) && !self.dark {
                self.photography.torch.event(&event);
            }
            self.repeat.event(&event);
            // on the Photo page M acts when it is released, unless it was held (HDR)
            let released = !event.pressed && event.key == Key::M && self.lens_key.take().is_some();
            if !event.pressed && !released {
                continue;
            }
            self.used = Instant::now();
            if event.pressed {
                println!("camera: key {}", event.key.name());
            }
            if self.dark {
                self.repeat = Repeat::new(); // it only wakes
                self.sleep(false);
            } else if event.key != Key::Power {
                if event.pressed {
                    sound::play(1, Tone::new(Wave::Triangle, 1200, 30).volume(100));
                }
                if event.pressed && event.key == Key::M && self.page == Page::Photo {
                    self.lens_key = Some(Instant::now());
                } else {
                    self.lens_key = None;
                    self.key(event.key);
                }
                self.used = Instant::now(); // a print takes a while
            }
        }
        if self.lens_key.is_some_and(|since| since.ms_since() >= HDR_HOLD_MS) {
            self.lens_key = None;
            self.settings.hdr = !self.settings.hdr;
            println!("camera: hdr {}", if self.settings.hdr { "on" } else { "off" });
            self.photography.toggled_hdr(&self.settings);
            self.store.save_settings(self.settings);
        }
        // zoom in small steps; lists and fields slower at first, then fast (the year and the minutes are long ways)
        let page = self.page;
        let pace = move |n| match page {
            Page::Photo | Page::Video => zoom::PACE_MS,
            _ if n < 8 => 160,
            _ => 60,
        };
        if let Some(key) = self.repeat.poll(pace) {
            self.used = Instant::now();
            self.key(key);
        }
        self.photography.zooming = self.repeat.held();
        self.photography.save(&self.settings, &mut self.store);
        // the log goes to the card when the keys have been still for a moment, and at once after a print that failed
        let quiet = self.used.ms_since() >= 3000 && self.logged_at.ms_since() >= 10_000;
        if (quiet || core::mem::take(&mut self.photography.trouble)) && !self.store.saving() {
            self.store.save_log();
            self.logged_at = Instant::now();
        }
        if self.board.quit_asked() {
            self.off(true);
        }
        if self.page == Page::Photo && !self.clock.ringing() && self.photography.watch_midnight(&self.settings) {
            self.used = Instant::now();
            if self.dark {
                self.sleep(false);
            }
        }
        // ticks wrap after 36 hours, far past the longest wait here
        let idle = self.used.ticks_since() / apx::time::TICK_HZ;
        // never while a computer is connected, or while an alarm is to ring (the screen may go dark)
        // (two seconds of grace: the bus is left and joined again around the USB disk, and after a program that could not be started)
        let computer = apx::computer_connected() || self.disk.is_some() || (self.computer && self.plugged.ms_since() < 2000);
        if computer != self.computer {
            self.computer = computer;
            self.at = self.at.min(self.entries() - 1);
            if !computer && self.page == Page::Computer {
                self.go(Page::Menu);
            }
            self.stale = true;
        }
        if apx::computer_connected() || self.disk.is_some() {
            self.plugged = Instant::now();
        }
        let unplugged = self.plugged.ticks_since() / apx::time::TICK_HZ;
        if self.settings.off != 0 && !self.clock.ringing() && idle.min(unplugged) >= 60 * self.settings.off as u32 {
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
        if self.clock.ringing() {
            self.used = Instant::now();
            self.clock.sound(self.settings.volume as u32 * 100 / VOLUME_MAX as u32);
            self.clock.draw_ringing(&mut self.board.frame, &self.settings);
            self.board.display.present(&self.board.frame);
            return;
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
            Page::Video => {
                let lit = self.photography.torch.lit;
                self.video.preview(&mut self.board, self.photography.camera(), lit, self.repeat.held())
            }
            Page::Play if self.stale => {
                let picture = self.playback.draw(&self.settings, &mut self.store, &mut self.photography);
                self.stale = !self.board.display.present_picture(picture);
            }
            _ if !self.stale => {}
            Page::Apps => self.stale = !self.apps.present(&mut self.board, &mut self.store, self.settings.lang.text()),
            Page::Clock => {
                self.clock.draw(&mut self.board.frame, &self.settings);
                self.stale = !self.board.display.present(&self.board.frame);
            }
            _ => {
                match (&self.disk, self.page) {
                    (Some(disk), _) => disk.draw(&mut self.board.frame, self.settings.lang, false),
                    (None, Page::Menu) => self.draw_menu(),
                    (None, Page::Computer) => self.draw_computer(),
                    _ => self.setup.draw(&mut self.board.frame, &self.settings),
                }
                let (opening, back) = (core::mem::take(&mut self.opening), core::mem::take(&mut self.back));
                let menu = self.page == Page::Menu && self.disk.is_none();
                if back && menu {
                    self.open_eye();
                } else if opening && menu {
                    // (at the volume of the settings, which are read by now; the speaker plays by itself while the eye opens)
                    if !jt5295::rt::starter_sounds() {
                        sound::melody(0, CHIME, Wave::Triangle, 200);
                    }
                    self.open_eye();
                    self.store.move_in(self.settings);
                }
                self.stale = !self.board.display.present(&self.board.frame);
            }
        }
    }

    /// The picture in the frame opens out of the eye of the starter's face.
    fn open_eye(&mut self) {
        const TICKS: u32 = apx::time::TICK_HZ * 35 / 100;
        // to the corner farthest from the eye
        const WHOLE: i32 = splash::FARTHEST;
        let mut face: alloc::boxed::Box<splash::Pixels> = alloc::vec![0; splash::WIDTH * splash::HEIGHT].try_into().unwrap();
        splash::draw(&mut face, splash::Order::Rows, &splash::AWAKE);
        let display = &mut self.board.display;
        if !display.lay(&face, splash::colour) {
            return;
        }
        let start = Instant::now();
        loop {
            let t = (start.ticks_since() * 256 / TICKS).min(256) as i32;
            // slow, then faster and faster
            if !display.open(&self.board.frame, splash::EYE, splash::EYE_RADIUS + ((WHOLE - splash::EYE_RADIUS) * t * t >> 16)) || t == 256 {
                return;
            }
            apx::service();
        }
    }
}

#[unsafe(no_mangle)]
pub extern "C" fn main() -> ! {
    let mut app = App::new();
    println!("camera: build {}, printing {}", apx::BUILD_ID, if app.settings.print { "on" } else { "off" });
    if jt5295::rt::starter_shows() {
        // SAFETY: written by the starter just before it entered this program, whose heap has not come there.
        let [control, count] = unsafe { (jt5295::audio::LEFT_TIMER as *const [u32; 2]).read_volatile() };
        println!("camera: the starter found timer 0 at {count} (control {control:x}): {} ms", (count * 1000) >> 15);
    }
    // Before the disk: the camera goes off the bus and comes back as one, and a computer needs about a second to see it again. The debug link
    // has been there since the start.
    if app.shutter_held() {
        app.straight_to_photo();
    } else {
        app.autostart();
    }
    app.open_to_computer();
    loop {
        app.step();
    }
}
