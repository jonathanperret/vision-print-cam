//! Writes the settings and the keys' calibration to the flash ([`jt5295::saved`]). **The one place where a program in daily use writes the flash**: two sectors
//! that the stock firmware left blank, nothing else ([`ONLY`], which `spi::change` checks), and only in a camera that our starter starts: in any other the
//! stock firmware may keep photos there.
use apx::println;
use jt5295::{flash::Flash, saved::{MARK, PLACE, PLACES, Record, SECTOR, SIZE}};

#[allow(dead_code)]
#[path = "../../flashwrite/src/spi.rs"]
mod spi;

const ONLY: spi::Allowed = spi::Allowed { sectors: &[PLACE], words: &[], blank: &[] };
/// The first instruction of the stock application, and what it is in a camera with our starter (tools/flash_image.py, layouts 2 and 3).
const JUMP_AT: u32 = 0x2618;
const JUMP: [u8; 4] = [0x00, 0x40, 0x00, 0x00];
const PLACES_A_SECTOR: u32 = SECTOR / SIZE as u32;

/// Whether the settings may go to this flash.
pub fn ours() -> bool {
    let mut jump = [0; 4];
    Flash::open().and_then(|mut f| f.read(JUMP_AT, &mut jump)).is_ok() && jump == JUMP
}

fn read(place: u32) -> Option<[u8; SIZE]> {
    let mut bytes = [0; SIZE];
    let mut flash = Flash::open().ok()?;
    flash.fast(true);
    flash.read(PLACE.start + place * SIZE as u32, &mut bytes).ok()?;
    Some(bytes)
}
fn blank(bytes: &[u8]) -> bool {
    bytes.iter().all(|&b| b == 0xff)
}

/// What is given replaces what is there. Nothing is written if that changes nothing. A record goes after the last one, 4 ms; one in eight into a sector
/// that is erased first, 30 to 60 ms, never the one with the last record. False: not written, what was there still counts.
pub fn write(settings: Option<&str>, keys: Option<&str>) -> bool {
    let last = Record::read();
    let (had_settings, had_keys) = last.as_ref().map_or(("", ""), |r| (r.settings(), r.keys()));
    let (settings, keys) = (settings.unwrap_or(had_settings), keys.unwrap_or(had_keys));
    if last.is_some() && (settings, keys) == (had_settings, had_keys) {
        return true;
    }
    let Some(record) = Record::new(last.as_ref().map_or(1, |r| r.number().wrapping_add(1)), settings, keys) else {
        println!("camera: too much to save");
        return false;
    };
    let from = last.as_ref().map_or(0, |r| r.place + 1);
    for place in (from..from + PLACES).map(|p| p % PLACES) {
        let sector = place / PLACES_A_SECTOR;
        let start = sector * PLACES_A_SECTOR;
        if place == start {
            if last.as_ref().is_some_and(|r| r.place / PLACES_A_SECTOR == sector) {
                return false; // once round, and nothing took
            }
            let held: [Option<[u8; SIZE]>; PLACES_A_SECTOR as usize] = core::array::from_fn(|i| read(start + i as u32));
            if !held.iter().all(|h| h.as_ref().is_some_and(|b| blank(b))) {
                // with a record in the other sector this one is ours; without one it has to look so
                if last.is_none() && !held[0].as_ref().is_some_and(|b| b[..4] == MARK) {
                    println!("camera: the settings' place in the flash holds something else");
                    return false;
                }
                if let Err(e) = spi::change(&ONLY, spi::Change::Erase(PLACE.start + sector * SECTOR)) {
                    println!("camera: flash not erased: {e:?}");
                    return false;
                }
            }
        } else if !read(place).is_some_and(|b| blank(&b)) {
            continue; // cut short by a power-off, or left from another time
        }
        let at = PLACE.start + place * SIZE as u32;
        for (page, bytes) in (at..).step_by(256).zip(record.bytes().chunks(256)) {
            if let Err(e) = spi::change(&ONLY, spi::Change::Program(page, bytes)) {
                println!("camera: flash not written: {e:?}");
                return false;
            }
        }
        if read(place).is_some_and(|b| b == *record.bytes()) {
            println!("camera: saved in the flash, record {}, place {place}", record.number());
            return true;
        }
    }
    false
}
