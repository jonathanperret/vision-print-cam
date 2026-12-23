//! RAM launch of a build from its manifest, the DOOM data file beside it (port of `load_doom` in the retired C emulator's emu/src/main.c): the
//! manifest's reservation windows zeroed, its segments, the WAD at 0x02000000 with its footer at 0x0217fff0.
//! The manifest is scanned for just the fields the launcher uses, the same way the C emulator does.
use crate::{Emu, Host, DDR_BASE};
use alloc::format;
use alloc::string::{String, ToString};
use alloc::vec::Vec;

pub const BOARD: &str = "vision-211646";
pub const WAD_FOOTER: u32 = 0x0217_fff0;
pub const WAD_MAX: usize = 0x18_0000 - 16;

pub struct Segment {
    pub address: u32,
    pub bytes: u32,
    pub file: String,
}
pub struct Manifest {
    pub entry: u32,
    pub reservations: Vec<(u32, u32)>,
    pub segments: Vec<Segment>,
}

/// The text just after `"key" :`.
fn jfind<'a>(s: &'a str, key: &str) -> Option<&'a str> {
    let pattern = format!("\"{}\"", key);
    let rest = s[s.find(&pattern)? + pattern.len()..].trim_start();
    rest.strip_prefix(':')
}
/// A decimal number at the start of the text (after white space), and what follows it.
fn jnum(s: &str) -> Option<(i64, &str)> {
    let s = s.trim_start();
    let end = s.char_indices().find(|&(i, ch)| !(ch.is_ascii_digit() || (i == 0 && ch == '-'))).map_or(s.len(), |(i, _)| i);
    Some((s[..end].parse().ok()?, &s[end..]))
}

impl Manifest {
    pub fn parse(js: &str) -> Result<Manifest, String> {
        let board = jfind(js, "board").map(str::trim_start).unwrap_or("");
        if !board.starts_with(&format!("\"{}\"", BOARD)) {
            return Err(format!("the manifest is not for board {}", BOARD));
        }
        let mut reservations = Vec::new();
        let mut p = jfind(js, "reservations").ok_or("no reservations in the manifest")?;
        p = &p[p.find('[').ok_or("bad reservations")? + 1..];
        loop {
            let next = p.find(|ch| ch == '[' || ch == ']').ok_or("bad reservations")?;
            if p.as_bytes()[next] != b'[' {
                break;
            }
            let (address, rest) = jnum(&p[next + 1..]).ok_or("bad reservation")?;
            let (length, rest) = jnum(&rest[rest.find(',').ok_or("bad reservation")? + 1..]).ok_or("bad reservation")?;
            reservations.push((address as u32, length as u32));
            p = &rest[rest.find(']').ok_or("bad reservation")? + 1..];
        }
        let mut segments = Vec::new();
        let mut p = jfind(js, "segments").ok_or("no segments in the manifest")?;
        loop {
            let (open, end) = (p.find('{'), p.find(']'));
            let open = match (open, end) {
                (Some(open), Some(end)) if end < open => break,
                (Some(open), _) => open,
                (None, _) => break,
            };
            let close = open + p[open..].find('}').ok_or("bad segment")?;
            let object = &p[open..close];
            let number = |key: &str| jfind(object, key).and_then(jnum).map(|(v, _)| v);
            let address = number("address").ok_or("segment without an address")?;
            let bytes = number("bytes").ok_or("segment without a size")?;
            let file = jfind(object, "file").and_then(|f| f.trim_start().strip_prefix('"')).and_then(|f| f.split('"').next()).unwrap_or("");
            segments.push(Segment { address: address as u32, bytes: bytes as u32, file: file.to_string() });
            p = &p[close + 1..];
        }
        let entry = jfind(js, "entry").and_then(jnum).map(|(v, _)| v).unwrap_or(-1);
        if entry < 0 || entry % 4 != 0 {
            return Err("bad entry point".to_string());
        }
        Ok(Manifest { entry: entry as u32, reservations, segments })
    }
}

/// Fill the DDR RAM with the C emulator's pseudo-random words (on the camera it holds old data).
pub fn fill_noise<H: Host>(emu: &mut Emu<H>) {
    let mut x: u32 = 0x2545_f491;
    for word in emu.ddr_mut().chunks_exact_mut(4) {
        x ^= x << 13;
        x ^= x >> 17;
        x ^= x << 5;
        word.copy_from_slice(&x.to_le_bytes());
    }
}

fn put<H: Host>(emu: &mut Emu<H>, address: u32, data: Option<&[u8]>, length: usize, what: &str) -> Result<(), String> {
    let p = emu.mem_mut(address, length as u32).ok_or_else(|| format!("{} at {:08x} + {} is outside memory", what, address, length))?;
    match data {
        Some(d) => p.copy_from_slice(d),
        None => p.fill(0),
    }
    Ok(())
}

/// Load the image and the WAD into RAM and set the registers for entry. `file` returns a segment file's contents
/// by its name in the manifest. Each step is reported through `note` (the C emulator prints the same lines).
pub fn load_doom<H: Host>(
    emu: &mut Emu<H>,
    manifest: &str,
    file: &mut dyn FnMut(&str) -> Option<Vec<u8>>,
    wad: Option<&[u8]>,
    ram_zero: bool,
    note: &mut dyn FnMut(String),
) -> Result<u32, String> {
    let m = Manifest::parse(manifest)?;
    if !ram_zero {
        fill_noise(emu);
    }
    for &(address, length) in &m.reservations {
        put(emu, address, None, length as usize, "reservation")?;
        note(format!("  clear window 0x{:08x} + {}", address, length));
    }
    for s in &m.segments {
        let data = file(&s.file).ok_or_else(|| format!("cannot open {}", s.file))?;
        if data.len() != s.bytes as usize {
            return Err(format!("segment {}: {} bytes, the manifest says {}", s.file, data.len(), s.bytes));
        }
        put(emu, s.address, Some(&data), data.len(), "segment")?;
        note(format!("  segment 0x{:08x} {} {} bytes", s.address, s.file, data.len()));
    }
    put(emu, WAD_FOOTER, None, 16, "WAD footer")?;
    if let Some(wad) = wad {
        if wad.len() < 12 || &wad[..4] != b"IWAD" || wad.len() > WAD_MAX {
            return Err("the WAD is not an IWAD or does not fit the WAD buffer".to_string());
        }
        put(emu, DDR_BASE, Some(wad), wad.len(), "WAD")?;
        let size = wad.len() as u32;
        let mut footer = [0u8; 16];
        footer[0..4].copy_from_slice(&0x4441_5744u32.to_le_bytes());
        footer[4..8].copy_from_slice(&size.to_le_bytes());
        footer[8..12].copy_from_slice(&(!size).to_le_bytes());
        put(emu, WAD_FOOTER, Some(&footer), 16, "WAD footer")?;
        note(format!("  WAD {} bytes at 0x02000000, footer at 0x0217fff0", wad.len()));
    }
    emu.enter(m.entry, DDR_BASE);
    Ok(m.entry)
}
