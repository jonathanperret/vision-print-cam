//! Clusters: the FAT, exFAT's bitmap, which are free.
use crate::cache::{Cache, Fill, Kind, SECTOR};
use crate::{Disk, Error, Format, Time};

/// Clusters in a row looked for where a file starts or cannot go on after its last one...
const GOOD_RUN: u32 = 16;
/// ...in so many clusters; past that the longest row found will do.
const LOOKED_AT: u32 = 4096;
const UNKNOWN: u32 = u32::MAX;

pub struct Fs<D, const LINES: usize> {
    pub cache: Cache<D, LINES>,
    pub format: Format,
    /// Sectors per cluster.
    pub sectors: u32,
    /// Clusters there are; they are numbered from 2.
    pub clusters: u32,
    /// The first sector of cluster 2, of the FAT, of exFAT's bitmap.
    pub data: u32,
    pub table: u32,
    pub bitmap: u32,
    /// exFAT's upper case: first sector, bytes (0: none that can be used).
    pub capitals: (u32, u32),
    /// The root directory's first cluster; on FAT12 and 16 its first sector.
    pub root: u32,
    /// Names a FAT12 or 16 root directory has room for.
    pub root_slots: u32,
    /// FAT32's sector with the number of free clusters, or 0.
    pub info: u32,
    pub info_changed: bool,
    pub free: u32,
    /// Where to look for the next free cluster.
    pub hint: u32,
    /// All was looked through and nothing was free.
    pub full: bool,
    pub clock: Option<fn() -> Time>,
}

pub fn u16_at(b: &[u8], at: usize) -> u16 {
    u16::from_le_bytes([b[at], b[at + 1]])
}
pub fn u32_at(b: &[u8], at: usize) -> u32 {
    u32::from_le_bytes([b[at], b[at + 1], b[at + 2], b[at + 3]])
}
pub fn u64_at(b: &[u8], at: usize) -> u64 {
    u32_at(b, at) as u64 | (u32_at(b, at + 4) as u64) << 32
}
pub fn put<const N: usize>(b: &mut [u8], at: usize, bytes: [u8; N]) {
    b[at..at + N].copy_from_slice(&bytes);
}

impl<D: Disk, const LINES: usize> Fs<D, LINES> {
    pub const fn new(disk: D) -> Self {
        Fs {
            cache: Cache::new(disk),
            format: Format::None,
            sectors: 0,
            clusters: 0,
            data: 0,
            table: 0,
            bitmap: 0,
            capitals: (0, 0),
            root: 0,
            root_slots: 0,
            info: 0,
            info_changed: false,
            free: 0,
            hint: 0,
            full: false,
            clock: None,
        }
    }
    pub fn now(&self) -> Time {
        self.clock.map_or(Time::DEFAULT, |f| f())
    }

    pub fn cluster_bytes(&self) -> u32 {
        self.sectors * SECTOR as u32
    }
    /// Clusters that so many bytes take.
    pub fn clusters_of(&self, bytes: u64) -> u32 {
        bytes.div_ceil(self.cluster_bytes() as u64) as u32
    }
    pub fn valid(&self, cluster: u32) -> bool {
        cluster >= 2 && cluster - 2 < self.clusters
    }
    pub fn sector_of(&self, cluster: u32) -> Result<u32, Error> {
        if self.valid(cluster) { Ok(self.data + (cluster - 2) * self.sectors) } else { Err(Error::Damaged) }
    }

    fn entry(&mut self, cluster: u32) -> Result<u32, Error> {
        if !self.valid(cluster) {
            return Err(Error::Damaged);
        }
        let (table, line) = (self.table, Fill::Line);
        Ok(match self.format {
            Format::Fat12 => {
                let at = cluster + cluster / 2;
                let low = self.cache.sector(table + at / 512, line)?[at as usize % SECTOR] as u32;
                let high = self.cache.sector(table + (at + 1) / 512, line)?[(at as usize + 1) % SECTOR] as u32;
                (low | high << 8) >> (4 * (cluster & 1)) & 0xfff
            }
            Format::Fat16 => u16_at(self.cache.sector(table + cluster / 256, line)?, cluster as usize % 256 * 2) as u32,
            Format::Fat32 => u32_at(self.cache.sector(table + cluster / 128, line)?, cluster as usize % 128 * 4) & 0x0fff_ffff,
            _ => u32_at(self.cache.sector(table + cluster / 128, line)?, cluster as usize % 128 * 4),
        })
    }
    pub fn set_entry(&mut self, cluster: u32, value: u32) -> Result<(), Error> {
        if !self.valid(cluster) {
            return Err(Error::Damaged);
        }
        let (table, line, kind) = (self.table, Fill::Line, Kind::Table);
        match self.format {
            Format::Fat12 => {
                let (at, shift) = (cluster + cluster / 2, 4 * (cluster & 1));
                for (at, mask, value) in [(at, (0xfffu32 << shift) as u8, (value & 0xfff) << shift), (at + 1, (0xfffu32 << shift >> 8) as u8, (value & 0xfff) << shift >> 8)] {
                    let b = &mut self.cache.sector_mut(table + at / 512, line, kind)?[at as usize % SECTOR];
                    *b = *b & !mask | value as u8;
                }
            }
            Format::Fat16 => put(self.cache.sector_mut(table + cluster / 256, line, kind)?, cluster as usize % 256 * 2, (value as u16).to_le_bytes()),
            Format::Fat32 => {
                let (b, at) = (self.cache.sector_mut(table + cluster / 128, line, kind)?, cluster as usize % 128 * 4);
                let reserved = u32_at(b, at) & 0xf000_0000;
                put(b, at, (reserved | value & 0x0fff_ffff).to_le_bytes());
            }
            _ => put(self.cache.sector_mut(table + cluster / 128, line, kind)?, cluster as usize % 128 * 4, value.to_le_bytes()),
        }
        Ok(())
    }
    /// The cluster after this one, `None` at the end of the chain.
    pub fn next(&mut self, cluster: u32) -> Result<Option<u32>, Error> {
        let next = self.entry(cluster)?;
        let end = match self.format {
            Format::Fat12 => 0xff8,
            Format::Fat16 => 0xfff8,
            Format::Fat32 => 0x0fff_fff8,
            _ => 0xffff_fff8,
        };
        if next >= end {
            Ok(None)
        } else if self.valid(next) {
            Ok(Some(next))
        } else {
            Err(Error::Damaged)
        }
    }

    /// Calls `f(cluster, whether it is free)` for `from..to` while it answers true. False if it stopped.
    fn scan(&mut self, from: u32, to: u32, mut f: impl FnMut(u32, bool) -> bool) -> Result<bool, Error> {
        let mut cluster = from;
        while cluster < to {
            // (first cluster in a sector, how many are in it)
            let (sector, first, per_sector) = match self.format {
                Format::Fat12 => {
                    let free = self.entry(cluster)? == 0;
                    if !f(cluster, free) {
                        return Ok(false);
                    }
                    cluster += 1;
                    continue;
                }
                Format::Fat16 => (self.table + cluster / 256, cluster / 256 * 256, 256),
                Format::Fat32 => (self.table + cluster / 128, cluster / 128 * 128, 128),
                _ => (self.bitmap + (cluster - 2) / 4096, (cluster - 2) / 4096 * 4096 + 2, 4096),
            };
            let b = self.cache.sector(sector, Fill::Line)?;
            let end = to.min(first + per_sector);
            while cluster < end {
                let i = (cluster - first) as usize;
                let free = match per_sector {
                    256 => b[2 * i] | b[2 * i + 1] == 0,
                    128 => b[4 * i] | b[4 * i + 1] | b[4 * i + 2] | b[4 * i + 3] & 15 == 0,
                    _ => b[i / 8] >> (i % 8) & 1 == 0,
                };
                if !f(cluster, free) {
                    return Ok(false);
                }
                cluster += 1;
            }
        }
        Ok(true)
    }
    pub fn count_free(&mut self) -> Result<u32, Error> {
        if self.free == UNKNOWN {
            let mut n = 0;
            self.scan(2, self.clusters + 2, |_, free| {
                n += free as u32;
                true
            })?;
            self.free = n;
            self.info_changed = true;
        }
        Ok(self.free)
    }

    fn mark(&mut self, cluster: u32, used: bool) -> Result<(), Error> {
        if self.format == Format::ExFat {
            if !self.valid(cluster) {
                return Err(Error::Damaged);
            }
            let bit = cluster - 2;
            let b = &mut self.cache.sector_mut(self.bitmap + bit / 4096, Fill::Line, Kind::Table)?[(bit / 8) as usize % SECTOR];
            *b = *b & !(1 << (bit % 8)) | (used as u8) << (bit % 8);
        } else {
            self.set_entry(cluster, if used { u32::MAX } else { 0 })?;
        }
        if self.free != UNKNOWN {
            // a count that proves wrong is made again
            self.free = if used { self.free.checked_sub(1).unwrap_or(UNKNOWN) } else { self.free + 1 };
        }
        self.info_changed = true;
        self.full &= used;
        Ok(())
    }

    /// Takes a free cluster, the one after `after` if it can be; it ends a chain (on exFAT its place in the FAT is not touched).
    fn allocate(&mut self, after: u32) -> Result<u32, Error> {
        if self.full {
            return Err(Error::Full);
        }
        let mut best = 0;
        if after != 0 && self.valid(after + 1) {
            self.scan(after + 1, after + 2, |c, free| {
                best = if free { c } else { 0 };
                false
            })?;
        }
        if best == 0 {
            let from = if self.valid(self.hint) { self.hint } else { 2 };
            let (mut best_length, mut start, mut seen) = (0, 0, 0);
            for (a, b) in [(from, self.clusters + 2), (2, from)] {
                let mut length = 0;
                let on = self.scan(a, b, |c, free| {
                    seen += 1;
                    if free {
                        if length == 0 {
                            start = c;
                        }
                        length += 1;
                        if length > best_length {
                            (best, best_length) = (start, length);
                        }
                    } else {
                        length = 0;
                    }
                    best_length < GOOD_RUN && (best_length == 0 || seen < LOOKED_AT)
                })?;
                if !on {
                    break;
                }
            }
        }
        if best == 0 {
            (self.full, self.free, self.info_changed) = (true, 0, true);
            return Err(Error::Full);
        }
        self.mark(best, true)?;
        self.hint = best + 1;
        Ok(best)
    }
    /// One more cluster at the end of the chain `first..=last` (0 and 0: a new chain). `row` says that the clusters follow each other and are
    /// not in the FAT, as exFAT allows; here it stops being so if they cannot.
    pub fn extend(&mut self, first: u32, last: u32, row: &mut bool) -> Result<u32, Error> {
        let c = self.allocate(last)?;
        if self.format == Format::ExFat {
            if last == 0 {
                *row = true;
            } else if *row && c != last + 1 {
                for i in first..last {
                    self.set_entry(i, i + 1)?;
                }
                *row = false;
            }
            if *row {
                return Ok(c);
            }
            self.set_entry(c, u32::MAX)?;
        }
        if last != 0 {
            self.set_entry(last, c)?;
        }
        Ok(c)
    }
    /// Gives a chain back: `count` clusters if in a row, or to the chain's end. A damaged chain is given back up to the damage.
    pub fn release(&mut self, first: u32, row: bool, count: u32) -> Result<(), Error> {
        let mut c = first;
        for _ in 0..if row { count } else { self.clusters } {
            let next = match if row { Ok(Some(c + 1)) } else { self.next(c) } {
                Ok(next) => next,
                Err(Error::Damaged) => None,
                Err(e) => return Err(e),
            };
            if !self.valid(c) || !row && self.format != Format::ExFat && self.entry(c)? == 0 {
                break;
            }
            self.mark(c, false)?;
            match next {
                Some(n) => c = n,
                None => break,
            }
        }
        Ok(())
    }

    /// Writes out everything, FAT32's count of free clusters included.
    pub fn commit(&mut self) -> Result<(), Error> {
        self.cache.flush(Kind::Directory)?;
        if self.info_changed && self.info != 0 {
            let (free, hint) = (self.free, self.hint);
            let b = self.cache.sector_mut(self.info, Fill::One, Kind::Directory)?;
            put(b, 488, free.to_le_bytes());
            put(b, 492, hint.to_le_bytes());
        }
        self.info_changed = false;
        self.cache.sync()
    }
}
