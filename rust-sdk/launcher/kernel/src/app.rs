//! The `.APX` file (appotech-sdk/tools/pack_app.py): a header, the RAM ranges to clear, the segments to put in RAM, then their data.
//! Checking a file and loading it are the same reading, which puts the data in place or not.
use crate::api::Error;
use crate::fat::{Block, Disk, File, Volume};

/// Where a program may be.
const FIRST: u32 = 0x0208_0000;
pub const RAM_END: u32 = 0x0240_0000;
const BOARD: [u32; 8] = {
    let (name, mut words, mut i) = (b"vision-211646", [0; 8], 0);
    while i < name.len() {
        words[i / 4] |= (name[i] as u32) << (i % 4 * 8);
        i += 1;
    }
    words
};

#[derive(Clone, Copy)]
pub struct Range {
    pub start: u32,
    pub end: u32,
}

#[derive(Clone, Copy)]
struct Segment {
    address: u32,
    /// Its data's place in the file.
    from: u32,
    to: u32,
    crc: u32,
    /// The checksum so far, inverted.
    running: u32,
}

pub struct Program {
    pub entry: u32,
    /// Unused ones are empty.
    pub ranges: [Range; 8],
    segments: [Segment; 16],
    file: File,
    /// The next sector of the file, in bytes from its start.
    at: u32,
}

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
fn crc_byte(c: u32) -> u32 {
    CRC[(c & 255) as usize] ^ c >> 8
}
fn crc_word(crc: u32, word: u32) -> u32 {
    crc_byte(crc_byte(crc_byte(crc_byte(crc ^ word))))
}

impl Program {
    pub const EMPTY: Program = Program {
        entry: 0,
        ranges: [Range { start: 0, end: 0 }; 8],
        segments: [Segment { address: 0, from: 0, to: 0, crc: 0, running: 0 }; 16],
        file: File::EMPTY,
        at: 0,
    };

    /// Reads and checks the header, which is always in the first sector: at most 96 + 8 * 8 + 16 * 20 = 480 bytes. `kernel` is where the
    /// kernel starts: nothing of the program may be from there on.
    pub fn open(&mut self, volume: &mut Volume, disk: &mut dyn Disk, cluster: u32, size: u32, kernel: u32) -> Result<(), Error> {
        self.ranges.fill(Range { start: 0, end: 0 });
        self.segments.fill(Segment { address: 0, from: 0, to: 0, crc: 0, running: 0 });
        let mut header: Block = [0; 128];
        if size < 96 {
            return Err(Error::Format);
        }
        File::open(cluster, size).read(volume, disk, 1, &mut |b| header = *b)?;
        let word = |n: u32| header[(n & 127) as usize];
        let (length, ranges, segments) = (word(2), word(4), word(5));
        if word(0) != u32::from_le_bytes(*b"APXA") || word(1) != 1 {
            return Err(Error::Format);
        }
        if !(1..=8).contains(&ranges) || !(1..=16).contains(&segments) || length != 96 + 8 * ranges + 20 * segments || length > size {
            return Err(Error::Damaged);
        }
        let crc = (0..length / 4).fold(!0, |crc, n| crc_word(crc, if n == 21 { 0 } else { word(n) }));
        if !crc != word(21) {
            return Err(Error::Damaged);
        }
        let mut free = FIRST;
        for (n, range) in (0..ranges).zip(self.ranges.iter_mut()) {
            let (start, bytes) = (word(24 + 2 * n), word(25 + 2 * n));
            if start < free || start >= RAM_END || bytes == 0 || bytes > RAM_END - start || (start | bytes) & 3 != 0 {
                return Err(Error::Damaged);
            }
            free = start + bytes;
            *range = Range { start, end: free };
        }
        self.entry = word(3);
        let (mut free, mut data, mut entered, mut high) = (FIRST, length, false, false);
        for (n, segment) in (0..segments).zip(self.segments.iter_mut()) {
            let at = 24 + 2 * ranges + 5 * n;
            let (address, bytes, memory, crc, from) = (word(at), word(at + 1), word(at + 2), word(at + 3), word(at + 4));
            let inside = self.ranges.iter().any(|r| address >= r.start && address < r.end && memory <= r.end - address);
            if !inside || address < free || bytes > memory || from < data || from > size || bytes > size - from {
                return Err(Error::Damaged);
            }
            (free, data) = (address + memory, from + bytes);
            entered |= self.entry >= address && self.entry - address < bytes;
            high |= free > kernel;
            *segment = Segment { address, from, to: data, crc, running: !0 };
        }
        if !entered || self.entry & 3 != 0 {
            return Err(Error::Damaged);
        }
        if (0..8).any(|n| word(6 + n) != BOARD[n as usize]) {
            return Err(Error::OtherBoard);
        }
        if high {
            return Err(Error::KernelMemory);
        }
        self.rewind(cluster, size);
        Ok(())
    }

    pub fn rewind(&mut self, cluster: u32, size: u32) {
        (self.file, self.at) = (File::open(cluster, size), 0);
        for segment in &mut self.segments {
            segment.running = !0;
        }
    }

    /// Reads up to `most` more sectors of the file. With `place`, each byte also goes to its address in RAM, plus `place` (0 on the
    /// camera). Returns whether that was the end, and all the checksums right.
    pub fn read(&mut self, volume: &mut Volume, disk: &mut dyn Disk, most: u32, place: Option<usize>) -> Result<bool, Error> {
        let (segments, at) = (&mut self.segments, &mut self.at);
        self.file.read(volume, disk, most, &mut |block| {
            for s in segments.iter_mut() {
                let (from, to) = (s.from.max(*at), s.to.min(*at + 512));
                if from < to {
                    let there = place.map(|p| ((s.address + (from - s.from)) as usize).wrapping_add(p) as *mut u8);
                    s.running = take(block, from - *at, to - *at, s.running, there);
                }
            }
            *at += 512;
        })?;
        if self.file.left != 0 {
            return Ok(false);
        }
        // An unused segment, or one without data, never went through `take`.
        if self.segments.iter().any(|s| s.from < s.to && !s.running != s.crc) { Err(Error::Damaged) } else { Ok(true) }
    }
}

/// Adds the bytes `from..to` of a sector to a checksum, and copies them `there`.
fn take(block: &Block, mut from: u32, to: u32, mut crc: u32, there: Option<*mut u8>) -> u32 {
    let word = |at: u32| block[(at >> 2 & 127) as usize];
    let mut there = there.unwrap_or(core::ptr::null_mut());
    let place = !there.is_null();
    // Whole words, unless the file is packed unlike ours.
    let whole = (from | there as usize as u32) & 3 == 0;
    while whole && to - from >= 4 {
        let w = word(from);
        crc = crc_word(crc, w);
        if place {
            unsafe { (there as *mut u32).write(w) };
            there = there.wrapping_add(4);
        }
        from += 4;
    }
    while from < to {
        let b = word(from) >> ((from & 3) * 8) & 0xff;
        crc = crc_byte(crc ^ b);
        if place {
            unsafe { there.write(b as u8) };
            there = there.wrapping_add(1);
        }
        from += 1;
    }
    crc
}
