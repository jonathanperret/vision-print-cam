//! What the installer and the restorer share: the one body of code that writes the flash (spi.rs), the screen, the checks made before
//! anything is written, and the writing of a sector with its read-back.
#![no_std]

extern crate alloc;

pub mod guard;
pub mod spi;

pub mod inflate;

use alloc::{format, string::String, vec, vec::Vec};
use apx::{
    Board, Key,
    display::{Idx, Palette, Rgb},
    println,
};
use embedded_graphics::{
    mono_font::{MonoTextStyle, ascii::FONT_9X18_BOLD},
    prelude::*,
    text::Text,
};
use spi::{Allowed, Change};

pub const SECTOR: usize = 4096;
pub const PAGE: usize = 256;
pub const SIZE: usize = 0x20_0000;
pub use guard::SETTINGS;
/// Times a sector is tried before it is given up.
pub const TRIES: u32 = 4;

/// What the screen holds of the letters used, 9 x 18.
const COLUMNS: usize = 35;
const ROWS: usize = 13;

/// A line cut between words into rows of [`COLUMNS`].
struct Wrapped<'a>(&'a str);
impl<'a> Iterator for Wrapped<'a> {
    type Item = &'a str;
    fn next(&mut self) -> Option<&'a str> {
        if self.0.is_empty() {
            return None;
        }
        let (row, rest) = if self.0.len() <= COLUMNS {
            (self.0, "")
        } else {
            let at = self.0.as_bytes()[..=COLUMNS].iter().rposition(|&b| b == b' ').filter(|&at| at > 0).unwrap_or(COLUMNS);
            self.0.split_at(at)
        };
        self.0 = rest.trim_start();
        Some(row)
    }
}

pub struct Screen {
    pub board: Board,
    lines: Vec<String>,
}

impl Screen {
    pub fn new() -> Screen {
        let mut board = Board::init();
        let mut palette = Palette::black();
        palette.set(1, Rgb::new(232, 236, 242));
        board.display.set_palette(&palette);
        Screen { board, lines: Vec::new() }
    }
    fn draw(&mut self) {
        let frame = &mut self.board.frame;
        let _ = frame.clear(Idx(0));
        let rows: Vec<&str> = self.lines.iter().flat_map(|line| Wrapped(line)).collect();
        for (i, row) in rows[rows.len().saturating_sub(ROWS)..].iter().enumerate() {
            let _ = Text::new(row, Point::new(3, 14 + 18 * i as i32), MonoTextStyle::new(&FONT_9X18_BOLD, Idx(1))).draw(frame);
        }
        self.board.display.present(&self.board.frame);
        apx::service();
    }
    /// A line on the screen and in the log: a long one takes several rows, and the last 13 rows are seen.
    pub fn say(&mut self, line: impl Into<String>) {
        let line = line.into();
        println!("FW {line}");
        if self.lines.len() == 23 {
            self.lines.remove(0);
        }
        self.lines.push(line);
        self.draw();
    }
    /// Says it on the last line, over what was there.
    pub fn progress(&mut self, line: String) {
        self.lines.pop();
        self.say(line);
    }
    pub fn clear(&mut self) {
        self.lines.clear();
    }
    /// Serves the board without looking at POWER: nothing ends the program from here.
    pub fn serve(&mut self) {
        apx::service();
    }
    /// The next of these keys to be pressed. POWER held 1 s leaves if `may_leave`.
    pub fn wait(&mut self, keys: &[Key], may_leave: bool) -> Key {
        while self.board.keys.next_event().is_some() {}
        loop {
            self.serve();
            if may_leave && self.board.quit_asked() {
                apx::exit();
            }
            while let Some(event) = self.board.keys.next_event() {
                if event.pressed && keys.contains(&event.key) {
                    return event.key;
                }
            }
        }
    }
    /// The last screen. `may_leave`: whether POWER may end the program, which it must not while something is half done.
    pub fn end(mut self, lines: &[&str], may_leave: bool) -> ! {
        jt5295::usb::debug::hold(false);
        for line in lines {
            self.say(*line);
        }
        if may_leave {
            self.say("Hold POWER 1 s to leave.");
        }
        loop {
            self.serve();
            if may_leave && self.board.quit_asked() {
                apx::exit();
            }
        }
    }
}

pub fn crc(running: u32, data: &[u8]) -> u32 {
    let mut table = [0u32; 16];
    for (i, t) in table.iter_mut().enumerate() {
        *t = (0..4).fold(i as u32, |c, _| c >> 1 ^ 0xedb8_8320 & (c & 1).wrapping_neg());
    }
    !data.iter().fold(!running, |mut c, &b| {
        c ^= b as u32;
        c = c >> 4 ^ table[c as usize & 15];
        c >> 4 ^ table[c as usize & 15]
    })
}

pub fn read(at: usize, to: &mut [u8]) -> Result<(), String> {
    let mut flash = jt5295::flash::Flash::open().map_err(|e| format!("cannot read the flash: {e:?}"))?;
    flash.read(at as u32, to).map_err(|e| format!("cannot read the flash: {e:?}"))
}

/// The whole flash, read twice and compared. The RAM holds one copy (4 MB in all), so the second reading is held against it piece by piece.
pub fn whole(screen: &mut Screen) -> Result<Vec<u8>, String> {
    const PIECE: usize = 0x1_0000;
    let mut all = vec![0; SIZE];
    screen.say("reading the whole flash...");
    for (i, piece) in all.chunks_mut(PIECE).enumerate() {
        read(i * PIECE, piece)?;
        screen.serve();
    }
    screen.say("reading it again...");
    let mut again = vec![0; PIECE];
    for (i, piece) in all.chunks(PIECE).enumerate() {
        read(i * PIECE, &mut again)?;
        if again != piece {
            return Err("two readings of the flash differ".into());
        }
        screen.serve();
    }
    Ok(all)
}

/// What is checked before anything else: the chip and its status, our own way of addressing held against the driver's, the power.
pub fn before(screen: &mut Screen) -> Result<(), String> {
    let chip = jt5295::flash::Flash::open().map_err(|e| format!("cannot read the flash: {e:?}"))?.jedec();
    let (status1, status2) = spi::status().map_err(|e| format!("status: {e:?}"))?;
    screen.say(format!("flash chip {chip:06x}, status {status1:02x} {status2:02x}"));
    if !spi::CHIPS.contains(&chip) {
        return Err(format!("unknown flash chip {chip:06x}"));
    }
    // busy, write enabled, block protection (BP, TB, SEC, SRP) and the complement bit
    if status1 != 0 || status2 & 0x41 != 0 {
        return Err("status registers not as expected (protected?)".into());
    }
    for at in [0x2600, SETTINGS, SIZE - SECTOR] {
        let (mut driver, mut own) = ([0; PAGE], [0; PAGE]);
        for _ in 0..3 {
            read(at, &mut driver)?;
            spi::read(at as u32, &mut own).map_err(|e| format!("own read of {at:06x}: {e:?}"))?;
            if own != driver {
                return Err(format!("own read differs at {at:06x}"));
            }
        }
    }
    power(screen)
}

/// A computer or charger on the cable, and a battery that would last if it came out.
const LEVEL_NEEDED: u8 = 2;
fn power(screen: &mut Screen) -> Result<(), String> {
    if !apx::battery::start() {
        return Err("the battery cannot be measured".into());
    }
    let start = jt5295::time::ticks();
    let found = loop {
        screen.serve();
        if let Some(found) = apx::battery::read() {
            break found;
        }
        if jt5295::time::ticks().wrapping_sub(start) > jt5295::time::ms(4000) {
            return Err("the battery cannot be measured".into());
        }
    };
    screen.say(format!("battery {} mV, level {}/5, USB power {}", found.millivolts, found.level, if found.external { "yes" } else { "NO" }));
    if !found.external {
        return Err("plug the USB cable in first".into());
    }
    if found.level < LEVEL_NEEDED {
        return Err("battery too low: charge it first".into());
    }
    Ok(())
}

/// Seconds and tenths since `start`, in ticks.
pub fn since(start: u32) -> String {
    let tenths = jt5295::time::ticks().wrapping_sub(start) / 3277;
    format!("{}.{} s", tenths / 10, tenths % 10)
}

/// Erases and programs a sector until it reads back as `data`, a few times at most. `data` is not written if the sector holds it already.
pub fn sector(screen: &mut Screen, allowed: &Allowed, at: usize, data: &[u8]) -> Result<(), String> {
    assert!(data.len() == SECTOR && at % SECTOR == 0);
    let mut got = vec![0; SECTOR];
    let mut why = String::new();
    for _ in 0..TRIES {
        // a reading that fails counts as a try: it must not end a pass early
        if let Err(e) = read(at, &mut got) {
            why = e;
            screen.serve();
            continue;
        }
        if got == data {
            return Ok(());
        }
        let done = (|| {
            spi::change(allowed, Change::Erase(at as u32))?;
            for (i, page) in data.chunks(PAGE).enumerate() {
                if page.iter().any(|&b| b != 0xff) {
                    spi::change(allowed, Change::Program((at + i * PAGE) as u32, page))?;
                }
            }
            Ok::<(), spi::Error>(())
        })();
        screen.serve();
        if let Err(e) = read(at, &mut got) {
            why = e;
            continue;
        }
        match done {
            Ok(()) if got == data => return Ok(()),
            Ok(()) => why = format!("sector {at:06x} reads back wrong"),
            Err(e) => why = format!("sector {at:06x}: {e:?}"),
        }
        println!("FW {why}");
    }
    Err(why)
}
