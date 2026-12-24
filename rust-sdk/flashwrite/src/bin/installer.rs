//! Puts our starter (../../flashboot) and a program in the camera's flash. **This program writes the flash.** It writes nothing before
//! SHUTTER is pressed on the camera, after the screen has said what will be written, and nothing outside [`ALLOWED`].
//!
//! The order: the program, the copy of what the starter lies over, the starter, each sector read back; then, and only if all of it is right,
//! the four bytes of the switch. Until those, the camera starts the stock firmware as before; if something fails before them, what the
//! sectors held is put back. If our starter is in already, only the program's sectors are written.
#![no_std]
#![no_main]

extern crate alloc;

use alloc::{format, string::String, vec::Vec};
use apx::Key;
use vpc_flashwrite::{SECTOR, SETTINGS, Screen, before, crc, read, sector, since, spi, whole};

/// What `tools/flash_image.py payload` made: "VPIN", the number of sectors n, the checksum of each stock sector below the settings, then n
/// times an address and 4096 bytes, and the checksum of all that. The program's sectors come first, then the copy's, then the starter's.
static PAYLOAD: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/payload.bin"));
const STOCK_SECTORS: usize = SETTINGS / SECTOR;

const PROGRAM: core::ops::Range<u32> = 0x08_3000..0x0d_7000;
const COPY: core::ops::Range<u32> = 0x0d_7000..0x0e_3000;
const STARTER: core::ops::Range<u32> = 0x05_2000..0x05_e000;
const AT_ENTRY: u32 = 0x2618;
const ENTRY_STOCK: [u8; 4] = [0xfc, 0x4f, 0xe1, 0xd7];
/// `l.j` to the starter.
const SWITCH: [u8; 4] = [0x00, 0x40, 0x01, 0x00];
/// Everything this program can change.
const ALLOWED: spi::Allowed = spi::Allowed { sectors: &[PROGRAM, COPY, STARTER], words: &[(AT_ENTRY, SWITCH)] };

fn word(at: usize) -> u32 {
    u32::from_le_bytes([PAYLOAD[at], PAYLOAD[at + 1], PAYLOAD[at + 2], PAYLOAD[at + 3]])
}

struct Payload {
    stock: Vec<u32>,
    sectors: Vec<(u32, &'static [u8])>,
}

fn payload() -> Result<Payload, String> {
    let head = 8 + 4 * STOCK_SECTORS;
    if PAYLOAD.len() < head + 4 || &PAYLOAD[..4] != b"VPIN" {
        return Err("built without anything to install".into());
    }
    let n = word(4) as usize;
    let end = head + n * (4 + SECTOR);
    if PAYLOAD.len() != end + 4 || crc(0, &PAYLOAD[..end]) != word(end) {
        return Err("what was to be installed is damaged".into());
    }
    let sectors: Vec<_> = (0..n).map(|i| head + i * (4 + SECTOR)).map(|at| (word(at), &PAYLOAD[at + 4..][..SECTOR])).collect();
    if sectors.iter().any(|&(at, _)| at as usize % SECTOR != 0 || !ALLOWED.sectors.iter().any(|r| r.contains(&at))) {
        return Err("asked to write outside its places".into());
    }
    Ok(Payload { stock: (0..STOCK_SECTORS).map(|i| word(8 + 4 * i)).collect(), sectors })
}

/// What the flash holds.
#[derive(PartialEq)]
enum State {
    /// Stock, or an installation that stopped before the switch or in it: everything is written.
    Stock,
    /// Our starter is in and the switch is made: only the program.
    Ours,
}

fn recognise(flash: &[u8], load: &Payload) -> Result<State, String> {
    let held = |at: u32| &flash[at as usize..][..SECTOR];
    let is_stock = |i: usize| crc(0, &flash[i * SECTOR..][..SECTOR]) == load.stock[i];
    let entry_sector = AT_ENTRY as usize / SECTOR;
    for i in 0..STOCK_SECTORS {
        let at = (i * SECTOR) as u32;
        if i != entry_sector && !PROGRAM.contains(&at) && !COPY.contains(&at) && !STARTER.contains(&at) && !is_stock(i) {
            return Err(format!("sector {at:06x} is neither stock nor ours"));
        }
    }
    // the entry's sector: stock but for the four bytes, which are the stock ones, the switch, or between the two
    let mut entry = Vec::from(held((entry_sector * SECTOR) as u32));
    let place = AT_ENTRY as usize % SECTOR;
    let found: [u8; 4] = entry[place..place + 4].try_into().unwrap();
    entry[place..place + 4].copy_from_slice(&ENTRY_STOCK);
    let between = (0..4).all(|i| found[i] & !ENTRY_STOCK[i] == 0 && SWITCH[i] & !found[i] == 0);
    if crc(0, &entry) != load.stock[entry_sector] || !between {
        return Err("the stock entry's sector holds something else".into());
    }
    let wanted = |range: core::ops::Range<u32>| load.sectors.iter().filter(move |(at, _)| range.contains(at));
    let starter_in = wanted(STARTER).all(|&(at, data)| held(at) == data) && wanted(COPY).all(|&(at, data)| held(at) == data);
    if found == SWITCH {
        if !starter_in {
            return Err("another starter is in: put stock back first".into());
        }
        return Ok(State::Ours);
    }
    // Before the switch a write may have stopped anywhere in the starter's sectors. An erase only raises bits and a program only clears
    // them down to what it writes: so every bit of what was being erased or written is still set. That is the stock sector (the copy's
    // entry for this one) or ours.
    let covers = |got: &[u8], base: &[u8]| got.iter().zip(base).all(|(g, b)| g & b == *b);
    for &(at, stock) in wanted(COPY) {
        let at = at - COPY.start + STARTER.start;
        let ours = wanted(STARTER).any(|&(a, data)| a == at && covers(held(at), data));
        if !covers(held(at), stock) && !ours {
            return Err(format!("sector {at:06x} is neither stock nor ours"));
        }
    }
    Ok(State::Stock)
}

/// The entry's word is neither stock nor the switch: an earlier run stopped in it. The camera may not start, and no message may say it does.
static mut HALF: bool = false;
const HALF_SAYS: &str = "SWITCH HALF WRITTEN: DO NOT SWITCH OFF.";

fn half() -> bool {
    // SAFETY: one core, no interrupts.
    unsafe { HALF }
}

fn run(screen: &mut Screen) -> Result<(), (String, &'static str)> {
    const UNTOUCHED: &str = "Nothing was written. Power may be cut.";
    let early = |why: String| (why, UNTOUCHED);
    screen.say(format!("INSTALL IN FLASH ({})", apx::BUILD_ID));
    let load = payload().map_err(early)?;
    before(screen).map_err(early)?;
    let flash = whole(screen).map_err(early)?;
    let found = &flash[AT_ENTRY as usize..][..4];
    // SAFETY: one core, no interrupts.
    unsafe { HALF = found != ENTRY_STOCK && found != SWITCH }
    let state = recognise(&flash, &load).map_err(early)?;
    let writes: Vec<(u32, &[u8])> =
        load.sectors.iter().copied().filter(|&(at, data)| (state == State::Stock || PROGRAM.contains(&at)) && flash[at as usize..][..SECTOR] != *data).collect();
    let switch = state == State::Stock;
    if writes.is_empty() && !switch {
        screen.say("All of it is in the flash already.");
        return Ok(());
    }
    screen.clear();
    screen.say(if switch { "The flash holds stock (or a part install)." } else { "Our starter is in: an update of the program." });
    let count = |r: core::ops::Range<u32>| writes.iter().filter(|(at, _)| r.contains(at)).count();
    screen.say("To be written, in this order:");
    screen.say(format!(" program  {:3} sectors in 083000..0d7000", count(PROGRAM)));
    if switch {
        screen.say(format!(" copy     {:3} sectors in 0d7000..0e3000", count(COPY)));
        screen.say(format!(" starter  {:3} sectors in 052000..05e000", count(STARTER)));
        screen.say(" then 4 bytes at 002618: the switch");
    }
    screen.say("Stock photo frames are lost. Settings, album kept.");
    if !switch {
        screen.say("Until the program is whole, the camera only");
        screen.say("reaches the USB loader when it starts.");
    }
    if half() {
        screen.say(HALF_SAYS);
        screen.say("An earlier run stopped there. Write it now.");
    }
    screen.say("Keep the cable in. Do not switch off.");
    screen.say("SHUTTER: write     BACK: leave");
    if screen.wait(&[Key::Shutter, Key::Back], true) == Key::Back {
        return Err(("left".into(), UNTOUCHED));
    }
    jt5295::usb::debug::hold(true);
    screen.clear();
    screen.say("WRITING. Do not switch off, do not touch POWER.");
    screen.say("");
    let started = jt5295::time::ticks();
    // What the sectors held is in `flash`, and goes back if something fails before the switch.
    let mut failed = None;
    let mut done = 0;
    for (n, &(at, data)) in writes.iter().enumerate() {
        screen.progress(format!("sector {at:06x}  {}/{}", n + 1, writes.len()));
        done = n + 1;
        if let Err(why) = sector(screen, &ALLOWED, at as usize, data) {
            failed = Some(why);
            break;
        }
    }
    if failed.is_none() {
        // all of it once more, after the last write
        let mut got = [0; SECTOR];
        for &(at, data) in &load.sectors {
            if (switch || PROGRAM.contains(&at)) && (read(at as usize, &mut got).is_err() || crc(0, &got) != crc(0, data)) {
                failed = Some(format!("sector {at:06x} reads back wrong"));
                break;
            }
        }
    }
    if let Some(why) = failed {
        screen.say(why.clone());
        if !switch {
            return Err((why, "The program is not whole: run this again, or BACK at power-on. Power may be cut."));
        }
        screen.say("putting back what was there...");
        screen.say("");
        let mut back = true;
        for &(at, _) in &writes[..done] {
            screen.progress(format!("putting back {at:06x}"));
            back &= sector(screen, &ALLOWED, at as usize, &flash[at as usize..][..SECTOR]).is_ok();
        }
        let state = if back { "The flash is as before. Power may be cut." } else { "Not all put back; stock still starts. Power may be cut." };
        return Err((why, state));
    }
    if switch {
        screen.say("all read back. The switch...");
        let mut got = [0; 4];
        let mut tries = 0;
        loop {
            let written = spi::change(&ALLOWED, spi::Change::Program(AT_ENTRY, &SWITCH));
            let back = read(AT_ENTRY as usize, &mut got);
            if back.is_ok() && got == SWITCH {
                break;
            }
            tries += 1;
            if tries == 1 || tries % 1000 == 0 {
                screen.say(format!("switch: {written:?}, reads {got:02x?}"));
            }
            // untouched: give up and leave stock as it starts. Part written: there is no way but on
            if back.is_ok() && got == ENTRY_STOCK && tries >= vpc_flashwrite::TRIES && !half() {
                return Err(("the switch cannot be written".into(), "Stock still starts. Power may be cut."));
            }
            if tries == vpc_flashwrite::TRIES {
                // SAFETY: one core, no interrupts.
                unsafe { HALF = true }
                screen.say(HALF_SAYS);
                screen.say("It may not start now. Still retrying. If it goes");
                screen.say("on, start the restorer over USB (ramlaunch.py).");
                jt5295::usb::debug::hold(false);
            }
            screen.serve();
        }
    }
    screen.say(format!("written in {}", since(started)));
    Ok(())
}

#[unsafe(no_mangle)]
pub extern "C" fn main() -> i32 {
    let mut screen = Screen::new();
    match run(&mut screen) {
        Ok(()) => screen.end(&["DONE, all read back.", "Power may be cut."], true),
        Err((why, _)) if half() => screen.end(&[&format!("STOPPED: {why}"), HALF_SAYS, "Run the installer again or the restorer, by USB."], false),
        Err((why, state)) => screen.end(&[&format!("STOPPED: {why}"), state], true),
    }
}
