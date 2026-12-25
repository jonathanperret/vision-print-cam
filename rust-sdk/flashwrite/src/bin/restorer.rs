//! Puts the stock flash back, all but the settings and the album (from 0x1f8000), which stay as they are. **This program writes the flash.**
//! It writes nothing before SHUTTER is pressed on the camera, after the screen has said what will be written.
//!
//! The order: the word `BLDR` of the header is zeroed first; then every sector that differs from stock; sector 0 last, `BLDR` at its very end.
//! In between, the camera has no header: if it starts again it waits in the ROM's USB loader. So once the first step is made this program
//! does not give up and does not restart: it keeps trying, and takes a sector's bytes over USB (tools/flash_send.py).
#![no_std]
#![no_main]

extern crate alloc;

use alloc::{format, string::String, vec, vec::Vec};
use apx::{Key, println};
use vpc_flashwrite::{PAGE, SECTOR, SETTINGS, Screen, before, crc, inflate, read, sector, since, spi};

/// The stock flash below the settings, deflated (build.rs).
static STOCK: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/stock.deflate"));
const MAGIC_AT: u32 = 4;
/// The checksum of the dump's 0 to 0x1f7fff.
const STOCK_CRC: u32 = 0x64fc_98f5;
/// Everything this program can change.
const ALLOWED: spi::Allowed = spi::Allowed { sectors: &[0..SETTINGS as u32], words: &[] };

/// Where a computer may leave a sector's bytes while this program keeps trying: "SEND", the sector's address, the checksum, then the bytes.
#[repr(C, align(4))]
struct Mailbox {
    magic: u32,
    address: u32,
    crc: u32,
    data: [u8; SECTOR],
}
static mut MAILBOX: Mailbox = Mailbox { magic: 0, address: 0, crc: 0, data: [0; SECTOR] };

/// A sector a computer sent, put in the image to be written if its checksum is right.
fn take(screen: &mut Screen, stock: &mut [u8]) {
    let mailbox = &raw mut MAILBOX;
    // SAFETY: written by the debug link from apx::service only, never while this runs.
    unsafe {
        if (&raw const (*mailbox).magic).read_volatile() != u32::from_le_bytes(*b"SEND") {
            return;
        }
        let address = (&raw const (*mailbox).address).read_volatile() as usize;
        let data = (&raw const (*mailbox).data).read_volatile();
        let sum = (&raw const (*mailbox).crc).read_volatile();
        (&raw mut (*mailbox).magic).write_volatile(0);
        if address % SECTOR == 0 && address < SETTINGS && crc(0, &data) == sum {
            stock[address..address + SECTOR].copy_from_slice(&data);
            screen.say(format!("sector {address:06x} received over USB"));
        } else {
            screen.say("what was sent is refused");
        }
    }
}

/// Sector 0: erased, written but for `BLDR`, then `BLDR`.
fn header(screen: &mut Screen, stock: &[u8]) -> Result<(), String> {
    let mut bare = Vec::from(&stock[..SECTOR]);
    bare[4..8].fill(0xff);
    sector(screen, &ALLOWED, 0, &bare)?;
    spi::change(&ALLOWED, spi::Change::Program(MAGIC_AT, &stock[4..8])).map_err(|e| format!("BLDR: {e:?}"))?;
    let mut got = vec![0; SECTOR];
    read(0, &mut got)?;
    if got != stock[..SECTOR] {
        return Err("sector 0 reads back wrong".into());
    }
    Ok(())
}

/// The sectors below the settings that are not the stock ones.
fn differing(screen: &mut Screen, stock: &[u8]) -> Result<Vec<usize>, String> {
    let mut here = vec![0; SECTOR];
    let mut found = Vec::new();
    for at in (0..SETTINGS).step_by(SECTOR) {
        read(at, &mut here)?;
        if here != stock[at..at + SECTOR] {
            found.push(at);
        }
        screen.serve();
    }
    Ok(found)
}

/// One pass over what differs. The header's word is zeroed before anything else is touched.
fn pass(screen: &mut Screen, stock: &[u8]) -> Result<(), String> {
    let mut got = vec![0; SECTOR];
    read(0, &mut got)?;
    let mut others = differing(screen, stock)?;
    others.retain(|&at| at != 0);
    if others.is_empty() && got == stock[..SECTOR] {
        return Ok(());
    }
    if got[4..8] != [0; 4] {
        spi::change(&ALLOWED, spi::Change::Program(MAGIC_AT, &[0; 4])).map_err(|e| format!("zeroing BLDR: {e:?}"))?;
        read(0, &mut got)?;
        if got[4..8] == stock[4..8] {
            return Err("BLDR cannot be zeroed".into());
        }
    }
    screen.say("");
    for (n, &at) in others.iter().enumerate() {
        screen.progress(format!("sector {at:06x}  {}/{}", n + 1, others.len()));
        sector(screen, &ALLOWED, at, &stock[at..at + SECTOR])?;
    }
    screen.say("sector 000000 and BLDR...");
    header(screen, stock)
}

fn run(screen: &mut Screen) -> Result<(), (String, &'static str)> {
    const UNTOUCHED: &str = "Nothing was written. Power may be cut.";
    let early = |why: String| (why, UNTOUCHED);
    screen.say(format!("RESTORE THE STOCK FLASH ({})", apx::BUILD_ID));
    let mut stock = vec![0; SETTINGS];
    let mut at = 0;
    inflate::Input::new(|| {
        at += 1;
        STOCK.get(at - 1).copied()
    })
    .inflate(&mut stock)
    .ok_or_else(|| early("the stock copy in this program is damaged".into()))?;
    if crc(0, &stock) != STOCK_CRC {
        return Err(early("the stock copy in this program is damaged".into()));
    }
    before(screen).map_err(early)?;
    screen.say("comparing the flash with stock, twice...");
    let differ = differing(screen, &stock).map_err(early)?;
    if differ != differing(screen, &stock).map_err(early)? {
        return Err(early("two readings of the flash differ".into()));
    }
    if differ.is_empty() {
        screen.say("The flash is the stock one already.");
        return Ok(());
    }
    screen.clear();
    screen.say(format!("{} sectors differ from stock and get it back,", differ.len()));
    screen.say(format!("from {:06x} to {:06x}. Settings, album: kept.", differ[0], differ[differ.len() - 1] + SECTOR - 1));
    screen.say("From the first step on, until DONE, the camera");
    screen.say("has no header: started again it only waits for a");
    screen.say("computer in the ROM's USB loader. Keep the cable in.");
    screen.say("SHUTTER: restore   BACK: leave");
    if screen.wait(&[Key::Shutter, Key::Back], true) == Key::Back {
        return Err(("left".into(), UNTOUCHED));
    }
    jt5295::usb::debug::hold(true);
    screen.clear();
    screen.say("WRITING. Do not switch off, do not touch POWER.");
    let started = jt5295::time::ticks();
    println!("FW mailbox {:08x} {}", &raw const MAILBOX as u32, PAGE);
    let mut passes = 0;
    loop {
        match pass(screen, &stock) {
            Ok(()) => break,
            Err(why) => {
                passes += 1;
                // untouched after a first pass: the header is whole and the camera starts as before
                let mut got = [0; 4];
                if passes == 1 && read(MAGIC_AT as usize, &mut got).is_ok() && got == stock[4..8] && why.contains("BLDR cannot") {
                    return Err((why, UNTOUCHED));
                }
                if passes < 4 || passes % 50 == 0 {
                    screen.say(format!("pass {passes}: {why}"));
                    screen.say("HEADER OUT: DO NOT SWITCH OFF. Trying again.");
                    // a computer may now send us to the loader: without a header the camera stays there
                    jt5295::usb::debug::hold(false);
                }
                let start = jt5295::time::ticks();
                while jt5295::time::ticks().wrapping_sub(start) < jt5295::time::ms(500) {
                    screen.serve();
                }
                take(screen, &mut stock);
            }
        }
    }
    screen.say(format!("written in {}", since(started)));
    Ok(())
}

#[unsafe(no_mangle)]
pub extern "C" fn main() -> i32 {
    let mut screen = Screen::new();
    match run(&mut screen) {
        Ok(()) => screen.end(&["DONE: the flash is stock again, read back.", "Power may be cut."], true),
        Err((why, state)) => screen.end(&[&format!("STOPPED: {why}"), state], true),
    }
}
