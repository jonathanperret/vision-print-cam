//! Reading a program's file (its header: elf.rs). Checking a file and loading it are the same reading, which puts the data in place or not.
use crate::api::Error;
use crate::elf::{Header, Piece, Refusal, crc_byte, crc_word};
use crate::fat::{Block, Disk, File, Volume};
use crate::record::STACK;

pub struct Program {
    pub header: Header,
    /// The checksum so far, inverted.
    running: u32,
    file: File,
    /// The next sector of the file, in bytes from its start.
    at: u32,
}

impl Program {
    pub const EMPTY: Program = Program { header: Header::EMPTY, running: 0, file: File::EMPTY, at: 0 };

    /// Reads and checks the first sector. `kernel` is where the kernel starts: nothing of the program may be there, nor in the
    /// stack below it.
    pub fn open(&mut self, volume: &mut Volume, disk: &mut dyn Disk, cluster: u32, size: u32, kernel: u32) -> Result<(), Error> {
        if size == 0 {
            return Err(Error::Format);
        }
        self.header(File::open(cluster, 1).next(volume, disk)?, size)?;
        if self.header.pieces.iter().any(|p| p.end > kernel - STACK) {
            return Err(Error::KernelMemory);
        }
        self.rewind(cluster, size);
        Ok(())
    }

    fn header(&mut self, sector: &Block, size: u32) -> Result<(), Error> {
        self.header = Header::EMPTY;
        self.header.read(sector, size).map_err(|why| match why {
            Refusal::NotElf => Error::Format,
            Refusal::NoNote => Error::NotOurs,
            Refusal::OtherBoard => Error::OtherBoard,
            Refusal::Damaged => Error::Damaged,
        })
    }

    pub fn rewind(&mut self, cluster: u32, size: u32) {
        (self.file, self.at, self.running) = (File::open(cluster, size), 0, self.header.running);
    }

    /// Reads up to `most` more sectors of the file. With `load`, each byte also goes to its address in RAM, plus `ram` (0 on the
    /// camera). Returns whether that was the end, and the checksum right.
    pub fn read(&mut self, volume: &mut Volume, disk: &mut dyn Disk, most: u32, ram: usize, load: bool) -> Result<bool, Error> {
        for _ in 0..most.min(self.file.left) {
            let block = self.file.next(volume, disk)?;
            // (borrowed from `disk`, not from `self`)
            Self::sector(&self.header, &mut self.running, &mut self.at, block, ram, load);
        }
        if self.file.left != 0 {
            return Ok(false);
        }
        self.whole().map(|()| true)
    }

    fn whole(&self) -> Result<(), Error> {
        if !self.running != self.header.crc { Err(Error::Damaged) } else { Ok(()) }
    }

    /// What is in the next sector of the file, `block`.
    fn sector(header: &Header, running: &mut u32, next: &mut u32, block: &Block, ram: usize, load: bool) {
        let at = *next;
        for p in &header.pieces {
            let (from, to) = (p.from.max(at), p.to.min(at + 512));
            if from < to {
                let there = ((p.address + (from - p.from)) as usize).wrapping_add(ram) as *mut u8;
                *running = take(block, from - at, to - at, *running, there, load);
            }
        }
        *next = at + 512;
    }

    /// Puts a program in its place and checks it, from its file, which comes in chunks: `ask` for the one at a place in the file, `arrived` waits for
    /// it (false: it did not come), `chunk` is where it then is. The file is `most` long at the most, and nothing of the program may be from `limit` on.
    #[inline(never)]
    pub fn from_chunks(&mut self, most: u32, limit: u32, size: u32, chunk: fn(u32) -> u32, ask: fn(u32) -> bool, arrived: fn(u32) -> bool) -> Result<(), Error> {
        let block = |at: u32| unsafe { &*((chunk(at) + (at & (size - 1))) as *const Block) };
        if !ask(0) || !arrived(0) {
            return Err(Error::Damaged);
        }
        self.header(block(0), most)?;
        let mut end = 0;
        for p in &self.header.pieces {
            if p.end > limit {
                return Err(Error::KernelMemory);
            }
            end = end.max(p.to);
        }
        (self.at, self.running) = (0, self.header.running);
        self.clear(0, || ());
        loop {
            // the next one comes while this one is put in its place
            let next = self.at + size;
            let more = next < end;
            if more && !ask(next) {
                return Err(Error::Damaged);
            }
            while self.at < next {
                let there = block(self.at);
                Self::sector(&self.header, &mut self.running, &mut self.at, there, 0, true);
            }
            if !more {
                return self.whole();
            }
            if !arrived(next) {
                return Err(Error::Damaged);
            }
        }
    }
}

/// Adds the bytes `from..to` of a sector to a checksum, and copies them `there` if it is to `load` them, never one more: a sector's other bytes may be another
/// piece's, or what is next to this one in RAM may be in use.
fn take(block: &Block, mut from: u32, to: u32, mut crc: u32, mut there: *mut u8, load: bool) -> u32 {
    let word = |at: u32| block[(at >> 2 & 127) as usize];
    while from < to {
        // Place in the sector and address are equal modulo 512 (elf.rs): whole words are whole in both.
        if from & 3 == 0 && to - from >= 4 {
            let w = word(from);
            crc = crc_word(crc, w);
            if load {
                unsafe { (there as *mut u32).write(w) };
            }
            there = there.wrapping_add(4);
            from += 4;
        } else {
            let b = word(from) >> ((from & 3) * 8) & 0xff;
            crc = crc_byte(crc ^ b);
            if load {
                unsafe { there.write(b as u8) };
            }
            there = there.wrapping_add(1);
            from += 1;
        }
    }
    crc
}

impl Program {
    /// Clears what the file does not fill of each piece.
    pub fn clear(&self, ram: usize, mut after_each: impl FnMut()) {
        for p in self.header.pieces.iter() {
            clear(p, ram);
            after_each();
        }
    }
}

fn clear(piece: &Piece, ram: usize) {
    let (mut at, end) = (piece.address + (piece.to - piece.from), piece.end);
    while at < end {
        let there = (at as usize).wrapping_add(ram) as *mut u8;
        if at & 3 == 0 && end - at >= 4 {
            unsafe { (there as *mut u32).write(0) };
            at += 4;
        } else {
            unsafe { there.write(0) };
            at += 1;
        }
    }
}
