//! Reads a program's file, NAME.elf (format: tools/program_file.py), with the launcher's own reader of it.
use elf::{Header, Refusal, crc_byte};
use std::path::Path;

#[path = "../../../rust-sdk/launcher/kernel/src/elf.rs"]
#[allow(dead_code)]
mod elf;

pub const BOARD: &str = "vision-211646";
pub const RAM_BASE: u32 = elf::RAM;
pub const RAM_END: u32 = elf::RAM_END;

pub struct Program {
    pub build: String,
    pub entry: u32,
    /// Address and contents, the zeros to clear included.
    pub pieces: Vec<(u32, Vec<u8>)>,
}

pub fn parse(file: &[u8]) -> Result<Program, String> {
    let mut sector = [0u32; 128];
    for (word, bytes) in sector.iter_mut().zip(file.chunks_exact(4)) {
        *word = u32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]);
    }
    let size = u32::try_from(file.len()).map_err(|_| "too large")?;
    let mut header = Header::EMPTY;
    header.read(&sector, size).map_err(|why| match why {
        Refusal::NotElf => "not an ELF file for the camera".to_string(),
        Refusal::NoNote => "an ELF file, but not made by our tools: no note, or of another version".into(),
        Refusal::OtherBoard => format!("made for another board, not {BOARD}"),
        Refusal::Damaged => "damaged: a piece or the entry point has an impossible place".into(),
    })?;
    let mut running = header.running;
    let mut pieces = Vec::new();
    for piece in header.pieces.iter().filter(|p| p.end != 0) {
        let mut contents = file[piece.from as usize..piece.to as usize].to_vec();
        running = contents.iter().fold(running, |crc, &b| crc_byte(crc ^ b as u32));
        contents.resize((piece.end - piece.address) as usize, 0);
        pieces.push((piece.address, contents));
    }
    if !running != header.crc {
        return Err("damaged: wrong checksum".into());
    }
    // the build ID: 24 bytes before the checksum, which ends the note
    let note = 52 + 32 * (1 + pieces.len());
    let build = String::from_utf8_lossy(&file[note + 40..note + 64]).trim_end_matches('\0').to_string();
    Ok(Program { build, entry: header.entry, pieces })
}

pub fn load(path: &Path) -> Result<Program, String> {
    std::fs::read(path).map_err(|e| e.to_string()).and_then(|file| parse(&file)).map_err(|why| format!("{}: {why}", path.display()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_real_program_and_what_is_refused() {
        let file = std::fs::read(concat!(env!("CARGO_MANIFEST_DIR"), "/../../rust-sdk/demo/build/demo.elf")).unwrap();
        let program = parse(&file).unwrap();
        assert!(!program.pieces.is_empty() && program.entry >= RAM_BASE);
        assert!(!program.build.is_empty() && program.build.is_ascii());
        let refused = |change: &dyn Fn(&mut Vec<u8>)| {
            let mut file = file.clone();
            change(&mut file);
            parse(&file).err().unwrap()
        };
        let board = file.windows(6).position(|w| w == b"vision").unwrap();
        assert!(refused(&|f| f[board] = b'V').contains("another board"));
        assert!(refused(&|f| *f.last_mut().unwrap() ^= 1).contains("checksum"));
        assert!(refused(&|f| f.truncate(f.len() - 1)).contains("damaged"));
        assert!(refused(&|f| f[0] = 0).contains("not an ELF"));
        assert!(refused(&|f| f.truncate(100)).contains("no note"));
    }
}
