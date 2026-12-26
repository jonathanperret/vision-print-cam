//! Puts our starter (../../flashboot) and a program in the camera's flash, in layout 3 (tools/flash_image.py), over layout 1, 2 or itself.
//! **This program writes the flash.** It writes nothing before SHUTTER is pressed on the camera, after the screen has said what will be
//! written, and nothing outside [`OVER_ONE`] or [`OVER_TWO`].
//!
//! The starter is in the flash twice, and the chooser (../../flashboot/src/chooser.rs) starts the one that is whole. Only one of them is ever being
//! written, and only while the other is whole. Stopped anywhere, the camera starts; but if the program is being written, the starter finds it damaged
//! and goes to the USB loader: this can be run again from there.
//!
//! Over layout 2 (one starter, no chooser): the program; the record of the starter that is there; the new one in its second place; the chooser, where
//! the flash is blank; then the four steps that lead to it ([`TURN`]); then the new starter in its first place.
//!
//! Over layout 1, in two runs. The first writes the program and both starters, where layout 1 has nothing that a start needs, each sector read
//! back; then, only if all of it is right, the jump: one bit cleared, after which the new starter runs. The second, once somebody has seen that
//! BACK held while the cable goes in leads to the USB loader, clears two bits of the header, after which the BootROM loads the starter's part only.
#![no_std]
#![no_main]

extern crate alloc;

use alloc::{format, string::String, vec::Vec};
use apx::{Key, println};
use vpc_flashwrite::guard::{CHOOSER_AT, COUNT, COUNT_AT, ENTRY, JUMP, JUMP_AT, OVER_ONE, OVER_TWO, PROGRAM, SPARE, STARTER, TURN, TURN_AT};
use vpc_flashwrite::{SECTOR, Screen, TRIES, before, crc, read, sector, since, spi, whole};

/// What `tools/flash_image.py payload` made: "VPI4", how many sectors of the program and of the starter; the record of the starter of layout 2; the
/// checksums of the first three stock sectors and of the twelve that hold the starter of layout 1; the sectors, each after its address; the checksum of all that.
static PAYLOAD: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/payload.bin"));

/// The last 16 bytes of the starter's place.
const RECORD_AT: u32 = 0x01_dff0;
/// The instruction that the steps of [`TURN`] change, as it is before them.
const TURN_FROM: u32 = 0xa484_fffe;
const OLD_STARTER: core::ops::Range<u32> = 0x05_2000..0x05_e000;
const FIRST: usize = (STARTER.start as usize) / SECTOR;
const SUMS: usize = FIRST + (OLD_STARTER.end - OLD_STARTER.start) as usize / SECTOR;

/// What is at [`JUMP_AT`] before.
const JUMP_STOCK: [u8; 4] = [0xfc, 0x4f, 0xe1, 0xd7];
const JUMP_OLD: [u8; 4] = [0x00, 0x40, 0x01, 0x00];
/// And at [`COUNT_AT`].
const COUNT_STOCK: [u8; 4] = 994u32.to_le_bytes();

fn word(at: usize) -> u32 {
    u32::from_le_bytes([PAYLOAD[at], PAYLOAD[at + 1], PAYLOAD[at + 2], PAYLOAD[at + 3]])
}

type Sectors = Vec<(u32, &'static [u8])>;

struct Payload {
    /// Of the starter of layout 2.
    record: &'static [u8],
    sums: Vec<u32>,
    program: Sectors,
    starter: Sectors,
}

fn payload() -> Result<Payload, String> {
    let head = 28 + 4 * SUMS;
    if PAYLOAD.len() < head + 4 || &PAYLOAD[..4] != b"VPI4" {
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
    Ok(Payload { sums: (0..SUMS).map(|i| word(28 + 4 * i)).collect(), record: &PAYLOAD[12..28], program, starter })
}

/// What the flash holds.
#[derive(Clone, Copy, PartialEq)]
enum State {
    /// The starter of layout 1 is the one that runs.
    Old,
    /// The starter of layout 2 runs, or could: the way to the chooser is not whole.
    Two,
    /// The chooser runs.
    Three,
}

fn at(flash: &[u8], address: u32) -> u32 {
    u32::from_le_bytes(flash[address as usize..][..4].try_into().unwrap())
}
fn turned(flash: &[u8]) -> u32 {
    at(flash, TURN_AT)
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
    let between = (0..4).all(|i| count[i] & !COUNT_STOCK[i] == 0 && COUNT[i] & !count[i] == 0);
    if !between {
        return Err("the header's count is not one of ours".into());
    }
    if jump == JUMP {
        let ours = load.starter.iter().find(|(at, _)| *at == ENTRY.start).ok_or("no chooser")?.1;
        let held = &flash[ENTRY.start as usize..ENTRY.end as usize];
        if held == ours {
            return Ok(State::Three);
        }
        // what can still become ours by clearing bits, at the two places where it may differ
        let turn = (TURN_AT - ENTRY.start) as usize..(TURN_AT - ENTRY.start) as usize + 4;
        let chooser = (CHOOSER_AT - ENTRY.start) as usize;
        let known = (0..SECTOR).all(|i| held[i] == ours[i] || (turn.contains(&i) || i >= chooser) && ours[i] & !held[i] == 0);
        // a chooser that is not whole is never led to: one that runs and is not ours is another one
        let runs = turned(flash) == at(ours, TURN_AT - ENTRY.start);
        if !known || runs || turned(flash) & !TURN_FROM != 0 {
            return Err("the starter that runs is not known".into());
        }
        if !starts(flash, STARTER.start, load.record) {
            return Err("the starter that runs is not known, or damaged".into());
        }
        return Ok(State::Two);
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

/// Programs what is blank, a page at a time, and reads it back.
fn fill(screen: &mut Screen, start: u32, data: &[u8]) -> Result<(), String> {
    let mut why = String::new();
    for _ in 0..TRIES {
        let mut done = 0;
        while done < data.len() {
            let from = start + done as u32;
            let n = (256 - from as usize % 256).min(data.len() - done);
            let page = &data[done..][..n];
            if page.iter().any(|&b| b != 0xff) {
                let _ = spi::change(&OVER_TWO, spi::Change::Program(from, page));
                screen.serve();
            }
            done += n;
        }
        let mut got = alloc::vec![0; data.len()];
        match read(start as usize, &mut got) {
            Ok(()) if got == data => return Ok(()),
            Ok(()) => why = format!("{start:06x} reads back wrong"),
            Err(e) => why = e,
        }
    }
    Err(why)
}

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
    if state == State::Three && program == 0 && first && second {
        return if counted { Ok(&["All of it is in the flash already."]) } else { header(screen) };
    }
    // over the chooser, one of the two is to be whole at any time: with none, nothing can be lost
    let (one, other) = (whole_at(&flash, STARTER.start), whole_at(&flash, STARTER.end));
    if state == State::Three && !one && !other {
        println!("FW neither starter is whole");
    }
    screen.clear();
    screen.say(match state {
        State::Old => "The flash holds our first layout.",
        State::Two => "Our starter is in: a new one, and room for two.",
        State::Three => "Our starter is in twice: an update.",
    });
    screen.say("To be written, in this order:");
    if program != 0 {
        screen.say(format!(" program  {program:3} sectors in 0e3000..1f8000"));
    }
    if !(first && second) {
        screen.say(" starter  its second place, 01e000..039000");
        if state == State::Two {
            screen.say(" chooser  0126e4..013000, blank now; 0126bc");
        }
        screen.say(" starter  its first place, 003000..01e000");
    }
    if state == State::Old {
        screen.say(" then one bit at 002618: the jump to it");
        screen.say("Stopped before that bit, the camera starts as now.");
    } else if program != 0 {
        screen.say("Stopped in the program, the camera waits for a");
        screen.say("computer in the ROM's USB loader, screen dark.");
    } else {
        screen.say("Stopped anywhere, the camera still starts.");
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
    write(screen, &flash, &load, state, one, other).map_err(|why| (why, unfinished))?;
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
        _ if !counted => &["DONE, all read back.", "Run this again for the last step."],
        _ => &["DONE, all read back.", "Power may be cut."],
    })
}

/// `one` and `other`: whether the starter in the first and in the second place is whole.
fn write(screen: &mut Screen, flash: &[u8], load: &Payload, state: State, one: bool, other: bool) -> Result<(), String> {
    let allowed = if state == State::Old { &OVER_ONE } else { &OVER_TWO };
    let not_entry = |&&(at, _): &&(u32, &'static [u8])| at != ENTRY.start;
    put(screen, allowed, "program", load.program.iter().copied(), 0)?;
    if state == State::Two {
        // the chooser must find the starter that is there good
        fill(screen, RECORD_AT, load.record)?;
    }
    if state == State::Three && !one && other && load.starter.iter().any(|&(at, data)| flash[(at + SPARE) as usize..][..SECTOR] != *data) {
        // the second place is what starts the camera, and it is about to be written: its starter goes to the first place before
        let held = load.starter.iter().filter(not_entry).map(|&(at, _)| (at, &flash[(at + SPARE) as usize..][..SECTOR]));
        put(screen, allowed, "first place", held, 0)?;
    }
    put(screen, allowed, "second place", load.starter.iter().copied(), SPARE)?;
    check(screen, load, SPARE)?;
    if state == State::Two {
        let ours = load.starter.iter().find(|(at, _)| *at == ENTRY.start).ok_or("no chooser")?.1;
        fill(screen, CHOOSER_AT, &ours[(CHOOSER_AT - ENTRY.start) as usize..])?;
        for step in TURN {
            let mut got = [0; 4];
            read(TURN_AT as usize, &mut got)?;
            // a step that was passed already, by a run that was stopped, leaves fewer bits than it asks for
            if u32::from_le_bytes(got) & !step != 0 {
                clear(screen, allowed, TURN_AT, step.to_le_bytes())?;
            }
        }
    }
    if state == State::Old {
        put(screen, allowed, "first place", load.starter.iter().copied(), 0)?;
    } else {
        put(screen, allowed, "first place", load.starter.iter().filter(not_entry).copied(), 0)?;
    }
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
    if state == State::Old {
        screen.say("all read back. The jump...");
        clear(screen, allowed, JUMP_AT, JUMP)?;
    }
    Ok(())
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
    clear(screen, &OVER_TWO, COUNT_AT, COUNT).map_err(|why| (why, "The camera starts all the same."))?;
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
