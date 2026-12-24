//! Reading a program's file (its header: elf.rs). Checking a file and loading it are the same reading, which puts the data in place or not.
use crate::api::Error;
use crate::elf::{Header, Piece, Refusal, crc_byte, crc_word};
use crate::fat::{Block, Disk, File, Volume};

pub struct Program {
    pub header: Header,
    /// The checksum so far, inverted.
    running: u32,
    file: File,
    /// The next sector of the file, in bytes from its start.
    at: u32,
}

impl Program {
    pub const EMPTY: Program = Program { header: Header::EMPTY, running: !0, file: File::EMPTY, at: 0 };

    /// Reads and checks the first sector. `kernel` is where the kernel starts: nothing of the program may be from there on.
    pub fn open(&mut self, volume: &mut Volume, disk: &mut dyn Disk, cluster: u32, size: u32, kernel: u32) -> Result<(), Error> {
        self.header = Header::EMPTY;
        let mut sector: Block = [0; 128];
        if size == 0 {
            return Err(Error::Format);
        }
        File::open(cluster, size).read(volume, disk, 1, &mut |b| sector = *b)?;
        self.header = Header::read(&sector, size).map_err(|why| match why {
            Refusal::NotElf => Error::Format,
            Refusal::NoNote => Error::NotOurs,
            Refusal::OtherBoard => Error::OtherBoard,
            Refusal::Damaged => Error::Damaged,
        })?;
        if self.header.pieces.iter().any(|p| p.end > kernel) {
            return Err(Error::KernelMemory);
        }
        self.rewind(cluster, size);
        Ok(())
    }

    pub fn rewind(&mut self, cluster: u32, size: u32) {
        (self.file, self.at, self.running) = (File::open(cluster, size), 0, self.header.running);
    }

    /// Reads up to `most` more sectors of the file. With `place`, each byte also goes to its address in RAM, plus `place` (0 on the
    /// camera). Returns whether that was the end, and the checksum right.
    pub fn read(&mut self, volume: &mut Volume, disk: &mut dyn Disk, most: u32, place: Option<usize>) -> Result<bool, Error> {
        let (pieces, at, running) = (&self.header.pieces, &mut self.at, &mut self.running);
        self.file.read(volume, disk, most, &mut |block| {
            for p in pieces {
                let (from, to) = (p.from.max(*at), p.to.min(*at + 512));
                if from < to {
                    let there = place.map(|base| ((p.address + (from - p.from)) as usize).wrapping_add(base) as *mut u8);
                    *running = take(block, from - *at, to - *at, *running, there);
                }
            }
            *at += 512;
        })?;
        if self.file.left != 0 {
            return Ok(false);
        }
        if !self.running != self.header.crc { Err(Error::Damaged) } else { Ok(true) }
    }
}

/// Adds the bytes `from..to` of a sector to a checksum, and copies them `there`, never one more: a sector's other bytes may be another
/// piece's, or what is next to this one in RAM may be in use.
fn take(block: &Block, mut from: u32, to: u32, mut crc: u32, there: Option<*mut u8>) -> u32 {
    let word = |at: u32| block[(at >> 2 & 127) as usize];
    let mut there = there.unwrap_or(core::ptr::null_mut());
    let place = !there.is_null();
    while from < to {
        // Place in the sector and address are equal modulo 512 (elf.rs): whole words are whole in both.
        if from & 3 == 0 && to - from >= 4 {
            let w = word(from);
            crc = crc_word(crc, w);
            if place {
                unsafe { (there as *mut u32).write(w) };
                there = there.wrapping_add(4);
            }
            from += 4;
        } else {
            let b = word(from) >> ((from & 3) * 8) & 0xff;
            crc = crc_byte(crc ^ b);
            if place {
                unsafe { there.write(b as u8) };
                there = there.wrapping_add(1);
            }
            from += 1;
        }
    }
    crc
}

/// Clears what the file does not fill of a piece.
pub fn clear(piece: &Piece, place: usize) {
    let (mut at, end) = (piece.address + (piece.to - piece.from), piece.end);
    while at < end {
        let there = (at as usize).wrapping_add(place) as *mut u8;
        if at & 3 == 0 && end - at >= 4 {
            unsafe { (there as *mut u32).write(0) };
            at += 4;
        } else {
            unsafe { there.write(0) };
            at += 1;
        }
    }
}
