//! Loads a program's .APX file (made by its `make`, format: appotech-sdk/tools/pack_app.py) into RAM, as tools/ramlaunch.py
//! does on the camera: each RAM range the file lists is zeroed, then gets the file's segments.
use crate::{Emu, Host};
use alloc::format;
use alloc::string::{String, ToString};

pub const BOARD: &str = "vision-211646";
/// The RAM a program may claim, as in the card launcher.
const CLAIM_START: u32 = 0x0208_0000;
const CLAIM_END: u32 = 0x0240_0000;
const HEADER: usize = 96;

fn crc32(parts: &[&[u8]]) -> u32 {
    let mut crc = !0u32;
    for &byte in parts.iter().copied().flatten() {
        crc ^= byte as u32;
        for _ in 0..8 {
            crc = (crc >> 1) ^ (0xedb8_8320 & (crc & 1).wrapping_neg());
        }
    }
    !crc
}

/// Fill the DDR RAM with pseudo-random words (on the camera it holds old data).
pub fn fill_noise<H: Host>(emu: &mut Emu<H>) {
    let mut x: u32 = 0x2545_f491;
    for word in emu.ddr_mut().chunks_exact_mut(4) {
        x ^= x << 13;
        x ^= x >> 17;
        x ^= x << 5;
        word.copy_from_slice(&x.to_le_bytes());
    }
}

/// Load the program and return its entry point (then `Emu::enter`). Each step is reported through `note`.
pub fn load<H: Host>(emu: &mut Emu<H>, apx: &[u8], note: &mut dyn FnMut(String)) -> Result<u32, String> {
    if apx.len() < HEADER || &apx[..4] != b"APXA" {
        return Err("not an .APX file".to_string());
    }
    let word = |at: usize| u32::from_le_bytes([apx[at], apx[at + 1], apx[at + 2], apx[at + 3]]);
    let (version, header_bytes, entry, windows, segments) = (word(4), word(8) as usize, word(12), word(16) as usize, word(20) as usize);
    if version != 1 || !(1..=8).contains(&windows) || !(1..=16).contains(&segments) || header_bytes != HEADER + 8 * windows + 20 * segments || apx.len() < header_bytes {
        return Err("unsupported or damaged .APX file".to_string());
    }
    if crc32(&[&apx[..84], &[0; 4], &apx[88..header_bytes]]) != word(84) {
        return Err("damaged .APX file: header checksum".to_string());
    }
    let board = &apx[24..56];
    if &board[..BOARD.len()] != BOARD.as_bytes() || board[BOARD.len()] != 0 {
        return Err(format!("the program is not for board {}", BOARD));
    }
    let mut last = CLAIM_START;
    for i in 0..windows {
        let (address, length) = (word(HEADER + 8 * i), word(HEADER + 8 * i + 4));
        if address < last || address > CLAIM_END || length > CLAIM_END - address {
            return Err("the RAM ranges overlap or are outside the memory a program may use".to_string());
        }
        last = address + length;
        emu.mem_mut(address, length).ok_or("RAM range outside memory")?.fill(0);
        note(format!("  range 0x{:08x} + {}", address, length));
    }
    let mut started = false;
    for i in 0..segments {
        let at = HEADER + 8 * windows + 20 * i;
        let (address, bytes, memory, checksum, offset) = (word(at), word(at + 4), word(at + 8), word(at + 12), word(at + 16) as usize);
        let data = offset.checked_add(bytes as usize).and_then(|end| apx.get(offset..end));
        let Some(data) = data.filter(|d| crc32(&[d]) == checksum && bytes <= memory) else {
            return Err(format!("damaged .APX file: segment at 0x{:08x}", address));
        };
        let inside = (0..windows).any(|w| {
            let (base, length) = (word(HEADER + 8 * w), word(HEADER + 8 * w + 4));
            address >= base && memory <= length && address - base <= length - memory
        });
        if !inside {
            return Err("a segment is outside the RAM ranges of the program".to_string());
        }
        emu.mem_mut(address, bytes).ok_or("segment outside memory")?.copy_from_slice(data);
        started |= entry >= address && entry - address < bytes;
        note(format!("  segment 0x{:08x} {} bytes", address, bytes));
    }
    if entry % 4 != 0 || !started {
        return Err("entry point outside the program".to_string());
    }
    Ok(entry)
}
