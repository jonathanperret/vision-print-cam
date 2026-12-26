//! apx's src/stock_tables.rs: the ID 39 sensor's profile and the scaler's filter, cut out of this camera's flash dump. The file is in Git; every
//! build of a program that uses the sensors compares it with the dump. Everything is checked on the way, and the first surprise stops it.
use crate::{Result, paths};

/// The sensor resources (the constant loaded at stock 0x020491d0), and the filter.
const RESOURCE: usize = 0x7ec54;
const FILTER: usize = 0x7e704;
/// The words of the config block that are kept.
const NAMES: [&str; 12] = ["TYPE", "MCLK_HZ", "CFG8", "CFG12", "CFG16", "CFG20", "WIDTH", "HEIGHT", "CFG32", "CFG36", "CFG40", "SUPPLY0_CODE"];

fn generate(flash: &[u8]) -> Result<String> {
    let need = |condition: bool, text: &str| if condition { Ok(()) } else { Err(format!("sensor tables: {text}")) };
    need(flash.len() == 0x20_0000, "the dump is not 2 MiB")?;
    let word = |at: usize| u32::from_le_bytes([flash[at], flash[at + 1], flash[at + 2], flash[at + 3]]);
    need([0, 4, 8].map(|n| word(RESOURCE + n)) == [0x40, 288, 72], "resource header is not 40/288/72")?;
    let record = |n: usize| RESOURCE + 0x40 + 72 * n;
    let known = [[0x3a, 0xdc, 0xdd, 1, 1, 0xfc], [0x35, 0x78, 0x79, 1, 1, 0xf1], [0x20, 0xdc, 0xdd, 1, 1, 0xfc], [0x39, 0x42, 0x43, 1, 1, 0x01]];
    for (n, wanted) in known.iter().enumerate() {
        let at = record(n) + 64;
        let found = [flash[at], flash[at + 1], flash[at + 2], flash[at + 3], flash[at + 4], flash[at + 6]];
        need(found == *wanted && flash[at + 7] == 0, "the four sensor records are not the ones sensor.rs probes")?;
    }
    let [config, config_size, table, table_size] = [0, 4, 8, 12].map(|n| word(record(3) + n) as usize);
    need((RESOURCE + config, config_size) == (0x7eed4, 96), "config block is not at 0x7eed4 / 96 bytes")?;
    need((RESOURCE + table, table_size) == (0x7f6bc, 700), "register table is not at 0x7f6bc / 700 bytes")?;
    // The stock loop 0x02049478..0x020494bc stops at ff ff.
    let pairs: Vec<&[u8]> = flash[RESOURCE + table..][..table_size].chunks_exact(2).take_while(|p| *p != [0xff, 0xff]).collect();
    need(pairs.len() == 349, "the register table has not 349 pairs")?;
    need(pairs[86] == [0xcb, 0x30] && pairs[87] == [0xcc, 0x30], "entries 86, 87 are not cb 30, cc 30")?;
    // The stock orientation callback 0x020496f4 writes register 31 right after the table, so its last page select must be page 0.
    need(pairs[348] == [0xfd, 0], "the table does not end with fd 00")?;
    // Type, MCLK, optional fields of b000/8854, size, b000 bits 9:8, 2 and 1, the code of supply output 0 (8868), orientation callback.
    let words: Vec<u32> = (0..24).map(|n| word(RESOURCE + config + 4 * n)).collect();
    need(words[..12] == [3, 24_000_000, 0, 0, 0, 0, 640, 480, 2, 1, 1, 0x0e] && words[21] == 0x0204_96f4, "the config block has other values")?;
    let filter: Vec<u32> = (0..24).map(|n| word(FILTER + 4 * n)).collect();
    need([0x7e764, 0x7e7c4].iter().all(|copy| (0..24).all(|n| word(copy + 4 * n) == filter[n])), "the filter's copies differ")?;

    let mut out = String::from(
        "//! Made by `vpc tables --write` from dumps/stock-flash.bin. Do not edit.\n\
         //! ID 39 profile: record at flash 0x7ed6c, config 0x7eed4 (96 bytes), register table 0x7f6bc (349 pairs + ff ff); scaler filter at 0x7e704.\n",
    );
    for (name, value) in NAMES.iter().zip(&words) {
        out += &format!("pub const STK39_{name}: u32 = {value};\n");
    }
    out += &format!("pub const STK39_PAIRS: u32 = {0};\npub static STK39_TABLE: [[u8; 2]; {0}] = [\n", pairs.len());
    for line in pairs.chunks(8) {
        out += &format!("    {}\n", line.iter().map(|p| format!("[0x{:02x}, 0x{:02x}],", p[0], p[1])).collect::<Vec<_>>().join(" "));
    }
    out += "];\npub static STK_SCALER_FILTER: [u32; 24] = [\n";
    for line in filter.chunks(6) {
        out += &format!("    {}\n", line.iter().map(|w| format!("0x{w:08x},")).collect::<Vec<_>>().join(" "));
    }
    Ok(out + "];\n")
}

pub fn tables(write: bool) -> Result {
    let path = paths::sdk().join("apx/src/stock_tables.rs");
    let made = generate(&paths::read(&paths::root().join("dumps/stock-flash.bin"))?)?;
    if write {
        return paths::write(&path, made.as_bytes());
    }
    let kept = String::from_utf8_lossy(&paths::read(&path)?).into_owned();
    let code = |text: &str| text.lines().filter(|l| !l.starts_with("//")).map(str::to_owned).collect::<Vec<_>>();
    if code(&kept) == code(&made) { Ok(()) } else { Err(format!("{} is not what the dump gives", paths::shown(&path))) }
}
