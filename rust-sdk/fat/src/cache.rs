//! The disk behind a cache of a few lines of 8 sectors, each sector of a line present or not. Writes stay in it until [`Cache::flush`] or until
//! the line is wanted; they reach the disk in the order files' data, allocation, directories, so that a directory never names something that is
//! not there yet. Whole sectors of a file go around it.
use crate::{Disk, Error};

pub const SECTOR: usize = 512;
const PER_LINE: usize = 8;

/// What a changed sector is; the order is the one they are written in.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Kind {
    Data = 0,
    Table = 1,
    Directory = 2,
}

/// What to do with a sector that is not in the cache.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Fill {
    /// Read it, and the rest of its line with it if the sector before it is there already (somebody reads on).
    One,
    /// Read it and the rest of its line.
    Line,
    /// Its content is of no interest: zeros.
    Zero,
}

#[derive(Clone, Copy)]
struct Line {
    /// The number of its first sector / 8, plus 1; 0 is an empty line.
    tag: u32,
    present: u8,
    changed: u8,
    kind: u8,
    used: u32,
}
const EMPTY: Line = Line { tag: 0, present: 0, changed: 0, kind: 0, used: 0 };

#[repr(C, align(32))]
struct Bytes<const LINES: usize>([[u8; PER_LINE * SECTOR]; LINES]);

pub struct Cache<D, const LINES: usize> {
    pub disk: D,
    /// The volume: once it is known, nothing outside it is read or written.
    pub start: u32,
    pub end: u32,
    /// The first copy of the FAT, and its length if there is a second one after it to be kept the same (or 0).
    pub mirrored: (u32, u32),
    time: u32,
    unsynced: bool,
    lines: [Line; LINES],
    bytes: Bytes<LINES>,
}

impl<D: Disk, const LINES: usize> Cache<D, LINES> {
    pub const fn new(disk: D) -> Self {
        const { assert!(LINES >= 3) };
        let bytes = Bytes([[0; PER_LINE * SECTOR]; LINES]);
        Cache { disk, start: 0, end: 0, mirrored: (0, 0), time: 0, unsynced: false, lines: [EMPTY; LINES], bytes }
    }

    /// Forgets everything, changes included; then the whole disk is within bounds.
    pub fn reset(&mut self) {
        self.lines = [EMPTY; LINES];
        (self.start, self.end, self.mirrored, self.unsynced) = (0, self.disk.sectors(), (0, 0), false);
    }

    fn inside(&self, sector: u32, count: usize) -> Result<(), Error> {
        let ok = sector >= self.start && sector < self.end && count <= (self.end - sector) as usize;
        if ok { Ok(()) } else { Err(Error::Damaged) }
    }

    fn write_line(&mut self, line: usize) -> Result<(), Error> {
        let l = self.lines[line];
        let mut first = 0;
        while first < PER_LINE {
            let count = (l.changed >> first).trailing_ones() as usize;
            if count == 0 {
                first += 1;
                continue;
            }
            let sector = (l.tag - 1) * PER_LINE as u32 + first as u32;
            let (from, data) = (first * SECTOR, &self.bytes.0[line]);
            self.inside(sector, count)?;
            self.unsynced = true;
            self.disk.write(sector, &data[from..from + count * SECTOR])?;
            // the part of it that is in the FAT, to its second copy
            let (fat, length) = self.mirrored;
            let (a, b) = (sector.max(fat), (sector + count as u32).min(fat + length));
            if a < b {
                let (skip, n) = ((a - sector) as usize * SECTOR, (b - a) as usize * SECTOR);
                self.inside(a + length, (b - a) as usize)?;
                self.disk.write(a + length, &data[from + skip..from + skip + n])?;
            }
            first += count;
        }
        (self.lines[line].changed, self.lines[line].kind) = (0, 0);
        Ok(())
    }

    /// Writes the changes of this kind, and those that go before it.
    pub fn flush(&mut self, upto: Kind) -> Result<(), Error> {
        for kind in 0..=upto as u8 {
            for i in 0..LINES {
                if self.lines[i].changed != 0 && self.lines[i].kind == kind {
                    self.write_line(i)?;
                }
            }
        }
        Ok(())
    }
    /// Everything on the disk, for good.
    pub fn sync(&mut self) -> Result<(), Error> {
        self.flush(Kind::Directory)?;
        if self.unsynced {
            self.disk.sync()?;
            self.unsynced = false;
        }
        Ok(())
    }

    /// The line used longest ago, written if it has changes, and emptied.
    fn free_line(&mut self) -> Result<usize, Error> {
        let mut oldest = 0;
        for i in 0..LINES {
            if self.lines[i].tag == 0 {
                oldest = i;
                break;
            }
            if self.time.wrapping_sub(self.lines[i].used) > self.time.wrapping_sub(self.lines[oldest].used) {
                oldest = i;
            }
        }
        if self.lines[oldest].changed != 0 {
            match self.lines[oldest].kind {
                0 => {}
                1 => self.flush(Kind::Data)?,
                _ => self.flush(Kind::Table)?,
            }
            self.write_line(oldest)?;
        }
        self.lines[oldest] = EMPTY;
        Ok(oldest)
    }

    fn place(&mut self, sector: u32, fill: Fill) -> Result<(usize, usize), Error> {
        self.inside(sector, 1)?;
        let (tag, at) = (sector / PER_LINE as u32 + 1, sector as usize % PER_LINE);
        self.time = self.time.wrapping_add(1);
        let line = match self.lines.iter().position(|l| l.tag == tag) {
            Some(i) => i,
            None => {
                let i = self.free_line()?;
                self.lines[i].tag = tag;
                i
            }
        };
        self.lines[line].used = self.time;
        let present = self.lines[line].present;
        if present & 1 << at == 0 {
            let mut count = 1;
            if fill == Fill::Zero {
                self.bytes.0[line][at * SECTOR..(at + 1) * SECTOR].fill(0);
            } else {
                if fill == Fill::Line || at > 0 && present & 1 << (at - 1) != 0 {
                    count = ((present >> at).trailing_zeros() as usize).min(PER_LINE - at).min((self.end - sector) as usize);
                }
                self.disk.read(sector, &mut self.bytes.0[line][at * SECTOR..(at + count) * SECTOR])?;
            }
            self.lines[line].present |= (((1u32 << count) - 1) << at) as u8;
        }
        Ok((line, at * SECTOR))
    }

    pub fn sector(&mut self, sector: u32, fill: Fill) -> Result<&[u8], Error> {
        let (line, at) = self.place(sector, fill)?;
        Ok(&self.bytes.0[line][at..at + SECTOR])
    }
    /// To be changed.
    pub fn sector_mut(&mut self, sector: u32, fill: Fill, kind: Kind) -> Result<&mut [u8], Error> {
        let (line, at) = self.place(sector, fill)?;
        let l = &mut self.lines[line];
        l.changed |= 1 << (at / SECTOR);
        l.kind = l.kind.max(kind as u8);
        Ok(&mut self.bytes.0[line][at..at + SECTOR])
    }

    /// Calls `f(line, sector in the line, sector in the range)` for the cached sectors of a range.
    fn overlap(lines: &[Line; LINES], sector: u32, count: usize, mut f: impl FnMut(usize, usize, usize)) {
        for (i, l) in lines.iter().enumerate().filter(|(_, l)| l.tag != 0) {
            let first = (l.tag - 1) * PER_LINE as u32;
            if first < sector + count as u32 && first + PER_LINE as u32 > sector {
                for at in 0..PER_LINE {
                    let s = first + at as u32;
                    if s >= sector && s - sector < count as u32 {
                        f(i, at, (s - sector) as usize);
                    }
                }
            }
        }
    }
    /// Whole sectors, without a copy, but for those that wait in the cache to be written.
    pub fn read(&mut self, sector: u32, to: &mut [u8]) -> Result<(), Error> {
        let count = to.len() / SECTOR;
        self.inside(sector, count)?;
        self.disk.read(sector, to)?;
        let (lines, bytes) = (&self.lines, &self.bytes.0);
        Self::overlap(lines, sector, count, |i, at, n| {
            if lines[i].changed & 1 << at != 0 {
                to[n * SECTOR..(n + 1) * SECTOR].copy_from_slice(&bytes[i][at * SECTOR..(at + 1) * SECTOR]);
            }
        });
        Ok(())
    }
    fn forget(&mut self, sector: u32, count: usize) {
        let lines = self.lines;
        Self::overlap(&lines, sector, count, |i, at, _| {
            self.lines[i].present &= !(1 << at);
            self.lines[i].changed &= !(1 << at);
        });
    }
    pub fn write(&mut self, sector: u32, from: &[u8]) -> Result<(), Error> {
        self.inside(sector, from.len() / SECTOR)?;
        self.forget(sector, from.len() / SECTOR);
        self.unsynced = true;
        Ok(self.disk.write(sector, from)?)
    }

    /// Zeros on the disk at once.
    pub fn zero(&mut self, sector: u32, count: u32) -> Result<(), Error> {
        self.inside(sector, count as usize)?;
        self.forget(sector, count as usize);
        let line = self.free_line()?;
        self.zeros(line, 1, sector, count)
    }
    /// The same with the whole cache for buffer, which must have nothing in it (see [`Cache::reset`]).
    pub fn wipe(&mut self, sector: u32, count: u32) -> Result<(), Error> {
        self.inside(sector, count as usize)?;
        self.lines = [EMPTY; LINES];
        self.zeros(0, LINES, sector, count)
    }
    fn zeros(&mut self, line: usize, lines: usize, mut sector: u32, mut count: u32) -> Result<(), Error> {
        let buffer = self.bytes.0[line..line + lines].as_flattened_mut();
        buffer.fill(0);
        self.unsynced = true;
        while count > 0 {
            let n = count.min((lines * PER_LINE) as u32);
            self.disk.write(sector, &buffer[..n as usize * SECTOR])?;
            (sector, count) = (sector + n, count - n);
        }
        Ok(())
    }
}
