//! The launcher: lists the programs (`.elf` files) in the memory card's `APPS` folder and starts the chosen one.
//!
//! UP and DOWN choose (held: go on), SHUTTER or M starts, BACK reads the card again, POWER held three seconds turns the camera off.
//! `/APPS/AUTOBOOT.TXT` naming a file starts it after three seconds unless a key is pressed. The card is only read.
//!
//! A program that ends (`apx::exit`) comes back here: the kernel loads this menu again from `/APPS/launcher.elf`.
#![no_std]
#![forbid(unsafe_op_in_unsafe_fn)]

extern crate alloc;

mod draw;
#[rustfmt::skip]
mod font;
mod kernel;
mod thumbnail;

use alloc::{boxed::Box, format, string::String, vec::Vec};
use apx::keyicon::Icon;
use apx::{
    Board, Key,
    display::Picture,
    println,
    time::{Instant, TICK_HZ},
};
use font::{BIG, NAME, SMALL};
use kernel::{Check, Error, File};

const FRAME_TICKS: u32 = TICK_HZ / 30;
const TOP: i32 = 38;
const BOTTOM: i32 = 216;
const ROW: i32 = 44;
/// Pictures in the list, for the memory's sake (2.6 KB each); the programs after them keep their letter.
const PICTURES: usize = 32;
/// Positions move in 1/16 pixel.
const FINE: i32 = 16;

struct Program {
    name: String,
    title: String,
    file: File,
    /// Whether the whole file is good, once known: the list is on the screen before that.
    checked: Option<Result<(), Error>>,
    /// Its small picture, once looked for: the list is on the screen before that too.
    picture: Option<Option<Box<[u8]>>>,
}

/// The SDK calls this before it gives the camera back to the BootROM or restarts it. Its own does nothing.
#[unsafe(no_mangle)]
pub extern "C" fn apx_sd_shutdown() {
    kernel::card_off()
}

/// How thumbnail.rs gets the beginning of a file.
fn front(file: File) -> impl FnOnce(&mut [u8]) -> Option<usize> {
    move |to| file.read(to).ok()
}

/// The name without `.elf`, otherwise as it is on the card.
fn title(name: &str) -> String {
    String::from(&name[..name.len() - 4])
}

fn is_program(name: &str) -> bool {
    let b = name.as_bytes();
    // Names in dots are what macOS leaves beside the files it copies. The launcher's own file is there for the return from a program.
    !b.eq_ignore_ascii_case(b"launcher.elf") && b.len() > 4 && b[0] != b'.' && b[b.len() - 4..].eq_ignore_ascii_case(b".elf")
}

fn reason(e: Error) -> &'static str {
    match e {
        Error::OtherBoard => "For another camera",
        Error::Format => "Not a program for the camera",
        Error::NotOurs => "Not made for this launcher",
        Error::Damaged => "Damaged file",
        Error::KernelMemory => "Needs the launcher's memory",
        _ => "Cannot be read",
    }
}

fn size(bytes: u32) -> String {
    let kb = bytes.div_ceil(1024);
    if kb < 1000 { format!("{kb} KB") } else { format!("{}.{} MB", kb / 1024, kb % 1024 * 10 / 1024) }
}

struct App {
    board: Board,
    card: Result<(), Error>,
    programs: Vec<Program>,
    /// The program being checked while nothing else happens.
    checking: Option<(usize, Check)>,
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
        self.checking = None;
        // A file the card could not give stays marked, or it would be tried again for ever.
        let bad: Vec<File> = self.programs.drain(..).filter(|p| p.checked == Some(Err(Error::Read))).map(|p| p.file).collect();
        self.card = kernel::mount("APPS");
        while self.card.is_ok() {
            match kernel::next() {
                Ok(Some((file, name))) if is_program(&name) => {
                    let checked = bad.contains(&file).then_some(Err(Error::Read));
                    self.programs.push(Program { title: title(&name), name, file, checked, picture: None });
                }
                Ok(Some(_)) => {}
                Ok(None) => break,
                Err(e) => self.card = Err(e),
            }
        }
        if self.card == Err(Error::NotFound) {
            self.card = Ok(()); // no APPS folder: the same as an empty one
        }
        self.programs.sort_by_key(|p| p.name.to_lowercase());
        self.selected = self.selected.min(self.programs.len().saturating_sub(1));
        println!("launcher: card {:?}, {} programs", self.card, self.programs.len());
    }

    /// Reads the pictures still missing, those next to the selected program first, for about 60 ms. Returns whether there was anything to read.
    fn read_pictures(&mut self) -> bool {
        let (start, selected, mut some) = (Instant::now(), self.selected, false);
        while start.ms_since() < 60 {
            let missing = self.programs.iter().enumerate().take(PICTURES).filter(|(_, p)| p.picture.is_none());
            let Some((n, _)) = missing.min_by_key(|(n, _)| n.abs_diff(selected)) else { break };
            self.programs[n].picture = Some(thumbnail::read(front(self.programs[n].file)).map(|p| thumbnail::small(&p)));
            some = true;
        }
        if some && self.programs.iter().take(PICTURES).all(|p| p.picture.is_some()) {
            println!("launcher: {} pictures", self.programs.iter().filter(|p| matches!(p.picture, Some(Some(_)))).count());
        }
        some
    }

    /// The result of a program's check. If it is the card that failed, it is started again, or found to be gone.
    fn checked(&mut self, n: usize, result: Result<(), Error>) {
        println!("launcher: {} {result:?}", self.programs[n].name);
        self.programs[n].checked = Some(result);
        if result == Err(Error::Read) {
            self.read_card();
        }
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
                Ok(_) => ("No programs yet", "Copy .elf files into the card's APPS folder"),
                Err(Error::NoFilesystem) => ("Card not formatted", "It must be FAT32"),
                Err(Error::Damaged) => ("Card not readable", "Its file system is damaged"),
                Err(_) => ("No memory card", "Put one in to see its programs"),
            };
            draw::centred(f, &NAME, head, 96, draw::WHITE);
            draw::centred(f, &SMALL, hint, 126, draw::GREY);
        } else {
            draw::round_rect(f, 8, TOP + self.mark / FINE - scroll + 1, 304, ROW - 2, 9, draw::HIGHLIGHT);
        }
        let mut pictures = Vec::new();
        for (n, p) in self.programs.iter().enumerate() {
            let y = TOP + n as i32 * ROW - scroll;
            if y <= TOP - ROW || y >= BOTTOM {
                continue;
            }
            let c = n as u8; // neighbours differ
            match (&p.picture, p.checked) {
                (Some(Some(nv21)), None | Some(Ok(()))) => pictures.push(Picture { x: 14, y: y + 4, width: thumbnail::SMALL_WIDTH, nv21 }),
                _ => {
                    draw::round_rect(f, 22, y + 6, 32, 32, 7, draw::tile(c));
                    let letter = &draw::initial(&p.title);
                    draw::text(f, &NAME, letter, 38 - draw::width(&NAME, letter) / 2, y + 11, draw::on_tile(c));
                }
            }
            match p.checked {
                Some(Err(e)) => {
                    draw::text_within(f, &NAME, &p.title, 72, y + 3, 300, draw::GREY);
                    draw::text(f, &SMALL, reason(e), 72, y + 25, draw::ORANGE);
                }
                _ => {
                    let s = size(p.file.size);
                    let right = 300 - draw::width(&SMALL, &s);
                    draw::text_within(f, &NAME, &p.title, 72, y + 11, right - 10, draw::WHITE);
                    draw::text(f, &SMALL, &s, right, y + 15, draw::GREY);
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
            None if n > 0 => draw::key_hint(f, Icon::Shutter, " to start", 220, draw::GREY),
            None => {}
        }
        self.board.display.present_with(&self.board.frame, &pictures, TOP as usize..BOTTOM as usize);
    }

    /// The program's picture, or a tile, in the middle of the screen, its name and a line below.
    fn splash(&mut self, name: &str, colour: u8, picture: Option<&[u8]>, line: &str) {
        let f = &mut self.board.frame;
        draw::clear(f);
        if picture.is_none() {
            draw::round_rect(f, 128, 56, 64, 64, 14, draw::tile(colour));
            let letter = &draw::initial(name);
            draw::text(f, &BIG, letter, 160 - draw::width(&BIG, letter) / 2, 74, draw::on_tile(colour));
        }
        let left = (160 - draw::width(&NAME, name) / 2).max(16);
        draw::text_within(f, &NAME, name, left, 132, 304, draw::WHITE);
        draw::centred(f, &SMALL, line, 162, draw::GREY);
        let picture = picture.map(|nv21| Picture { x: 160 - thumbnail::WIDTH as i32 / 2, y: 48, width: thumbnail::WIDTH, nv21 });
        self.board.display.present_with(&self.board.frame, picture.as_slice(), 0..240);
    }

    fn start(&mut self) {
        let Some(p) = self.programs.get(self.selected) else { return };
        let (file, name, colour) = (p.file, p.title.clone(), self.selected as u8);
        self.checking = None; // there is one check at a time
        let picture = thumbnail::read(front(file));
        self.splash(&name, colour, picture.as_deref(), "Starting...");
        self.board.display.wait_idle();
        println!("launcher: starting {}", self.programs[self.selected].name);
        match Check::begin(file).and_then(Check::finish) {
            Ok(good) => kernel::start(good, 0),
            Err(e) => {
                self.message = Some((reason(e), Instant::now()));
                self.checked(self.selected, Err(e));
            }
        }
    }

    /// What `/APPS/AUTOBOOT.TXT` names, after a countdown that any key ends.
    fn autoboot(&mut self) {
        let mut text = [0; 1024]; // a name is at most 765 bytes
        let Ok(length) = kernel::find(b"AUTOBOOT.TXT").and_then(|f| f.read(&mut text)) else { return };
        let text = text[..length].strip_prefix(b"\xef\xbb\xbf").unwrap_or(&text[..length]);
        let wanted = text.split(|b| *b == b'\r' || *b == b'\n').next().unwrap_or(&[]).trim_ascii();
        let Ok(file) = kernel::find(wanted) else { return };
        let Some(n) = self.programs.iter().position(|p| p.file == file) else { return };
        self.selected = n;
        let (name, colour) = (self.programs[n].title.clone(), n as u8);
        let picture = thumbnail::read(front(file));
        for left in (1..=3).rev() {
            self.splash(&name, colour, picture.as_deref(), &format!("Starting in {left}. Any key: list"));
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
        match kernel::returned() {
            Some(file) => {
                println!("launcher: back from a program");
                self.selected = self.programs.iter().position(|p| p.file == file).unwrap_or(0);
                (self.mark, self.scroll) = (self.selected as i32 * ROW * FINE, self.scroll_target());
            }
            None => self.autoboot(),
        }
        self.read_pictures(); // those of the first rows, so that the list comes up with them
        let mut dirty = true;
        let mut repeat = apx::Repeat::new();
        let mut retry = Instant::now();
        loop {
            let frame = Instant::now();
            while let Some(e) = self.board.keys.next_event() {
                if e.key == Key::Power {
                    self.power = e.pressed.then(Instant::now);
                }
                repeat.event(&e);
                if !e.pressed {
                    continue;
                }
                self.message = None;
                dirty = true;
                match e.key {
                    Key::Up | Key::Down => self.step(e.key == Key::Down),
                    Key::Shutter | Key::M => self.start(),
                    Key::Back => self.read_card(),
                    _ => {}
                }
            }
            if let Some(key) = repeat.poll(|_| 130) {
                self.step(key == Key::Down);
                dirty = true;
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
            } else if self.read_pictures() {
                dirty = true; // before the checks, which take longer
            } else if let Some((n, check)) = &mut self.checking {
                // 16 KB at a time, only while nothing moves.
                let n = *n;
                if let Some(result) = check.step(32) {
                    self.checking = None;
                    dirty = result.is_err();
                    self.checked(n, result.map(|_| ()));
                }
            } else if let Some(n) = self.programs.iter().position(|p| p.checked.is_none()) {
                match Check::begin(self.programs[n].file) {
                    Ok(check) => self.checking = Some((n, check)),
                    Err(e) => {
                        dirty = true;
                        self.checked(n, Err(e));
                    }
                }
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
    board.display.set_tear_free(true);
    let mut app = App {
        board,
        card: Err(Error::NoCard),
        programs: Vec::new(),
        checking: None,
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
