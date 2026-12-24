//! The first sector of a program's file. The format, and why it is so: tools/vpc/src/program.rs. That tool and the emulator use this file too
//! (emu/core/src/launch.rs).

pub const RAM: u32 = 0x0200_0000;
pub const RAM_END: u32 = 0x0240_0000;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Refusal {
    /// Not a 32-bit little endian OpenRISC ELF file that can be started.
    NotElf,
    /// Such a file, but not made by `vpc`: without our note, or with one of another version.
    NoNote,
    OtherBoard,
    Damaged,
}

/// Something to put in RAM. An unused one is empty.
#[derive(Clone, Copy)]
pub struct Piece {
    /// Its place in the file.
    pub from: u32,
    pub to: u32,
    pub address: u32,
    /// The end of its memory: what the file does not fill is cleared.
    pub end: u32,
}

pub struct Header {
    pub entry: u32,
    pub pieces: [Piece; 8],
    /// The checksum so far, inverted: the pieces' contents must bring it to `crc`.
    pub running: u32,
    pub crc: u32,
}

const fn words<const N: usize>(text: &[u8]) -> [u32; N] {
    let (mut words, mut i) = ([0; N], 0);
    while i < text.len() {
        words[i / 4] |= (text[i] as u32) << (i % 4 * 8);
        i += 1;
    }
    words
}
const NAME: [u32; 2] = words(b"VPCAM");
const BOARD: [u32; 4] = words(b"vision-211646");

static CRC: [u32; 256] = {
    let (mut table, mut n) = ([0; 256], 0);
    while n < 256 {
        let (mut c, mut k) = (n as u32, 0);
        while k < 8 {
            c = if c & 1 != 0 { 0xedb8_8320 ^ c >> 1 } else { c >> 1 };
            k += 1;
        }
        table[n] = c;
        n += 1;
    }
    table
};
pub fn crc_byte(c: u32) -> u32 {
    CRC[(c & 255) as usize] ^ c >> 8
}
pub fn crc_word(crc: u32, word: u32) -> u32 {
    crc_byte(crc_byte(crc_byte(crc_byte(crc ^ word))))
}

impl Header {
    pub const EMPTY: Header = Header { entry: 0, pieces: [Piece { from: 0, to: 0, address: 0, end: 0 }; 8], running: 0, crc: 0 };

    /// `size` is the whole file's. What a shorter file lacks in `sector` may be anything.
    pub fn read(sector: &[u32; 128], size: u32) -> Result<Header, Refusal> {
        let word = |n: u32| sector[(n & 127) as usize];
        // 32 bits, little endian; an executable for OpenRISC
        if size < 52 || (word(0), word(1), word(4), word(5)) != (0x464c_457f, 0x0001_0101, 92 << 16 | 2, 1) {
            return Err(Refusal::NotElf);
        }
        let count = word(11) & 0xffff;
        // from here on in words: the first program header, which is the note's, and the note
        let (first, note) = (13, 13 + 8 * count);
        let is = |at: u32, expected: &[u32]| expected.iter().zip(at..).all(|(&e, n)| word(n) == e);
        if !(2..=9).contains(&count) || word(7) != 52 || word(10) != 32 << 16 | 52 || size < 4 * note + 68 {
            return Err(Refusal::NoNote);
        }
        if !is(first, &[4, 4 * note]) || word(first + 4) != 68 || !is(note, &[6, 48, 1, NAME[0], NAME[1], 1]) {
            return Err(Refusal::NoNote);
        }
        if !is(note + 6, &BOARD) {
            return Err(Refusal::OtherBoard);
        }
        let mut header = Header { entry: word(6), crc: word(note + 16), ..Header::EMPTY };
        header.running = (0..note + 16).fold(!0, |crc, n| crc_word(crc, word(n)));

        let (mut free, mut data, mut entered) = (RAM, 4 * note + 68, false);
        for (n, piece) in (1..count).zip(header.pieces.iter_mut()) {
            let at = |field: u32| word(first + 8 * n + field);
            let (from, address, bytes, memory) = (at(1), at(2), at(4), at(5));
            if at(0) != 1 || at(3) != address || address < free || address >= RAM_END || memory == 0 || memory > RAM_END - address {
                return Err(Refusal::Damaged);
            }
            if bytes > memory || from < data || from > size || bytes > size - from || (from ^ address) & 511 != 0 {
                return Err(Refusal::Damaged);
            }
            (free, data) = (address + memory, from + bytes);
            entered |= header.entry >= address && header.entry - address < bytes;
            *piece = Piece { from, to: data, address, end: free };
        }
        if !entered || header.entry & 3 != 0 {
            return Err(Refusal::Damaged);
        }
        Ok(header)
    }
}
