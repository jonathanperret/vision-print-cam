//! Puts a program's file (NAME.elf, made by `vpc`; format: tools/vpc/src/program.rs) into RAM, as tools/ramlaunch.py does on the camera.
use crate::{Emu, Host, elf};
use alloc::format;
use alloc::string::String;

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

/// The same for the on-chip RAM, for a start from the flash: what is in it at power-on is not known.
pub fn fill_sram_noise<H: Host>(emu: &mut Emu<H>) {
    let mut x: u32 = 0x9e37_79b9;
    if let Some(ram) = emu.mem_mut(0, crate::SRAM_END) {
        for word in ram.chunks_exact_mut(4) {
            x ^= x << 13;
            x ^= x >> 17;
            x ^= x << 5;
            word.copy_from_slice(&x.to_le_bytes());
        }
    }
}

/// Which rule of the format a file refused as damaged breaks: the checks of `elf::Header::read`, in its order, with their names.
fn broken_rule(sector: &[u32; 128], size: u32) -> &'static str {
    let word = |n: u32| sector[(n & 127) as usize];
    let (count, entry) = (word(11) & 0xffff, word(6));
    let (mut free, mut data, mut entered) = (elf::RAM, 4 * (13 + 8 * count) + 68, false);
    for n in 1..count {
        let at = |field: u32| word(13 + 8 * n + field);
        let (from, address, bytes, memory) = (at(1), at(2), at(4), at(5));
        if at(0) != 1 {
            return "refused: a program header after the note's is not a PT_LOAD";
        }
        if at(3) != address {
            return "refused: a piece's p_paddr is not its p_vaddr";
        }
        if address < elf::RAM || address >= elf::RAM_END || memory > elf::RAM_END - address {
            return "refused: a piece lies outside the PSRAM, 0x02000000 to 0x023fffff (a file linked for on-chip RAM is not a program file)";
        }
        if address < free {
            return "refused: the pieces overlap, or are not by rising address";
        }
        if memory == 0 || bytes > memory {
            return "refused: a piece has no memory, or more bytes in the file than memory";
        }
        if from < data {
            return "refused: a piece's place in the file is before the end of the headers or of the piece before it";
        }
        if from > size || bytes > size - from {
            return "refused: a piece goes on after the end of the file";
        }
        if (from ^ address) & 511 != 0 {
            return "refused: a piece's place in the file and its address are not equal modulo 512";
        }
        (free, data) = (address + memory, from + bytes);
        entered |= entry >= address && entry - address < bytes;
    }
    if entry & 3 != 0 {
        return "refused: the entry address is not a multiple of 4";
    }
    if !entered {
        return "refused: the entry address is not in the part of a piece that comes from the file";
    }
    "damaged: impossible headers"
}

/// Load the program and return its entry point (then `Emu::enter`). Each piece is reported through `note`.
pub fn load<H: Host>(emu: &mut Emu<H>, file: &[u8], note: &mut dyn FnMut(String)) -> Result<u32, &'static str> {
    let mut sector = [0u32; 128];
    for (word, bytes) in sector.iter_mut().zip(file.chunks_exact(4)) {
        *word = u32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]);
    }
    let mut header = elf::Header::EMPTY;
    let size = file.len() as u32;
    header.read(&sector, size).map_err(|why| match why {
        elf::Refusal::NotElf => "not an ELF file for the camera",
        elf::Refusal::NoNote => "an ELF file, but not made by `vpc`: no note",
        elf::Refusal::OtherBoard => "made for another camera",
        elf::Refusal::Damaged => broken_rule(&sector, size),
    })?;
    let contents = |p: &elf::Piece| &file[p.from as usize..p.to as usize];
    let crc = header.pieces.iter().flat_map(contents).fold(header.running, |crc, &b| elf::crc_byte(crc ^ b as u32) );
    if !crc != header.crc {
        return Err("damaged: wrong checksum");
    }
    for piece in header.pieces.iter().filter(|p| p.end != 0) {
        let (bytes, memory) = (piece.to - piece.from, piece.end - piece.address);
        let mut whole = contents(piece).to_vec(); // the cleared part is sent too, as tools/ramlaunch.py does
        whole.resize(memory as usize, 0);
        if !emu.upload(piece.address, &whole) {
            return Err("a piece is outside the memory");
        }
        note(format!("  0x{:08x} {} bytes, {} cleared", piece.address, bytes, memory - bytes));
    }
    stock_leaves(emu);
    Ok(header.entry)
}

/// What ran before a launch leaves outside the RAM a program loads: the BootROM its copies of the factory words at on-chip 0x4fa4, the
/// stock firmware the battery calibration word of its
/// boot code (804, from the factory word 0x43 of the one camera that was read; the same word the port at 0x9940 gives a start from the flash) and a clock
/// that has been set (**invented** date, 2026-12-24 12:00). For every start in RAM, a program's file or `--ram` with `--entry`.
pub fn stock_leaves<H: Host>(emu: &mut Emu<H>) {
    if let Some(word) = emu.mem_mut(0x1fec, 4) {
        word.copy_from_slice(&(737 + (crate::soc::FACTORY_WORDS[1] & 127)).to_le_bytes());
    }
    // the BootROM's copies of the factory words, the first XORed with its constant: they were read on the camera by a program started so
    let [first, second, third] = crate::soc::FACTORY_WORDS;
    for (n, word) in [first ^ 0x5e06_51f1, second, third].into_iter().enumerate() {
        if let Some(copy) = emu.mem_mut(0x4fa4 + 4 * n as u32, 4) {
            copy.copy_from_slice(&word.to_le_bytes());
        }
    }
    // and the port they come from locked (FACT_CON): read on the camera so
    emu.sprv[0x9944] = 0x308;
    emu.set_clock(851_428_800);
}
