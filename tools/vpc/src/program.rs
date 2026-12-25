//! The file our programs are kept and started in, NAME.elf: made from what the linker wrote.
//!
//! It is an ordinary ELF file (32 bits, little endian, OpenRISC, ET_EXEC) without symbols or debug information, and:
//!
//! - it begins with the ELF header (52 bytes), the program headers right after it, and right after them one note, the PT_NOTE of the first
//!   program header. All that is in the first 512 bytes;
//! - the other program headers, 1 to 8, are PT_LOAD: the pieces to put in RAM, by rising address and by rising place in the file, without
//!   overlap. p_filesz bytes come from the file, the rest up to p_memsz is cleared. p_paddr is p_vaddr. Nothing else is loaded or cleared: a
//!   program finds anything at all in the rest of the RAM, its stack included;
//! - a piece's place in the file and its address are equal modulo 512, so that whole sectors of a memory card go straight to their place;
//! - e_entry is in the file's part of a piece.
//!
//! The note: name "VPCAM", type 1, and 48 bytes: format version (1), board (16 bytes, zeros after the name), build ID (24, the same), CRC-32.
//! The CRC-32 (zlib's) is of all the bytes before it, that is from the start of the file to the build ID, then of the p_filesz bytes of each
//! piece in order. What is between the pieces is in no checksum, and what starts a program does not read it.
//!
//! A program can have a picture, which the launcher shows in its list: a section named ".thumbnail", 96 x 72 pixels in the screen's own NV21
//! (6912 bytes of luma, then 3456 of chroma, V before U, full range BT.601), 10368 bytes. The table of sections, their names and the picture are
//! between the note and the first piece, all in the first 11264 bytes.
//!
//! Who reads it: the launcher's kernel, the emulator and this tool, all with rust-sdk/launcher/kernel/src/elf.rs. A program may use all of the
//! RAM; what else is running then may refuse it: the launcher if a piece covers its kernel or its stack, the video clip if a piece is outside
//! the frame it is made of.
use crate::{Result, elf::Linked, paths, sha256};
use std::path::Path;

/// Checks the first sector.
#[path = "../../../rust-sdk/launcher/kernel/src/elf.rs"]
mod format;

const BOARD: &[u8] = b"vision-211646";
const SECTOR: usize = 512;
const NOTE: usize = 68;
/// What the launcher reads to find the picture.
const FRONT: usize = 22 * SECTOR;
const PICTURE: (usize, usize) = (96, 72);
const PICTURE_BYTES: usize = PICTURE.0 * PICTURE.1 * 3 / 2;
/// Sections without contents that a program fills before it reads them, or does not mind finding anything in: not cleared for it.
const FREE: [&str; 7] = [".heap", ".stack", ".noinit", ".screen_buffer", ".jpeg_buffer", ".large_buffer", ".display_dma"];
/// What a program has in the place of its build ID until it is linked (APX_BUILD_ID in rust-sdk/.cargo/config.toml).
pub const ID_PLACE: &[u8; 16] = b"@build-id-here-@";

/// Something to put in RAM: its contents, then zeros up to `memory` bytes. `access`: PF_X 1, PF_W 2, PF_R 4.
#[derive(Clone, PartialEq, Debug)]
pub struct Piece {
    pub address: u32,
    pub contents: Vec<u8>,
    pub memory: u32,
    pub access: u32,
}
pub struct Program {
    pub entry: u32,
    pub flags: u32,
    pub pieces: Vec<Piece>,
    pub build_id: String,
    pub picture: Option<Vec<u8>>,
}

fn crc(running: u32, data: &[u8]) -> u32 {
    data.iter().fold(running, |c, &b| format::crc_byte(c ^ b as u32))
}
fn word(file: &[u8], at: usize) -> u32 {
    file.get(at..at + 4).map_or(0, |b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]))
}
fn half(file: &[u8], at: usize) -> usize {
    (word(file, at & !3) >> (at % 4 * 8) & 0xffff) as usize
}

impl Program {
    /// From the linker's file. `free`: more sections that need not be cleared.
    pub fn from_linked(linked: &Linked, free: &[&str]) -> Program {
        let mut pieces: Vec<Piece> = Vec::new();
        let mut sections = linked.loaded();
        sections.sort_by_key(|s| s.loaded_at);
        for s in sections {
            if s.empty && (FREE.contains(&&*s.name) || free.contains(&&*s.name)) {
                continue;
            }
            let access = 4 | (s.write as u32) << 1 | s.code as u32;
            let data = linked.data(s);
            // The same piece as the section before, but for the few bytes of an alignment. Nothing of the file can follow cleared bytes.
            match pieces.last_mut() {
                Some(last) if (s.loaded_at as i64) < last.address as i64 + last.memory as i64 + 64 && (s.empty || last.memory as usize == last.contents.len()) => {
                    if !s.empty {
                        last.contents.resize((s.loaded_at - last.address) as usize, 0);
                        last.contents.extend(data);
                    }
                    last.memory = s.loaded_at + s.size - last.address;
                    last.access |= access;
                }
                _ => pieces.push(Piece { address: s.loaded_at, contents: data.to_vec(), memory: s.size, access }),
            }
        }
        Program { entry: linked.entry, flags: linked.flags, pieces, build_id: String::new(), picture: None }
    }

    /// Names the program after its contents, and puts the name in the places it has for it.
    pub fn sign(&mut self) {
        let mut all = self.entry.to_le_bytes().to_vec();
        for p in &self.pieces {
            all.extend([p.address, p.memory, p.contents.len() as u32].iter().flat_map(|w| w.to_le_bytes()));
            all.extend(&p.contents);
        }
        self.build_id = sha256::hex(&all)[..16].into();
        for p in &mut self.pieces {
            replace(&mut p.contents, self.build_id.as_bytes());
        }
    }

    pub fn file(&self) -> Result<Vec<u8>> {
        let mut pieces: Vec<_> = self.pieces.iter().collect();
        pieces.sort_by_key(|p| p.address);
        if self.build_id.len() > 24 || pieces.len() > 8 {
            return Err(format!("{} pieces (8 at the most), build ID {:?}", pieces.len(), self.build_id));
        }
        let note_at = 52 + 32 * (1 + pieces.len());
        let end = note_at + NOTE;
        let (mut headers, mut body, mut table) = (Vec::new(), Vec::new(), [0, 0, 0, 0]);
        let put = |to: &mut Vec<u8>, words: &[u32]| to.extend(words.iter().flat_map(|w| w.to_le_bytes()));
        put(&mut headers, &[4, note_at as u32, 0, 0, NOTE as u32, NOTE as u32, 4, 4]);
        if let Some(picture) = &self.picture {
            let names = b"\0.thumbnail\0.shstrtab\0\0\0";
            let names_at = (end + 3 * 40) as u32;
            put(&mut body, &[0; 10]);
            put(&mut body, &[1, 1, 0, 0, names_at + names.len() as u32, picture.len() as u32, 0, 0, 4, 0]);
            put(&mut body, &[12, 3, 0, 0, names_at, names.len() as u32, 0, 0, 1, 0]);
            body.extend(names);
            body.extend(picture);
            table = [end as u32, 40, 3, 2];
            if end + body.len() > FRONT {
                return Err("no room for the picture".into());
            }
        }
        for p in &pieces {
            let mut offset = end + body.len();
            offset += (p.address as usize).wrapping_sub(offset) % SECTOR;
            body.resize(offset - end, 0);
            body.extend(&p.contents);
            put(&mut headers, &[1, offset as u32, p.address, p.address, p.contents.len() as u32, p.memory, p.access, SECTOR as u32]);
        }
        let mut file = b"\x7fELF\x01\x01\x01\0\0\0\0\0\0\0\0\0".to_vec();
        let count = 1 + pieces.len() as u32;
        put(&mut file, &[92 << 16 | 2, 1, self.entry, 52, table[0], self.flags, 32 << 16 | 52, table[1] << 16 | count, table[3] << 16 | table[2]]);
        file.extend(headers);
        put(&mut file, &[6, 48, 1]);
        file.extend(b"VPCAM\0\0\0");
        put(&mut file, &[1]);
        for (text, room) in [(BOARD, 16), (self.build_id.as_bytes(), 24)] {
            file.extend(text);
            file.resize(file.len() + room - text.len(), 0);
        }
        let check = !pieces.iter().fold(crc(!0, &file), |c, p| crc(c, &p.contents));
        put(&mut file, &[check]);
        file.extend(body);
        Program::parse(&file).map_err(|why| format!("the program cannot be kept as a file: {why}"))?;
        Ok(file)
    }

    /// Checks a file whole and takes it apart.
    pub fn parse(file: &[u8]) -> Result<Program> {
        let mut sector = [0u32; 128];
        for (n, w) in sector.iter_mut().enumerate() {
            *w = word(file, 4 * n);
        }
        let mut header = format::Header::EMPTY;
        header.read(&sector, file.len() as u32).map_err(|refusal| match refusal {
            format::Refusal::NotElf => "not an ELF file for the camera",
            format::Refusal::NoNote => "an ELF file, but not a program as `vpc build` makes them: no note",
            format::Refusal::OtherBoard => "made for another board",
            format::Refusal::Damaged => "damaged: a piece has an impossible place, or the entry point is outside the program",
        })?;
        let (mut running, mut pieces) = (header.running, Vec::new());
        for (n, p) in header.pieces.iter().take_while(|p| p.end != 0).enumerate() {
            let contents = file[p.from as usize..p.to as usize].to_vec();
            running = crc(running, &contents);
            pieces.push(Piece { address: p.address, contents, memory: p.end - p.address, access: word(file, 52 + 32 * (1 + n) + 24) });
        }
        if !running != header.crc {
            return Err("damaged: wrong checksum".into());
        }
        let id = &file[52 + 32 * (1 + pieces.len()) + 40..][..24];
        let build_id = String::from_utf8_lossy(id).trim_end_matches('\0').into();
        Ok(Program { entry: header.entry, flags: word(file, 36), pieces, build_id, picture: picture(file) })
    }

    pub fn load(path: &Path) -> Result<Program> {
        Program::parse(&paths::read(path)?).map_err(|why| format!("{}: {why}", path.display()))
    }
}

fn replace(data: &mut [u8], id: &[u8]) {
    let mut at = 0;
    while let Some(found) = data[at..].windows(16).position(|w| w == ID_PLACE) {
        data[at + found..at + found + 16].copy_from_slice(id);
        at += found + 16;
    }
}

fn picture(file: &[u8]) -> Option<Vec<u8>> {
    let (at, size, count, names) = (word(file, 32) as usize, half(file, 46), half(file, 48), half(file, 50));
    if at == 0 || size != 40 || names >= count {
        return None;
    }
    let field = |section: usize, n: usize| word(file, at + 40 * section + 4 * n) as usize;
    (0..count).find_map(|n| {
        let named = file.get(field(names, 4) + field(n, 0)..)?.starts_with(b".thumbnail\0");
        (field(n, 1) == 1 && named && field(n, 5) == PICTURE_BYTES).then(|| file.get(field(n, 4)..field(n, 4) + PICTURE_BYTES)).flatten().map(<[u8]>::to_vec)
    })
}

/// A PNG file as the bytes of a program's picture.
pub fn nv21(path: &Path) -> Result<Vec<u8>> {
    let wrong = |why: String| format!("{}: {why}", path.display());
    let file = std::fs::File::open(path).map_err(|e| wrong(e.to_string()))?;
    let mut decoder = png::Decoder::new(std::io::BufReader::new(file));
    decoder.set_transformations(png::Transformations::normalize_to_color8());
    let mut reader = decoder.read_info().map_err(|e| wrong(e.to_string()))?;
    let mut pixels = vec![0; reader.output_buffer_size().ok_or_else(|| wrong("too big".into()))?];
    let info = reader.next_frame(&mut pixels).map_err(|e| wrong(e.to_string()))?;
    let (width, height) = PICTURE;
    if (info.width as usize, info.height as usize) != PICTURE {
        return Err(wrong(format!("{} x {} pixels, not {width} x {height}", info.width, info.height)));
    }
    let samples = info.color_type.samples();
    let (mut luma, mut sums) = (Vec::with_capacity(PICTURE_BYTES), vec![[0i32; 2]; width * height / 4]);
    for (n, p) in pixels[..info.buffer_size()].chunks_exact(samples).enumerate() {
        let (r, g, b) = if samples < 3 { (p[0] as i32, p[0] as i32, p[0] as i32) } else { (p[0] as i32, p[1] as i32, p[2] as i32) };
        luma.push((77 * r + 150 * g + 29 * b >> 8) as u8); // as Rgb::yuv in rust-sdk/apx/src/display.rs
        let block = &mut sums[n / width / 2 * (width / 2) + n % width / 2];
        block[0] += 255.min((128 * r - 107 * g - 21 * b >> 8) + 128);
        block[1] += 255.min((-43 * r - 85 * g + 128 * b >> 8) + 128);
    }
    luma.extend(sums.iter().flatten().map(|c| (c / 4) as u8));
    Ok(luma)
}

pub fn show(path: &Path) -> Result {
    let p = Program::load(path)?;
    let picture = if p.picture.is_some() { ", thumbnail" } else { "" };
    let size = std::fs::metadata(path).map_or(0, |m| m.len());
    println!("{}: {size} bytes, board {}, build {}, entry 0x{:08x}{picture}", path.display(), String::from_utf8_lossy(BOARD), p.build_id, p.entry);
    for piece in &p.pieces {
        let (bytes, memory) = (piece.contents.len() as u32, piece.memory);
        let cleared = if memory > bytes { format!(", then {} cleared", memory - bytes) } else { String::new() };
        println!("  0x{:08x}..0x{:08x}  {bytes} bytes{cleared}", piece.address, piece.address + memory);
    }
    Ok(())
}

pub fn put_thumbnail(path: &Path, png: &Path) -> Result {
    let mut program = Program::load(path)?;
    program.picture = Some(nv21(png)?);
    paths::write(path, &program.file()?)?;
    show(path)
}

pub fn pack_command(args: &[String]) -> Result {
    let (mut files, mut id, mut png, mut free, mut data) = (Vec::new(), None, None, Vec::new(), Vec::new());
    let mut args = args.iter();
    while let Some(arg) = args.next() {
        let mut value = || args.next().ok_or_else(|| format!("pack: {arg} what?"));
        match arg.as_str() {
            "--build-id" => id = Some(value()?.clone()),
            "--thumbnail" => png = Some(Path::new(value()?)),
            "--free" => free.push(value()?.as_str()),
            "--data" => data.push(value()?),
            _ => files.push(Path::new(arg)),
        }
    }
    let [linked, out] = files[..] else { return Err("pack LINKED.elf FILE.elf [options]".into()) };
    let mut program = Program::from_linked(&Linked::read(paths::read(linked)?)?, &free);
    for item in data {
        let (address, file) = item.split_once(':').ok_or("pack: --data ADDRESS:FILE")?;
        let address = match address.strip_prefix("0x") {
            Some(hex) => u32::from_str_radix(hex, 16),
            None => address.parse(),
        };
        let contents = paths::read(Path::new(file))?;
        program.pieces.push(Piece { address: address.map_err(|e| format!("{item}: {e}"))?, memory: contents.len() as u32, contents, access: 4 });
    }
    program.sign();
    program.build_id = id.unwrap_or(program.build_id);
    program.picture = png.map(nv21).transpose()?;
    paths::write(out, &program.file()?)?;
    show(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The programs in Git, made by the Python script this replaces, come out of here the same to the byte.
    #[test]
    fn same_files() {
        let mut seen = 0;
        for name in ["example/build/hello", "demo/build/demo", "drive/build/drive", "launcher/build/launcher"] {
            let file = paths::read(&paths::sdk().join(format!("{name}.elf"))).unwrap();
            let program = Program::parse(&file).unwrap();
            assert!(program.file().unwrap() == file, "{name}");
            seen += program.picture.is_some() as u32;
            let mut wrong = file.clone();
            *wrong.last_mut().unwrap() ^= 1;
            assert!(Program::parse(&wrong).is_err());
        }
        assert!(seen > 0);
    }
    #[test]
    fn pictures() {
        let demo = paths::sdk().join("demo");
        assert!(Program::load(&demo.join("build/demo.elf")).unwrap().picture == Some(nv21(&demo.join("thumbnail.png")).unwrap()));
    }
}
