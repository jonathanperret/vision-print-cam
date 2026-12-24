//! Tries our way of writing the flash on its last 4 KB (0x1ff000), which the stock firmware neither reads nor writes: pages copied from the
//! stock firmware, then only the four bytes at the place of its entry (0x2618) changed without an erase, as the switch to our starter would
//! be. **This program writes the flash.** It writes nothing before SHUTTER (or M) is pressed, and nothing outside that sector (spi.rs).
//!
//!   SHUTTER  write the 16 pages, check, erase, check
//!   M        write and check, and leave the pages: started again, the program reads them and SHUTTER erases them
//!
//! A sector that holds part of what this program writes (an interrupted run) is only erased. Any other contents: nothing is written.
//! The rest of the flash is summed before the first write and after the last. POWER held 3 s quits.
#![no_std]
#![no_main]

extern crate alloc;

mod spi;

use alloc::{format, string::String, vec, vec::Vec};
use apx::{
    Board, Key,
    display::{Idx, Palette, Rgb},
    println,
};
use embedded_graphics::{
    mono_font::{MonoTextStyle, ascii::FONT_6X10},
    prelude::*,
    text::Text,
};
use spi::{Change, FIRST};

const PAGE: usize = 256;
const SECTOR: usize = 4096;
/// The stock page that is copied, the place in it of the entry, and what the switch writes there.
const COPIED: u32 = 0x2600;
const COPIED_CRC: u32 = 0x364f_3811;
const AT_ENTRY: usize = 0x18;
const ENTRY_STOCK: [u8; 4] = [0xfc, 0x4f, 0xe1, 0xd7];
const SWITCH: [u8; 4] = [0x00, 0x40, 0x01, 0x00];
/// The checksum of the dump's 0 to 0x1f7fff, everything before the settings.
const BEFORE_SETTINGS_CRC: u32 = 0x64fc_98f5;
const READS: usize = 5;

struct Screen {
    board: Board,
    lines: Vec<String>,
}

impl Screen {
    /// A line on the screen and in the log.
    fn say(&mut self, line: String) {
        println!("FT {line}");
        if self.lines.len() == 23 {
            self.lines.remove(0);
        }
        self.lines.push(line);
        let frame = &mut self.board.frame;
        let _ = frame.clear(Idx(0));
        for (i, line) in self.lines.iter().enumerate() {
            let _ = Text::new(line, Point::new(4, 9 + 10 * i as i32), MonoTextStyle::new(&FONT_6X10, Idx(1))).draw(frame);
        }
        self.board.display.present(&self.board.frame);
        apx::service();
    }
    fn serve(&mut self) {
        apx::service();
        if self.board.quit_asked() {
            apx::exit();
        }
    }
    /// The next of these keys to be pressed.
    fn wait(&mut self, keys: &[Key]) -> Key {
        while self.board.keys.next_event().is_some() {}
        loop {
            self.serve();
            while let Some(event) = self.board.keys.next_event() {
                if event.pressed && keys.contains(&event.key) {
                    return event.key;
                }
            }
        }
    }
    fn end(mut self, verdict: String) -> ! {
        self.say(verdict);
        self.say("Hold POWER 3 s to leave".into());
        loop {
            self.serve();
        }
    }
}

fn crc(running: u32, data: &[u8]) -> u32 {
    !data.iter().fold(!running, |mut c, &b| {
        c ^= b as u32;
        for _ in 0..8 {
            c = c >> 1 ^ 0xedb8_8320 & (c & 1).wrapping_neg();
        }
        c
    })
}

fn read(at: u32, to: &mut [u8]) -> Result<(), String> {
    let mut flash = jt5295::flash::Flash::open().map_err(|e| format!("cannot read the flash: {e:?}"))?;
    flash.read(at, to).map_err(|e| format!("cannot read the flash: {e:?}"))
}

/// The places where spi.rs's own reading is held against the driver's: code, the settings, and the sector to be written.
const COMPARED: [u32; 3] = [COPIED, 0x1f_8000, FIRST];

/// Nothing is written before this: the way spi.rs sends an address is the way it will send those of the writes.
fn own_path(screen: &mut Screen) -> Result<(), String> {
    for at in COMPARED {
        let (mut driver, mut own) = ([0; PAGE], [0; PAGE]);
        for _ in 0..READS {
            read(at, &mut driver)?;
            spi::read(at, &mut own).map_err(|e| format!("own read of {at:06x}: {e:?}, nothing written"))?;
            if own != driver {
                return Err(format!("own read differs at {at:06x}, nothing written"));
            }
        }
    }
    screen.say(format!("own reads agree: 002600, 1f8000, 1ff000 (x{READS})"));
    Ok(())
}

/// The checksums of everything below the last sector, and of everything below the settings.
fn rest(screen: &mut Screen) -> Result<(u32, u32), String> {
    let mut buffer = vec![0; SECTOR];
    let (mut all, mut before_settings) = (0, 0);
    for at in (0..FIRST).step_by(SECTOR) {
        read(at, &mut buffer)?;
        all = crc(all, &buffer);
        if at + (SECTOR as u32) == 0x1f_8000 {
            before_settings = all;
        }
        screen.serve();
    }
    Ok((all, before_settings))
}

/// The sector read [`READS`] times: the first reading, and how many bits were not the same in all.
fn sector() -> Result<(Vec<u8>, u32), String> {
    let (mut first, mut again) = (vec![0; SECTOR], vec![0; SECTOR]);
    let mut differing = vec![0u8; SECTOR];
    read(FIRST, &mut first)?;
    for _ in 1..READS {
        read(FIRST, &mut again)?;
        for ((d, a), b) in differing.iter_mut().zip(&first).zip(&again) {
            *d |= a ^ b;
        }
    }
    Ok((first, differing.iter().map(|d| d.count_ones()).sum()))
}

fn wrong_bits(got: &[u8], wanted: &[u8]) -> u32 {
    got.iter().zip(wanted).map(|(g, w)| (g ^ w).count_ones()).sum()
}

/// The 16 pages written and switched one by one, the whole sector read back after each. The number of wrong and of unstable bits seen.
fn write(screen: &mut Screen, stock: &[u8; PAGE], patched: &[u8; PAGE]) -> Result<(u32, u32), String> {
    let mut wanted = vec![0xff; SECTOR];
    let (mut wrong, mut unstable) = (0, 0);
    let (mut pages, mut fours) = ((u32::MAX, 0), (u32::MAX, 0));
    let span = |(low, high): (u32, u32), t: u32| (low.min(t), high.max(t));
    let failed = |page: usize, what: &str, e: spi::Error| format!("page {page}: {what}: {e:?}");
    for page in 0..SECTOR / PAGE {
        let at = FIRST + (page * PAGE) as u32;
        pages = span(pages, spi::change(Change::Program(at, stock)).map_err(|e| failed(page, "program", e))?);
        wanted[page * PAGE..][..PAGE].copy_from_slice(stock);
        let (got, moving) = sector()?;
        let before = wrong_bits(&got, &wanted);
        fours = span(fours, spi::change(Change::Program(at + AT_ENTRY as u32, &SWITCH)).map_err(|e| failed(page, "four bytes", e))?);
        wanted[page * PAGE..][..PAGE].copy_from_slice(patched);
        let (got, moving2) = sector()?;
        let after = wrong_bits(&got, &wanted);
        let four = &got[page * PAGE + AT_ENTRY..][..4];
        if page == 0 || before.max(after) > wrong || moving.max(moving2) > unstable {
            screen.say(format!("page {page:2}: {:02x}{:02x}{:02x}{:02x} wrong {before}/{after} unstable {moving}/{moving2}", four[0], four[1], four[2], four[3]));
        }
        wrong = wrong.max(after).max(before);
        unstable = unstable.max(moving).max(moving2);
    }
    screen.say(format!("16 pages written: wrong bits {wrong}, unstable {unstable}"));
    screen.say(format!("page {}..{} us, 4 bytes {}..{} us", pages.0, pages.1, fours.0, fours.1));
    Ok((wrong, unstable))
}

/// Erases the sector and checks that it is blank.
fn erase(screen: &mut Screen) -> Result<(), String> {
    let t = spi::change(Change::Erase(FIRST)).map_err(|e| format!("erase: {e:?}"))?;
    let (got, moving) = sector()?;
    let wrong = wrong_bits(&got, &[0xff; SECTOR]);
    screen.say(format!("erased in {t} us: not blank {wrong} bits, unstable {moving}"));
    if wrong + moving != 0 {
        return Err(format!("not blank after the erase ({wrong} bits, {moving} unstable)"));
    }
    Ok(())
}

#[cfg(feature = "refusals")]
fn refusals(screen: &mut Screen) {
    let data = [0u8; 4];
    for at in [0, 0x2618, 0x1f_8000, 0x1f_9000, FIRST - 4, FIRST - 1, spi::END, 0x21_f000, FIRST + 0xfe] {
        let got = spi::change(Change::Program(at, &data));
        screen.say(format!("refusal: program {at:06x}: {got:?}"));
    }
    for at in [0, 0x1f_8000, 0x1f_e000, FIRST + 4, spi::END] {
        let got = spi::change(Change::Erase(at));
        screen.say(format!("refusal: erase {at:06x}: {got:?}"));
    }
}

fn run(screen: &mut Screen) -> Result<String, String> {
    screen.say(format!("FLASH WRITE TEST, sector 1ff000 ({})", apx::BUILD_ID));
    #[cfg(feature = "refusals")]
    refusals(screen);
    let chip = jt5295::flash::Flash::open().map_err(|e| format!("cannot read the flash: {e:?}"))?.jedec();
    let (status1, status2) = spi::status().map_err(|e| format!("status: {e:?}"))?;
    screen.say(format!("chip {chip:06x}, status {status1:02x} {status2:02x}"));
    if !spi::CHIPS.contains(&chip) {
        return Err(format!("unknown chip {chip:06x}, nothing written"));
    }
    // busy, write enabled, block protection (BP, TB, SEC, SRP) and the complement bit
    if status1 != 0 || status2 & 0x41 != 0 {
        return Err("status registers not as expected (protected?), nothing written".into());
    }
    let mut stock = [0; PAGE];
    read(COPIED, &mut stock)?;
    if crc(0, &stock) != COPIED_CRC || stock[AT_ENTRY..][..4] != ENTRY_STOCK {
        return Err("the page at 2600 is not the stock one, nothing written".into());
    }
    let mut patched = stock;
    patched[AT_ENTRY..][..4].copy_from_slice(&SWITCH);
    own_path(screen)?;

    screen.say("summing the rest of the flash...".into());
    let (all, before_settings) = rest(screen)?;
    screen.say(format!("rest 000000-1fefff: CRC {all:08x}"));
    screen.say(format!("000000-1f7fff as the dump: {}", if before_settings == BEFORE_SETTINGS_CRC { "yes" } else { "NO" }));

    // What the sector holds: nothing; or only bits that our writing clears, so it is what an earlier run left; or something else.
    let (found, moving) = sector()?;
    let blank = moving == 0 && found.iter().all(|&b| b == 0xff);
    let ours = !blank && found.iter().enumerate().all(|(i, &b)| b & patched[i % PAGE] == patched[i % PAGE]);
    let (wrong, unstable) = if blank {
        screen.say("sector 1ff000: blank".into());
        screen.say("SHUTTER: write, check, erase".into());
        screen.say("M: write, check, LEAVE it written".into());
        let key = screen.wait(&[Key::Shutter, Key::M]);
        let written = write(screen, &stock, &patched);
        if key == Key::M {
            let (wrong, unstable) = written?;
            let after = rest(screen)?.0;
            screen.say(format!("rest CRC after: {after:08x}"));
            if after != all {
                return Err("THE REST OF THE FLASH CHANGED".into());
            }
            if wrong + unstable != 0 {
                return Err(format!("wrong bits {wrong}, unstable {unstable} (left written)"));
            }
            return Ok("PASS so far, pages LEFT written".into());
        }
        // erased whatever the writing said
        let erased = erase(screen);
        let written = written?;
        erased?;
        written
    } else if ours {
        let whole = (0..SECTOR / PAGE).filter(|p| found[p * PAGE..][..PAGE] == patched).count();
        screen.say(format!("sector 1ff000: ours from before, {whole}/16 pages whole"));
        screen.say(format!("against all 16: {} bits differ, {moving} unstable", wrong_bits(&found, &patched.repeat(SECTOR / PAGE))));
        screen.say("SHUTTER: erase it   M: leave it".into());
        if screen.wait(&[Key::Shutter, Key::M]) == Key::M {
            return Ok("left as it was, nothing written".into());
        }
        erase(screen)?;
        (0, 0)
    } else {
        return Err("sector 1ff000 holds something else, nothing written".into());
    };
    let after = rest(screen)?.0;
    screen.say(format!("rest CRC after: {after:08x}"));
    if after != all {
        return Err("THE REST OF THE FLASH CHANGED".into());
    }
    if wrong + unstable != 0 {
        return Err(format!("wrong bits {wrong}, unstable {unstable} (sector erased)"));
    }
    Ok("PASS: sector blank again, rest unchanged".into())
}

#[unsafe(no_mangle)]
pub extern "C" fn main() -> i32 {
    let mut board = Board::init();
    let mut palette = Palette::black();
    palette.set(1, Rgb::new(232, 236, 242));
    board.display.set_palette(&palette);
    let mut screen = Screen { board, lines: Vec::new() };
    let verdict = match run(&mut screen) {
        Ok(verdict) => verdict,
        Err(why) => format!("FAIL: {why}"),
    };
    screen.end(verdict)
}
