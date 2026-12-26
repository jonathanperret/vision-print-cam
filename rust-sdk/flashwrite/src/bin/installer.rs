//! Puts our starter (../../flashboot) and a program in the camera's flash, in layout 2 (tools/flash_image.py), over layout 1 or over itself.
//! **This program writes the flash.** It writes nothing before SHUTTER is pressed on the camera, after the screen has said what will be
//! written, and nothing outside [`ALLOWED`].
//!
//! Over layout 1, in two runs. The first writes the program and the starter, where layout 1 has nothing that a start needs, each sector read
//! back; then, only if all of it is right, the jump: one bit cleared, after which the new starter runs. The second, once somebody has seen that
//! BACK held while the cable goes in leads to the USB loader, clears two bits of the header, after which the BootROM loads the starter's part only.
//! Stopped anywhere, the camera starts what it started before, or the new starter: every value between the two of either word does one of them.
//!
//! Over layout 2 only the program's sectors are written. Stopped in the middle, the starter finds the program damaged and goes to the USB
//! loader: this can be run again from there.
#![no_std]
#![no_main]

extern crate alloc;

use alloc::{format, string::String, vec::Vec};
use apx::Key;
use vpc_flashwrite::{SECTOR, SETTINGS, Screen, TRIES, before, crc, read, sector, since, spi, whole};

/// What `tools/flash_image.py payload` made: "VPI3", how many sectors of the program and of the starter; the checksums of the first three stock
/// sectors and of the twelve that hold the starter of layout 1; the sectors, each after its address; the checksum of all that.
static PAYLOAD: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/payload.bin"));

const PROGRAM: core::ops::Range<u32> = 0x0e_3000..SETTINGS as u32;
const STARTER: core::ops::Range<u32> = 0x00_3000..0x01_e000;
const OLD_STARTER: core::ops::Range<u32> = 0x05_2000..0x05_e000;
const FIRST: usize = (STARTER.start as usize) / SECTOR;
const SUMS: usize = FIRST + (OLD_STARTER.end - OLD_STARTER.start) as usize / SECTOR;

/// The first instruction of what the stock bootstrap enters: `l.j` to the starter.
const JUMP_AT: u32 = 0x2618;
const JUMP_STOCK: [u8; 4] = [0xfc, 0x4f, 0xe1, 0xd7];
const JUMP_OLD: [u8; 4] = [0x00, 0x40, 0x01, 0x00];
const JUMP: [u8; 4] = [0x00, 0x40, 0x00, 0x00];
/// How many sectors the BootROM loads, in the header.
const COUNT_AT: u32 = 0x28;
const COUNT_STOCK: [u8; 4] = 994u32.to_le_bytes();
const COUNT: [u8; 4] = 226u32.to_le_bytes();
/// Everything this program can change.
const ALLOWED: spi::Allowed = spi::Allowed { sectors: &[PROGRAM, STARTER], words: &[(JUMP_AT, JUMP), (COUNT_AT, COUNT)] };

fn word(at: usize) -> u32 {
    u32::from_le_bytes([PAYLOAD[at], PAYLOAD[at + 1], PAYLOAD[at + 2], PAYLOAD[at + 3]])
}

type Sectors = Vec<(u32, &'static [u8])>;

struct Payload {
    sums: Vec<u32>,
    program: Sectors,
    starter: Sectors,
}

fn payload() -> Result<Payload, String> {
    let head = 12 + 4 * SUMS;
    if PAYLOAD.len() < head + 4 || &PAYLOAD[..4] != b"VPI3" {
        return Err("built without anything to install".into());
    }
    let (own, n) = (word(4) as usize, word(4) as usize + word(8) as usize);
    let end = head + n * (4 + SECTOR);
    if PAYLOAD.len() != end + 4 || crc(0, &PAYLOAD[..end]) != word(end) {
        return Err("what was to be installed is damaged".into());
    }
    let mut program: Sectors = (0..n).map(|i| head + i * (4 + SECTOR)).map(|at| (word(at), &PAYLOAD[at + 4..][..SECTOR])).collect();
    let starter = program.split_off(own);
    let fits = |sectors: &Sectors, place: &core::ops::Range<u32>| sectors.iter().all(|(at, _)| *at as usize % SECTOR == 0 && place.contains(at));
    if !fits(&program, &PROGRAM) || !fits(&starter, &STARTER) || starter.len() != STARTER.len() / SECTOR {
        return Err("asked to write outside its places".into());
    }
    Ok(Payload { sums: (0..SUMS).map(|i| word(12 + 4 * i)).collect(), program, starter })
}

/// What the flash holds.
#[derive(Clone, Copy, PartialEq)]
enum State {
    /// The starter of layout 1 is the one that runs.
    Old,
    /// This starter runs; the header is not changed yet, or in part.
    Jumped,
    /// All of layout 2.
    Whole,
}

fn recognise(flash: &[u8], load: &Payload) -> Result<State, String> {
    // the header and the bootstrap are the stock ones, but for the two words
    let mut start = Vec::from(&flash[..FIRST * SECTOR]);
    let mut take = |at: u32, stock: [u8; 4]| {
        let place = &mut start[at as usize..][..4];
        let found: [u8; 4] = (&*place).try_into().unwrap();
        place.copy_from_slice(&stock);
        found
    };
    let (jump, count) = (take(JUMP_AT, JUMP_STOCK), take(COUNT_AT, COUNT_STOCK));
    for (i, held) in start.chunks(SECTOR).enumerate() {
        if crc(0, held) != load.sums[i] {
            return Err(format!("sector {:06x} is neither stock nor ours", i * SECTOR));
        }
    }
    let between = (0..4).all(|i| count[i] & !COUNT_STOCK[i] == 0 && COUNT[i] & !count[i] == 0);
    if !between {
        return Err("the header's count is not one of ours".into());
    }
    if jump == JUMP {
        // it is what starts the camera: never erased while it does
        if load.starter.iter().any(|&(at, data)| flash[at as usize..][..SECTOR] != *data) {
            return Err("another starter runs: this cannot replace it".into());
        }
        return Ok(if count == COUNT { State::Whole } else { State::Jumped });
    }
    if jump == JUMP_STOCK {
        return Err("the stock firmware: it needs layout 1 first".into());
    }
    if jump != JUMP_OLD || count != COUNT_STOCK {
        return Err("the jump is not one of ours".into());
    }
    for (i, held) in flash[OLD_STARTER.start as usize..OLD_STARTER.end as usize].chunks(SECTOR).enumerate() {
        if crc(0, held) != load.sums[FIRST + i] {
            return Err("the starter that runs is not known".into());
        }
    }
    Ok(State::Old)
}

/// Clears bits of a word until it reads as `to`.
fn clear(screen: &mut Screen, at: u32, to: [u8; 4]) -> Result<(), String> {
    let mut why = String::new();
    for _ in 0..4 * TRIES {
        let written = spi::change(&ALLOWED, spi::Change::Program(at, &to));
        screen.serve();
        let mut got = [0; 4];
        match read(at as usize, &mut got) {
            Ok(()) if got == to => return Ok(()),
            Ok(()) => why = format!("{at:06x}: {written:?}, reads {got:02x?}"),
            Err(e) => why = e,
        }
    }
    Err(why)
}

/// Asks, then writes: BACK leaves.
fn agreed(screen: &mut Screen) -> bool {
    screen.say("SHUTTER: write     BACK: leave");
    screen.wait(&[Key::Shutter, Key::Back], true) == Key::Shutter
}

/// The end's lines, or why it stopped and what that means.
type Outcome = Result<&'static [&'static str], (String, &'static str)>;

fn run(screen: &mut Screen) -> Outcome {
    const UNTOUCHED: &str = "Nothing was written. Power may be cut.";
    let early = |why: String| (why, UNTOUCHED);
    screen.say(format!("INSTALL IN FLASH ({})", apx::BUILD_ID));
    let load = payload().map_err(early)?;
    before(screen).map_err(early)?;
    let flash = whole(screen).map_err(early)?;
    let state = recognise(&flash, &load).map_err(early)?;
    let differing = |sectors: &Sectors| -> Sectors { sectors.iter().copied().filter(|&(at, data)| flash[at as usize..][..SECTOR] != *data).collect() };
    let (program, starter) = (differing(&load.program), differing(&load.starter));
    if state == State::Jumped && program.is_empty() {
        return header(screen);
    }
    if state == State::Whole && program.is_empty() {
        return Ok(&["All of it is in the flash already."]);
    }
    screen.clear();
    screen.say(if state == State::Old { "The flash holds our first layout." } else { "Our starter is in: an update of the program." });
    screen.say("To be written, in this order:");
    screen.say(format!(" program  {:3} sectors in 0e3000..1f8000", program.len()));
    if state == State::Old {
        screen.say(format!(" starter  {:3} sectors in 003000..01e000", starter.len()));
        screen.say(" then one bit at 002618: the jump to it");
        screen.say("Stopped before that bit, the camera starts as now.");
    } else {
        screen.say("Stopped in the middle, the camera waits for a");
        screen.say("computer in the ROM's USB loader, screen dark.");
    }
    screen.say("Settings, album: kept.");
    screen.say("Keep the cable in. Do not switch off.");
    if !agreed(screen) {
        return Err(("left".into(), UNTOUCHED));
    }
    jt5295::usb::debug::hold(true);
    screen.clear();
    screen.say("WRITING. Do not switch off, do not touch POWER.");
    screen.say("");
    let started = jt5295::time::ticks();
    let unfinished = if state == State::Old { "The camera still starts as before." } else { "NOT WHOLE: run this again before switching off." };
    let stopped = |why: String| (why, unfinished);
    let total = program.len() + starter.len();
    for (n, &(at, data)) in program.iter().chain(&starter).enumerate() {
        screen.progress(format!("sector {at:06x}  {}/{total}", n + 1));
        sector(screen, &ALLOWED, at as usize, data).map_err(stopped)?;
    }
    // all of it once more, after the last write
    let mut got = [0; SECTOR];
    for &(at, data) in load.program.iter().chain(&load.starter) {
        read(at as usize, &mut got).map_err(stopped)?;
        if got != *data {
            return Err(stopped(format!("sector {at:06x} reads back wrong")));
        }
        screen.serve();
    }
    if state == State::Old {
        screen.say("all read back. The jump...");
        clear(screen, JUMP_AT, JUMP).map_err(stopped)?;
    }
    screen.say(format!("written in {}", since(started)));
    Ok(match state {
        State::Old => &[
            "DONE, all read back: the new starter is in.",
            "",
            "Now try it: switch off, unplug, then plug the cable",
            "in with BACK held. The screen must stay dark and the",
            "computer must see the USB loader. If it does, run",
            "this again for the last step.",
        ],
        State::Jumped => &["DONE, all read back.", "Run this again for the last step."],
        State::Whole => &["DONE, all read back.", "Power may be cut."],
    })
}

/// The last step.
fn header(screen: &mut Screen) -> Outcome {
    screen.clear();
    screen.say("The new starter and the program are in.");
    screen.say("The last step: two bits at 000028, in the header.");
    screen.say("The chip then loads 113 KB at power-on, not 497.");
    screen.say("");
    screen.say("ONLY IF BACK held while plugging in led to the USB");
    screen.say("loader: after this, it is the way back in.");
    screen.say("");
    if !agreed(screen) {
        return Err(("left".into(), "Nothing was written. Power may be cut."));
    }
    jt5295::usb::debug::hold(true);
    clear(screen, COUNT_AT, COUNT).map_err(|why| (why, "The camera starts all the same."))?;
    Ok(&["DONE, read back: all of the new layout is in.", "Power may be cut."])
}

#[unsafe(no_mangle)]
pub extern "C" fn main() -> i32 {
    let mut screen = Screen::new();
    match run(&mut screen) {
        Ok(lines) => screen.end(lines, true),
        Err((why, state)) => screen.end(&[&format!("STOPPED: {why}"), state], true),
    }
}
