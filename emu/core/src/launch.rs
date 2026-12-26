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

/// Load the program and return its entry point (then `Emu::enter`). Each piece is reported through `note`.
pub fn load<H: Host>(emu: &mut Emu<H>, file: &[u8], note: &mut dyn FnMut(String)) -> Result<u32, &'static str> {
    let mut sector = [0u32; 128];
    for (word, bytes) in sector.iter_mut().zip(file.chunks_exact(4)) {
        *word = u32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]);
    }
    let mut header = elf::Header::EMPTY;
    header.read(&sector, file.len() as u32).map_err(|why| match why {
        elf::Refusal::NotElf => "not an ELF file for the camera",
        elf::Refusal::NoNote => "an ELF file, but not made by `vpc`: no note",
        elf::Refusal::OtherBoard => "made for another camera",
        elf::Refusal::Damaged => "damaged: impossible headers",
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

/// What the stock firmware, which ran before a launch, leaves outside the RAM a program loads: the battery calibration word of its
/// boot code (800 is what it writes when the chip's factory word is 0; one camera gave 804: **invented** that this one gives 800) and a clock
/// that has been set (**invented** date, 2026-12-24 12:00). For every start in RAM, a program's file or `--ram` with `--entry`.
pub fn stock_leaves<H: Host>(emu: &mut Emu<H>) {
    if let Some(word) = emu.mem_mut(0x1fec, 4) {
        word.copy_from_slice(&800u32.to_le_bytes());
    }
    emu.set_clock(851_428_800);
}
