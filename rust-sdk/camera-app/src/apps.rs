//! The Applications page: the programs of the card's `APPS` folder with their pictures, and starting one. The start is the card launcher's:
//! its kernel (../../launcher/kernel), which this program carries, reads the program into our place and, at its end, loads `APPS/camera.elf`
//! again, or the launcher if the card does not have it. The application in the flash comes back from there, unpacked again by the kernel's
//! loader, or by a restart if that fails; it lists `APPS/camera.elf` too, to try a newer one. The screen says so meanwhile.
//!
//! A program whose file ends in `.hidden` in place of `.elf` is not listed, until UP UP DOWN DOWN UP DOWN UP DOWN on this page shows all
//! of them, until the page is left.
#[path = "../../launcher/src/kernel.rs"]
#[allow(dead_code)]
mod kernel;
#[path = "../../launcher/src/thumbnail.rs"]
#[allow(dead_code)]
mod thumbnail;

use crate::font::{self, BIG, TEXT};
use kernel::record::{self, Message};
use crate::icons::Picture as Drawing;
use crate::lang::Texts;
use crate::setup;
use crate::store::Store;
use crate::theme::{self, Pair};
use crate::ui;
use alloc::{boxed::Box, format, string::String, vec::Vec};
use apx::{Board, Frame, Key, display::Picture, keyicon::Icon as KeyIcon, println};

/// The kernel, as build.rs has it built.
static KERNEL: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/kernel.bin"));
/// And its loader (../../launcher/kernel/kernel.ld).
static LOADER: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/loader.bin"));
unsafe extern "C" {
    /// The loader's place.
    static __loader_start: u8;
    /// The end of the kernel's variables (kernel-names.ld, beside it).
    static __kernel_end: u8;
}

const COLOUR: u8 = 5;
const COLUMNS: usize = 2;
/// The programs on the screen at once.
const SHOWN: usize = 2 * COLUMNS;
const CARD_W: i32 = 148;
const CARD_H: i32 = 98;
/// The program of `APPS` that starts with the application, with no key asked: [`Apps::autostart`].
const AUTOSTART: &str = "autostart.elf";

struct Program {
    /// The file's name, `.elf` or `.hidden` included.
    name: String,
    /// Its picture, once looked for.
    picture: Option<Option<Box<[u8]>>>,
}

impl Program {
    fn title(&self) -> &str {
        self.name.rsplit_once('.').map_or(&self.name, |(title, _)| title)
    }
}

#[derive(Default)]
pub struct Apps {
    programs: Vec<Program>,
    at: usize,
    /// The files that [`REVEAL`] adds to the list.
    hidden: Vec<String>,
    /// The last eight keys, 1 for UP and 0 for DOWN, the last one lowest; another key clears them.
    keys: u8,
    /// The alarm that is soon due, while the page asks whether to start the program even so.
    due: Option<(u8, u8)>,
    /// [`Origin::flash`].
    flash: bool,
    /// [`Origin::returned`].
    pub returned: bool,
    /// Why there is no list, or why the chosen one did not start.
    trouble: Option<Trouble>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Trouble {
    NoCard,
    NotStarted,
}

/// What a key asks for.
pub enum Do {
    Stay,
    Leave,
    Start,
    /// Show the hidden programs: [`Apps::reveal`].
    Reveal,
}

/// UP UP DOWN DOWN UP DOWN UP DOWN, as in [`Apps::keys`].
const REVEAL: u8 = 0b1100_1010;

/// The launcher is not in the list, nor the camera itself unless this one is in the flash, nor what macOS leaves beside the files it copies.
fn listed(name: &str, flash: bool) -> bool {
    let b = name.as_bytes();
    b.len() > 4 && b[0] != b'.' && b[b.len() - 4..].eq_ignore_ascii_case(b".elf") && !name.eq_ignore_ascii_case("launcher.elf") && (flash || !name.eq_ignore_ascii_case("camera.elf"))
}

fn hidden(name: &str) -> bool {
    let b = name.as_bytes();
    b.len() > 7 && b[0] != b'.' && b[b.len() - 7..].eq_ignore_ascii_case(b".hidden")
}

/// Whether the kernel in RAM is the one we carry, its first bytes apart, which are what it noted for a program.
fn resident() -> bool {
    let there = (record::AT + 32) as *const u8;
    unsafe { core::slice::from_raw_parts(there, KERNEL.len() - 32) == &KERNEL[32..] }
}

/// Whether the kernel has loaded us again after a program started here. Once.
fn returned() -> bool {
    resident() && kernel::returned().is_some()
}

/// How this run of the application was come by.
#[derive(Clone, Copy, Default)]
pub struct Origin {
    /// It is the application in the flash, or was started from that one's list: its programs end in the one in the flash.
    pub flash: bool,
    /// It is the return from a program.
    pub returned: bool,
    /// The kernel's message is on the screen.
    pub shown: bool,
}

/// Once, before anything else of this file.
pub fn origin() -> Origin {
    let back = returned();
    let shown = back && kernel::shown();
    let chain = record::Record::find().is_some_and(|r| r.home == record::HOME_FLASH);
    if jt5295::rt::from_flash() {
        // Nothing to go back to from here. The note goes: POWER would take it for one.
        // SAFETY: the kernel's place, where no part of this program is.
        unsafe { (record::AT as *mut u32).write_volatile(0) };
        Origin { flash: true, returned: chain, shown }
    } else {
        Origin { flash: chain, returned: back, shown }
    }
}

/// The kernel's message: a box as the POWER gauge's, in its place, with a text.
struct Sign(Message);
impl ui::Canvas for Sign {
    fn dot(&mut self, x: i32, y: i32, _: ui::Style, cover: u8) {
        if (0..Message::WIDTH as i32).contains(&x) && (0..Message::HEIGHT as i32).contains(&y) {
            let (byte, bit) = (y as usize * Message::WIDTH / 4 + x as usize / 4, x as usize % 4 * 2);
            self.0.0[byte] = self.0.0[byte] & !(3 << bit) | (cover & 3) << bit;
        }
    }
}
fn message(text: &str) -> Message {
    let mut to = Sign(Message::EMPTY);
    let (w, h, style) = (Message::WIDTH as i32, Message::HEIGHT as i32, ui::Style::Text);
    for (x, y, w, h) in [(0, 0, w, 1), (0, h - 1, w, 1), (0, 0, 1, h), (w - 1, 0, 1, h)] {
        ui::Canvas::rect(&mut to, x, y, w, h, style);
    }
    ui::text(&mut to, &TEXT, text, (w - ui::width(&TEXT, text)) / 2, 6, style);
    to.0
}

fn install() {
    let at = record::AT as *mut u8;
    let end = &raw const __kernel_end as *mut u8;
    unsafe {
        if resident() {
            // only its variables: the launcher's note of where to go back to stays
            core::ptr::write_bytes(at.add(KERNEL.len()), 0, end as usize - at as usize - KERNEL.len());
        } else {
            jt5295::cache::load(KERNEL, at, end);
        }
        let there = &raw const __loader_start as *mut u8;
        jt5295::cache::load(LOADER, there, there.add(LOADER.len()));
    }
}

/// As the start of `s` that fits.
fn shortened(s: &str, most: i32) -> &str {
    let mut end = s.len();
    while ui::width(&TEXT, &s[..end]) > most {
        end = s[..end].char_indices().next_back().map_or(0, |(i, _)| i);
    }
    &s[..end]
}

impl Apps {
    /// Gives the pictures' memory back: recording needs it.
    pub fn close(&mut self) {
        for p in &mut self.programs {
            p.picture = None;
        }
    }

    /// Looks through the folder again. The program chosen before stays chosen.
    pub fn new(origin: Origin) -> Apps {
        Apps { flash: origin.flash, returned: origin.returned, ..Apps::default() }
    }

    pub fn open(&mut self, store: &mut Store) {
        let chosen = self.programs.get(self.at).map(|p| p.name.clone());
        (self.programs, self.trouble, self.hidden, self.keys) = (Vec::new(), None, Vec::new(), 0);
        match store.programs() {
            Ok(names) => {
                let (hidden, others): (Vec<_>, Vec<_>) = names.into_iter().partition(|n| hidden(n));
                self.hidden = hidden;
                self.add(others.into_iter().filter(|n| listed(n, self.flash)).collect());
            }
            Err(e) => {
                println!("camera: applications: {e:?}");
                self.trouble = Some(Trouble::NoCard);
            }
        }
        self.at = self.programs.iter().position(|p| Some(&p.name) == chosen.as_ref()).unwrap_or(0);
        println!("camera: {} applications", self.programs.len());
    }

    fn add(&mut self, names: Vec<String>) {
        self.programs.extend(names.into_iter().map(|name| Program { name, picture: None }));
        crate::order::by_key(&mut self.programs, |p| (0, p.name.to_lowercase()));
    }

    /// Adds the hidden files that are programs for this camera to the list, the first of them chosen.
    pub fn reveal(&mut self, store: &mut Store) {
        let mut names = core::mem::take(&mut self.hidden);
        names.retain(|name| {
            // its header; the whole file is checked when it is started, as any other
            let mut front = [0; 512];
            store.front(name, &mut front).is_some() && front.starts_with(b"\x7fELF") && front.windows(13).any(|w| w == b"vision-211646")
        });
        println!("camera: {} hidden applications shown", names.len());
        if names.is_empty() {
            return;
        }
        self.add(names);
        self.at = self.programs.iter().position(|p| hidden(&p.name)).unwrap_or(0);
    }

    /// Asks before a start: the alarm, at `hour`:`minute`, cannot ring while another program runs. False if it has been asked: go on.
    pub fn warn(&mut self, hour: u8, minute: u8) -> bool {
        let first = self.due.is_none();
        self.due = first.then_some((hour, minute));
        if first {
            println!("alarm due");
        }
        first
    }

    pub fn key(&mut self, key: Key) -> Do {
        if self.due.is_some() {
            return match key {
                Key::Shutter => Do::Start,
                Key::Back | Key::M => {
                    self.due = None;
                    Do::Stay
                }
                _ => Do::Stay,
            };
        }
        let n = self.programs.len();
        let failed = self.trouble == Some(Trouble::NotStarted);
        if failed {
            self.trouble = None;
        }
        self.keys = match key {
            Key::Up | Key::Down => self.keys << 1 | (key == Key::Up) as u8,
            _ => 0,
        };
        match key {
            Key::Back | Key::M => return Do::Leave,
            Key::Up | Key::Down if self.keys == REVEAL && !self.hidden.is_empty() => return Do::Reveal,
            Key::Up | Key::Down if n > 0 => self.at = setup::step(self.at, n, key),
            Key::Shutter if n > 0 && !failed => return Do::Start,
            _ => {}
        }
        Do::Stay
    }

    /// Draws the page and puts it on the screen; `false` if the screen was busy.
    pub fn present(&mut self, board: &mut Board, store: &mut Store, t: &Texts) -> bool {
        if let Some((hour, minute)) = self.due {
            let frame = &mut board.frame;
            theme::background(frame);
            // the bell, the alarm's time, and what the two keys do
            theme::picture(frame, Pair::InkOnCream, Drawing::Bell, 48, 136, 30);
            theme::centred(frame, Pair::InkOnCream, &font::HUGE, &format!("{hour:02}:{minute:02}"), 160, 80);
            let keys = format!("{} OK  {}", KeyIcon::Shutter.marker(), KeyIcon::Back.marker());
            theme::centred(frame, Pair::InkOnCream, &TEXT, &keys, 160, 190);
            return board.display.present_with(&board.frame, &[], 0..240);
        }
        let first = self.at / SHOWN * SHOWN;
        for p in self.programs.iter_mut().skip(first).take(SHOWN) {
            if p.picture.is_none() {
                p.picture = Some(thumbnail::read(|to| store.front(&p.name, to)));
            }
        }
        let frame = &mut board.frame;
        theme::background(frame);
        // what did not work is said where the title is: the pictures lie over whatever else is drawn
        if self.trouble == Some(Trouble::NotStarted) {
            theme::round(frame, Pair::InkOnCream, 4, 3, 312, 30, 12);
            theme::centred(frame, Pair::OnHue(0), &TEXT, t.not_started, 160, 8);
        } else {
            theme::centred(frame, Pair::InkOnCream, &BIG, t.apps_title, 160, 4);
        }
        let mut pictures = Vec::new();
        if self.programs.is_empty() {
            let what = if self.trouble == Some(Trouble::NoCard) { t.no_card } else { t.no_apps };
            theme::centred(frame, Pair::InkOnCream, &TEXT, what, 160, 112);
            if self.trouble.is_none() {
                theme::centred(frame, Pair::GreyOnCream, &TEXT, "APPS/*.elf", 160, 140);
            }
        }
        if self.programs.len() > SHOWN && self.trouble.is_none() {
            let pages = format!("{}/{}", self.at / SHOWN + 1, self.programs.len().div_ceil(SHOWN));
            theme::text(frame, Pair::GreyOnCream, &TEXT, &pages, 312 - ui::width(&TEXT, &pages), 10);
        }
        for (i, p) in self.programs.iter().enumerate().skip(first).take(SHOWN) {
            let (row, column) = ((i - first) / COLUMNS, (i - first) % COLUMNS);
            let (x, y) = (8 + (CARD_W + 8) * column as i32, 38 + (CARD_H + 4) * row as i32);
            let chosen = i == self.at;
            if chosen {
                theme::round(frame, Pair::InkOnCream, x - 4, y - 4, CARD_W + 8, CARD_H + 8, 16);
                theme::round(frame, Pair::WhiteOnCream, x - 1, y - 1, CARD_W + 2, CARD_H + 2, 13);
            }
            let (card, name) = if chosen { (Pair::HueOnWhite(COLOUR), Pair::OnHue(COLOUR)) } else { (Pair::WhiteOnCream, Pair::InkOnWhite) };
            theme::round(frame, card, x, y, CARD_W, CARD_H, 12);
            match &p.picture {
                Some(Some(nv21)) => pictures.push(Picture { x: x + (CARD_W - thumbnail::WIDTH as i32) / 2, y: y + 4, width: thumbnail::WIDTH, nv21 }),
                _ => letter(frame, p.title(), i, x + (CARD_W - 56) / 2, y + 12, chosen),
            }
            let title = shortened(p.title(), CARD_W - 10);
            theme::centred(frame, name, &TEXT, title, x + CARD_W / 2, y + 77);
        }
        board.display.present_with(&board.frame, &pictures, 0..240)
    }

    /// The chosen program's picture and name while it is loaded.
    fn splash(&self, board: &mut Board, t: &Texts) {
        let p = &self.programs[self.at];
        let frame = &mut board.frame;
        theme::background(frame);
        let picture = p.picture.as_ref().and_then(Option::as_deref);
        if picture.is_none() {
            letter(frame, p.title(), self.at, 132, 58, false);
        }
        theme::centred(frame, Pair::InkOnCream, &font::BIG, shortened(p.title(), 200), 160, 134);
        theme::centred(frame, Pair::GreyOnCream, &TEXT, t.starting, 160, 172);
        let picture = picture.map(|nv21| Picture { x: 160 - thumbnail::WIDTH as i32 / 2, y: 50, width: thumbnail::WIDTH, nv21 });
        // twice over a busy screen: it stays up until the program draws
        while !board.display.present_with(&board.frame, picture.as_slice(), 0..240) {
            apx::service();
        }
        board.display.wait_idle();
    }

    /// Lists the folder and chooses `autostart.elf` (in any letter case) if it is there: [`Apps::start`] is next.
    pub fn autostart(&mut self, store: &mut Store) -> bool {
        self.open(store);
        let found = self.programs.iter().position(|p| p.name.eq_ignore_ascii_case(AUTOSTART));
        self.at = found.unwrap_or(0);
        found.is_some()
    }

    /// Starts the chosen program. The card must be free. Returns only if that was not possible, the card free again.
    pub fn start(&mut self, board: &mut Board, t: &Texts) {
        self.splash(board, t);
        let name = self.programs[self.at].name.clone();
        println!("camera: starting {name}");
        // the card's driver changes hands: ours lets go, the kernel's starts
        jt5295::sd::stop();
        install();
        let found = kernel::mount("APPS").and_then(|()| kernel::find(name.as_bytes()));
        match found.and_then(kernel::Check::begin).and_then(kernel::Check::finish) {
            Ok(good) => {
                let message = message(t.returning);
                kernel::start(good, if self.flash { record::HOME_FLASH } else { record::HOME_CAMERA }, Some(&message))
            }
            Err(e) => {
                println!("camera: {name} not started: {e:?}");
                kernel::card_off();
                self.trouble = Some(Trouble::NotStarted);
            }
        }
    }
}

/// For a program without a picture: its first letter on a coloured square.
fn letter(frame: &mut Frame, title: &str, number: usize, x: i32, y: i32, chosen: bool) {
    let hue = (number % theme::HUES) as u8;
    if chosen {
        theme::round(frame, Pair::WhiteOnCream, x - 2, y - 2, 60, 60, 16);
    }
    theme::round(frame, Pair::HueOnWhite(hue), x, y, 56, 56, 14);
    let mut one = [0; 4];
    let one = title.chars().next().map_or("?", |c| c.to_ascii_uppercase().encode_utf8(&mut one));
    theme::centred(frame, Pair::OnHue(hue), &BIG, one, x + 28, y + 14);
}
