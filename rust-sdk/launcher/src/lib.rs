//! The launcher: lists the `.APX` programs in the memory card's `APPS` folder and starts the chosen one.
//!
//! UP and DOWN choose (held: go on), SHUTTER or M starts, BACK reads the card again, POWER held three seconds turns the camera off.
//! `/APPS/AUTOBOOT.TXT` naming a file starts it after three seconds unless a key is pressed. The card is only read.
#![no_std]
#![forbid(unsafe_op_in_unsafe_fn)]

extern crate alloc;

mod draw;
#[rustfmt::skip]
mod font;

use alloc::{format, string::String, vec::Vec};
use apx::{
    Board, Key,
    card::{Card, CardError},
    launch::{self, LaunchError},
    println,
    time::{Instant, TICK_HZ},
};
use font::{BIG, NAME, SMALL};

const FRAME_TICKS: u32 = TICK_HZ / 30;
const TOP: i32 = 38;
const BOTTOM: i32 = 216;
const ROW: i32 = 44;
/// Positions move in 1/16 pixel.
const FINE: i32 = 16;

struct Program {
    file: String,
    title: String,
    size: u64,
    /// The header's check, once done: the list is on the screen before that.
    checked: Option<Result<(), LaunchError>>,
}

impl Program {
    fn path(&self) -> String {
        format!("/APPS/{}", self.file)
    }
}

/// `DEMO.APX` is shown as `Demo`; a name with digits or small letters stays as it is.
fn title(file: &str) -> String {
    let stem = &file[..file.len() - 4];
    if stem.bytes().all(|b| b.is_ascii_uppercase()) {
        let mut t = String::from(&stem[..1]);
        t.push_str(&stem[1..].to_ascii_lowercase());
        t
    } else {
        String::from(stem)
    }
}

fn is_program(file: &str) -> bool {
    let b = file.as_bytes();
    // Names in dots are what macOS leaves beside the files it copies.
    b.len() > 4 && b[0] != b'.' && b[b.len() - 4..].eq_ignore_ascii_case(b".APX")
}

fn reason(e: LaunchError) -> &'static str {
    match e {
        LaunchError::OtherBoard => "For another camera",
        LaunchError::Format | LaunchError::Damaged => "Damaged file",
        LaunchError::TooLarge => "Too large",
        _ => "Cannot be read",
    }
}

fn size(bytes: u64) -> String {
    let kb = bytes.div_ceil(1024) as u32;
    if kb < 1000 { format!("{kb} KB") } else { format!("{}.{} MB", kb / 1024, kb % 1024 * 10 / 1024) }
}

struct App {
    board: Board,
    card: Result<Card, CardError>,
    programs: Vec<Program>,
    selected: usize,
    /// Where the highlight and the list's top are now.
    mark: i32,
    scroll: i32,
    message: Option<(&'static str, Instant)>,
    power: Option<Instant>,
    /// Frames of the current movement, the time spent drawing and converting them, and since when.
    frames: u32,
    busy_us: u32,
    since: Instant,
}

/// One step of an ease-out towards `to`. Returns whether it moved.
fn ease(at: &mut i32, to: i32) -> bool {
    let d = to - *at;
    *at += if d.abs() < 8 { d } else { d * 2 / 5 };
    d != 0
}

impl App {
    fn read_card(&mut self) {
        self.programs.clear();
        // The old mount goes first: only one can exist.
        self.card = Err(CardError::NoCard);
        self.card = Card::mount();
        if let Ok(card) = &self.card
            && let Ok(dir) = card.read_dir("/APPS")
        {
            for e in dir.flatten().filter(|e| !e.is_dir && e.name.is_ascii() && is_program(&e.name)) {
                self.programs.push(Program { title: title(&e.name), size: e.size, file: e.name, checked: None });
            }
            self.programs.sort_by_key(|p| p.file.to_ascii_uppercase());
        }
        self.selected = self.selected.min(self.programs.len().saturating_sub(1));
        println!("launcher: card {:?}, {} programs", self.card.as_ref().map(|_| "ok"), self.programs.len());
    }

    fn scroll_target(&self) -> i32 {
        let view = BOTTOM - TOP;
        let all = self.programs.len() as i32 * ROW;
        (self.selected as i32 * ROW + ROW / 2 - view / 2).clamp(0, (all - view).max(0)) * FINE
    }

    fn animate(&mut self) -> bool {
        let to = self.scroll_target();
        let mark = self.selected as i32 * ROW * FINE;
        ease(&mut self.mark, mark) | ease(&mut self.scroll, to)
    }

    fn draw(&mut self) {
        let f = &mut self.board.frame;
        draw::clear(f);
        let scroll = self.scroll / FINE;
        if self.programs.is_empty() {
            let (head, hint) = match &self.card {
                Ok(_) => ("No programs yet", "Copy .APX files into the card's APPS folder"),
                Err(CardError::NoFilesystem) => ("Card not formatted", "It must be FAT32"),
                Err(_) => ("No memory card", "Put one in to see its programs"),
            };
            draw::centred(f, &NAME, head, 96, draw::WHITE);
            draw::centred(f, &SMALL, hint, 126, draw::GREY);
        } else {
            draw::round_rect(f, 8, TOP + self.mark / FINE - scroll + 1, 304, ROW - 2, 9, draw::HIGHLIGHT);
        }
        for (n, p) in self.programs.iter().enumerate() {
            let y = TOP + n as i32 * ROW - scroll;
            if y <= TOP - ROW || y >= BOTTOM {
                continue;
            }
            let c = n as u8; // neighbours differ
            draw::round_rect(f, 16, y + 6, 32, 32, 7, draw::tile(c));
            let letter = &p.title[..1].to_ascii_uppercase();
            draw::text(f, &NAME, letter, 32 - draw::width(&NAME, letter) / 2, y + 11, draw::on_tile(c));
            match p.checked {
                Some(Err(e)) => {
                    draw::text(f, &NAME, &p.title, 60, y + 3, draw::GREY);
                    draw::text(f, &SMALL, reason(e), 60, y + 25, draw::ORANGE);
                }
                _ => {
                    draw::text(f, &NAME, &p.title, 60, y + 11, draw::WHITE);
                    let s = size(p.size);
                    draw::text(f, &SMALL, &s, 300 - draw::width(&SMALL, &s), y + 15, draw::GREY);
                }
            }
        }
        draw::clear_lines(f, 0, TOP as usize);
        draw::clear_lines(f, BOTTOM as usize, 240);
        draw::text(f, &NAME, "Programs", 14, 8, draw::WHITE);
        let n = self.programs.len();
        if n > 0 {
            let s = format!("{} / {}", self.selected + 1, n);
            draw::text(f, &SMALL, &s, 306 - draw::width(&SMALL, &s), 13, draw::GREY);
        }
        match self.message {
            Some((m, _)) => draw::centred(f, &SMALL, m, 220, draw::ORANGE),
            None if n > 0 => draw::centred(f, &SMALL, "SHUTTER to start", 220, draw::GREY),
            None => {}
        }
        self.board.display.present(&self.board.frame);
    }

    /// A tile in the middle of the screen, a name and a line below.
    fn splash(&mut self, name: &str, colour: u8, line: &str) {
        let f = &mut self.board.frame;
        draw::clear(f);
        draw::round_rect(f, 128, 56, 64, 64, 14, draw::tile(colour));
        let letter = &name[..1].to_ascii_uppercase();
        draw::text(f, &BIG, letter, 160 - draw::width(&BIG, letter) / 2, 74, draw::on_tile(colour));
        draw::centred(f, &NAME, name, 132, draw::WHITE);
        draw::centred(f, &SMALL, line, 162, draw::GREY);
        self.board.display.present(&self.board.frame);
    }

    fn start(&mut self) {
        let Some(p) = self.programs.get(self.selected) else { return };
        let (path, name, colour) = (p.path(), p.title.clone(), self.selected as u8);
        self.splash(&name, colour, "Starting...");
        self.board.display.wait_idle();
        let Ok(card) = &self.card else { return };
        println!("launcher: starting {path}");
        let e = launch::launch(card, &path);
        println!("launcher: {path}: {e:?}");
        self.message = Some((reason(e), Instant::now()));
    }

    /// What `/APPS/AUTOBOOT.TXT` names, after a countdown that any key ends.
    fn autoboot(&mut self) {
        let Ok(card) = &self.card else { return };
        let Ok(text) = card.read("/APPS/AUTOBOOT.TXT") else { return };
        let wanted = text.split(|b| *b == b'\r' || *b == b'\n').next().unwrap_or(&[]).trim_ascii();
        let Some(n) = self.programs.iter().position(|p| p.file.as_bytes().eq_ignore_ascii_case(wanted)) else { return };
        self.selected = n;
        let (name, colour) = (self.programs[n].title.clone(), n as u8);
        for left in (1..=3).rev() {
            self.splash(&name, colour, &format!("Starting in {left}. Any key: list"));
            let second = Instant::now();
            while second.ms_since() < 1000 {
                apx::service();
                while let Some(e) = self.board.keys.next_event() {
                    if e.pressed {
                        return;
                    }
                }
            }
        }
        self.start();
    }

    fn step(&mut self, down: bool) {
        let n = self.programs.len();
        if n > 0 {
            self.selected = (self.selected + if down { 1 } else { n - 1 }) % n;
        }
    }

    fn run(&mut self) -> ! {
        self.read_card();
        self.autoboot();
        let mut dirty = true;
        // The key that goes on when held, since when, and the time to its next step. From the events alone: the driver's state can
        // change before its event is read, and one press would then count twice.
        let mut repeat: Option<(Key, Instant, u32)> = None;
        let mut retry = Instant::now();
        loop {
            let frame = Instant::now();
            while let Some(e) = self.board.keys.next_event() {
                if e.key == Key::Power {
                    self.power = e.pressed.then(Instant::now);
                }
                if !e.pressed {
                    repeat = repeat.filter(|(key, ..)| *key != e.key);
                    continue;
                }
                self.message = None;
                dirty = true;
                match e.key {
                    Key::Up | Key::Down => {
                        self.step(e.key == Key::Down);
                        repeat = Some((e.key, Instant::now(), 400));
                    }
                    Key::Shutter | Key::M => self.start(),
                    Key::Back => self.read_card(),
                    _ => {}
                }
            }
            if let Some((key, since, wait)) = repeat
                && since.ms_since() >= wait
            {
                self.step(key == Key::Down);
                repeat = Some((key, Instant::now(), 130));
            }
            if self.power.is_some_and(|t| t.ms_since() >= 3000) {
                apx::power_off();
            }
            if self.message.is_some_and(|(_, t)| t.ms_since() >= 4000) {
                self.message = None;
                dirty = true;
            }
            if self.card.is_err() && retry.ms_since() >= 1500 {
                self.read_card();
                retry = Instant::now();
                dirty = true;
            }
            let moving = self.animate();
            if moving || dirty {
                if self.frames == 0 {
                    self.since = Instant::now();
                }
                self.draw();
                self.frames += 1;
                self.busy_us += frame.us_since();
                dirty = false;
            } else if self.frames > 0 {
                let (n, us) = (self.frames, self.busy_us / self.frames);
                let d = self.board.display.stats();
                println!(
                    "launcher: {n} frames in {} ms, {us} us each; the last: convert {}, wait {}",
                    self.since.ms_since(), d.convert_us, d.wait_us
                );
                (self.frames, self.busy_us) = (0, 0);
            } else if let Ok(card) = &self.card
                && let Some(p) = self.programs.iter_mut().find(|p| p.checked.is_none())
            {
                // One header at a time, only while nothing moves.
                let r = launch::check(card, &p.path());
                println!("launcher: {} {r:?}", p.file);
                dirty = r.is_err();
                p.checked = Some(r);
            }
            while frame.ticks_since() < FRAME_TICKS {
                apx::service();
            }
        }
    }
}

#[unsafe(no_mangle)]
pub extern "C" fn main() -> i32 {
    let mut board = Board::init();
    println!("launcher: build {}", apx::BUILD_ID);
    board.display.set_palette(&draw::palette());
    let mut app = App {
        board,
        card: Err(CardError::NoCard),
        programs: Vec::new(),
        selected: 0,
        mark: 0,
        scroll: 0,
        message: None,
        power: None,
        frames: 0,
        busy_us: 0,
        since: Instant::now(),
    };
    app.run()
}
