//! Puts our starter (../../flashboot) and a program in the camera's flash, as tools/flash_image.py lays them out, over the stock firmware or over an
//! install of this kind. **This program writes the flash.** It writes nothing before SHUTTER is pressed on the camera, after the screen has said
//! what will be written, and nothing outside [`FIRST_TIME`] or [`UPDATE`].
//!
//! The starter is in the flash twice, and the chooser (../../flashboot/src/chooser.rs) starts the one that is whole.
//!
//! Over the stock firmware: the program; the starter in its second place; the sector of the first instructions and the chooser; the jump to them,
//! by clearing bits; the starter in its first place; two bits of the header, after which the BootROM loads the starter's part only.
//! **From the first write of the second place to the jump, nothing starts**: the starter lies over code that the stock firmware runs. A camera
//! that loses power then has to be opened. This runs with USB power and a battery that is not low, and it can be run again while it has power.
//!
//! Over an install: the program, the second place, the first. Only one starter is ever being written, and only while the other is whole. Stopped
//! anywhere, the camera starts; but if the program is being written, the starter finds it damaged and goes to the USB loader: this can be run
//! again from there.
#![no_std]
#![no_main]

extern crate alloc;

use alloc::{format, string::String, vec::Vec};
use apx::{Key, println};
use vpc_flashwrite::guard::{COUNT, COUNT_AT, ENTRY, FIRST_TIME, JUMP, JUMP_AT, PROGRAM, SPARE, STARTER, UPDATE};
use vpc_flashwrite::{SECTOR, Screen, TRIES, before, crc, read, sector, since, spi, whole};

/// What `tools/flash_image.py payload` made: "VPI5", how many sectors of the program and of the starter; the checksums of the first three stock
/// sectors; the sectors, each after its address; the checksum of all that.
static PAYLOAD: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/payload.bin"));

/// The last 16 bytes of the starter's place.
const RECORD_AT: u32 = 0x01_dff0;
/// The stock sectors before the starter.
const FIRST: usize = (STARTER.start as usize) / SECTOR;

/// What the stock firmware has at [`JUMP_AT`],
const JUMP_STOCK: [u8; 4] = [0xfc, 0x4f, 0xe1, 0xd7];
/// and at [`COUNT_AT`].
const COUNT_STOCK: [u8; 4] = 994u32.to_le_bytes();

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
    let head = 12 + 4 * FIRST;
    if PAYLOAD.len() < head + 4 || &PAYLOAD[..4] != b"VPI5" {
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
    Ok(Payload { sums: (0..FIRST).map(|i| word(12 + 4 * i)).collect(), program, starter })
}

/// What the flash holds.
#[derive(Clone, Copy, PartialEq)]
enum State {
    /// The jump is not ours yet: the stock firmware, or a first install that was stopped before the jump was whole.
    Stock,
    /// The chooser runs.
    Ours,
}

fn at(flash: &[u8], address: u32) -> u32 {
    u32::from_le_bytes(flash[address as usize..][..4].try_into().unwrap())
}
/// Whether the starter in this place is the one of this record, as the chooser finds out.
fn starts(flash: &[u8], place: u32, record: &[u8]) -> bool {
    let length = at(record, 4);
    if at(record, 0) != 0x5650_4353 || length == 0 || length % 4 != 0 || length > RECORD_AT - ENTRY.end + ENTRY.start - STARTER.start {
        return false;
    }
    let (mut plain, mut running) = (0u32, 0u32);
    for i in (0..length).step_by(4) {
        let first = ENTRY.start - STARTER.start;
        plain = plain.wrapping_add(at(flash, place + if i < first { i } else { i + ENTRY.end - ENTRY.start }));
        running = running.wrapping_add(plain);
    }
    (plain, running) == (at(record, 8), at(record, 12))
}
/// The same with the record that is there.
fn whole_at(flash: &[u8], place: u32) -> bool {
    starts(flash, place, &flash[(place + RECORD_AT - STARTER.start) as usize..][..16])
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
    // what clearing bits can still make ours
    let between = |held: [u8; 4], stock: [u8; 4], ours: [u8; 4]| (0..4).all(|i| held[i] & !stock[i] == 0 && ours[i] & !held[i] == 0);
    if !between(count, COUNT_STOCK, COUNT) {
        return Err("the header's count is not one of ours".into());
    }
    if jump == JUMP {
        let ours = load.starter.iter().find(|(at, _)| *at == ENTRY.start).ok_or("no chooser")?.1;
        if flash[ENTRY.start as usize..ENTRY.end as usize] != *ours {
            return Err("the sector that starts the camera is not ours".into());
        }
        return Ok(State::Ours);
    }
    if !between(jump, JUMP_STOCK, JUMP) || count != COUNT_STOCK {
        return Err("the jump is not one of ours".into());
    }
    Ok(State::Stock)
}

/// Clears bits of a word until it reads as `to`.
fn clear(screen: &mut Screen, allowed: &spi::Allowed, at: u32, to: [u8; 4]) -> Result<(), String> {
    let mut why = String::new();
    for _ in 0..4 * TRIES {
        let written = spi::change(allowed, spi::Change::Program(at, &to));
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

/// Writes sectors, `further` on from where they say.
fn put<'a>(screen: &mut Screen, allowed: &spi::Allowed, what: &str, sectors: impl Iterator<Item = (u32, &'a [u8])>, further: u32) -> Result<(), String> {
    for (at, data) in sectors {
        screen.progress(format!("{what}: sector {:06x}", at + further));
        sector(screen, allowed, (at + further) as usize, data)?;
    }
    Ok(())
}

fn run(screen: &mut Screen) -> Outcome {
    const UNTOUCHED: &str = "Nothing was written. Power may be cut.";
    let early = |why: String| (why, UNTOUCHED);
    screen.say(format!("INSTALL IN FLASH ({})", apx::BUILD_ID));
    let load = payload().map_err(early)?;
    before(screen).map_err(early)?;
    let flash = whole(screen).map_err(early)?;
    let state = recognise(&flash, &load).map_err(early)?;
    let holds = |&(at, data): &(u32, &'static [u8]), further: u32| flash[(at + further) as usize..][..SECTOR] == *data;
    let program = load.program.iter().filter(|s| !holds(s, 0)).count();
    let (first, second) = (load.starter.iter().all(|s| holds(s, 0)), load.starter.iter().all(|s| holds(s, SPARE)));
    let counted = at(&flash, COUNT_AT) == u32::from_le_bytes(COUNT);
    if state == State::Ours && program == 0 && first && second && counted {
        return Ok(&["All of it is in the flash already."]);
    }
    // one of the two is to be whole at any time: with none, nothing can be lost
    let (one, other) = (whole_at(&flash, STARTER.start), whole_at(&flash, STARTER.end));
    if state == State::Ours && !one && !other {
        println!("FW neither starter is whole");
    }
    screen.clear();
    // (35 letters a row, and the last 13 rows are seen)
    screen.say(match state {
        State::Stock => "A first install, over stock.",
        State::Ours => "Our starter is in: an update.",
    });
    screen.say("To be written, in this order:");
    if program != 0 {
        screen.say(format!(" program  {program:3} sectors from 0e3000"));
    }
    if state == State::Stock || !second {
        screen.say(" starter  2nd place, from 01e000");
    }
    if state == State::Stock {
        screen.say(" entry    012000, and the jump");
    }
    if state == State::Stock || !first {
        screen.say(" starter  1st place, from 003000");
    }
    if !counted {
        screen.say(" header   two bits at 000028");
    }
    if state == State::Stock {
        screen.say("NOTHING STARTS between the 2nd");
        screen.say("place and the jump: without power");
        screen.say("then, the camera has to be opened.");
    } else if program != 0 {
        screen.say("Stopped in the program, the camera");
        screen.say("waits in the ROM's USB loader.");
    } else {
        screen.say("Stopped anywhere, it still starts.");
    }
    screen.say("Settings and album are kept.");
    screen.say("Keep the cable in, do not turn off.");
    if !agreed(screen) {
        return Err(("left".into(), UNTOUCHED));
    }
    jt5295::usb::debug::hold(true);
    screen.clear();
    screen.say("WRITING. Do not switch off, do not touch POWER.");
    screen.say("");
    let started = jt5295::time::ticks();
    write(screen, &flash, &load, state, one, other).map_err(|why| (why, "NOT WHOLE: run this again before switching off."))?;
    screen.say(format!("written in {}", since(started)));
    Ok(&["DONE, all read back.", "Power may be cut."])
}

/// `one` and `other`: whether the starter in the first and in the second place is whole.
fn write(screen: &mut Screen, flash: &[u8], load: &Payload, state: State, one: bool, other: bool) -> Result<(), String> {
    let allowed = if state == State::Stock { &FIRST_TIME } else { &UPDATE };
    let entry = |&&(at, _): &&(u32, &'static [u8])| at == ENTRY.start;
    let not_entry = |s: &&(u32, &'static [u8])| !entry(s);
    put(screen, allowed, "program", load.program.iter().copied(), 0)?;
    if state == State::Ours && !one && other && load.starter.iter().any(|&(at, data)| flash[(at + SPARE) as usize..][..SECTOR] != *data) {
        // the second place is what starts the camera, and it is about to be written: its starter goes to the first place before
        let held = load.starter.iter().filter(not_entry).map(|&(at, _)| (at, &flash[(at + SPARE) as usize..][..SECTOR]));
        put(screen, allowed, "first place", held, 0)?;
    }
    put(screen, allowed, "second place", load.starter.iter().copied(), SPARE)?;
    check(screen, load, SPARE)?;
    if state == State::Stock {
        // as early as can be: from here on the chooser starts the second place
        put(screen, allowed, "entry", load.starter.iter().filter(entry).copied(), 0)?;
        screen.say("the jump...");
        clear(screen, allowed, JUMP_AT, JUMP)?;
    }
    put(screen, allowed, "first place", load.starter.iter().filter(not_entry).copied(), 0)?;
    // all of it once more, after the last write
    check(screen, load, 0)?;
    check(screen, load, SPARE)?;
    let mut got = [0; SECTOR];
    for &(at, data) in &load.program {
        read(at as usize, &mut got)?;
        if got != *data {
            return Err(format!("sector {at:06x} reads back wrong"));
        }
        screen.serve();
    }
    // the BootROM then loads the starter's part only
    clear(screen, allowed, COUNT_AT, COUNT)
}

/// The starter in one of its places reads as it should.
fn check(screen: &mut Screen, load: &Payload, further: u32) -> Result<(), String> {
    let mut got = [0; SECTOR];
    for &(at, data) in &load.starter {
        read((at + further) as usize, &mut got)?;
        if got != *data {
            return Err(format!("sector {:06x} reads back wrong", at + further));
        }
        screen.serve();
    }
    Ok(())
}

#[unsafe(no_mangle)]
pub extern "C" fn main() -> i32 {
    let mut screen = Screen::new();
    match run(&mut screen) {
        Ok(lines) => screen.end(lines, true),
        Err((why, state)) => screen.end(&[&format!("STOPPED: {why}"), state], true),
    }
}
