//! Open files.
use crate::cache::{Fill, Kind, SECTOR};
use crate::dir::{ARCHIVE, Walk};
use crate::table::{Fs, put};
use crate::{Disk, Entry, Error, Format};

const UNKNOWN: u32 = u32::MAX;
const RUNS: usize = 16;

/// Where a file's clusters are, as far as they have been seen: rows of them, in order, with gaps. When there are too many every second row is
/// forgotten, so that there is always one not far before any cluster.
#[derive(Clone, Copy)]
struct Runs {
    /// (its number in the file, the cluster, how many follow)
    list: [(u32, u32, u32); RUNS],
    count: usize,
}
impl Runs {
    const EMPTY: Runs = Runs { list: [(0, 0, 0); RUNS], count: 0 };
    /// The number of rows that start at `at` or before.
    fn upto(&self, at: u32) -> usize {
        self.list[..self.count].partition_point(|r| r.0 <= at)
    }
    /// Cluster number `at` of the file, which is in no row.
    fn add(&mut self, at: u32, cluster: u32) {
        let mut k = self.upto(at);
        if k > 0 {
            let r = &mut self.list[k - 1];
            if r.0 + r.2 == at && r.1 + r.2 == cluster {
                r.2 += 1;
                return;
            }
        }
        if self.count == RUNS {
            self.count = RUNS / 2;
            for i in 0..RUNS / 2 {
                self.list[i] = self.list[2 * i];
            }
            k = self.upto(at);
        }
        self.list.copy_within(k..self.count, k + 1);
        self.list[k] = (at, cluster, 1);
        self.count += 1;
    }
    fn cut(&mut self, keep: u32) {
        while self.count > 0 && self.list[self.count - 1].0 >= keep {
            self.count -= 1;
        }
        if self.count > 0 {
            let r = &mut self.list[self.count - 1];
            r.2 = r.2.min(keep - r.0);
        }
    }
}

#[derive(Clone, Copy)]
pub struct Open {
    /// Counts the uses of this place in the table; odd while it is in use.
    pub turn: u32,
    pub writes: bool,
    /// Its name's slots do not say yet what is here.
    changed: bool,
    place: Walk,
    /// Sector and offset of its name's main slot, which is what tells files apart.
    pub main: (u32, u32),
    first: u32,
    /// exFAT: its clusters follow each other and are not in the FAT.
    row: bool,
    pub size: u64,
    /// exFAT: bytes that have been written; from there to `size` it reads as zeros.
    valid: u64,
    pub at: u64,
    /// Its clusters and the last of them, once known.
    count: u32,
    last: u32,
    runs: Runs,
}
impl Open {
    pub const CLOSED: Open = Open {
        turn: 0,
        writes: false,
        changed: false,
        place: Walk::NONE,
        main: (0, 0),
        first: 0,
        row: false,
        size: 0,
        valid: 0,
        at: 0,
        count: 0,
        last: 0,
        runs: Runs::EMPTY,
    };
}

impl<D: Disk, const LINES: usize> Fs<D, LINES> {
    /// The size and first cluster of a file make sense.
    fn check(&self, e: &Entry) -> Result<(), Error> {
        let most = self.clusters as u64 * self.cluster_bytes() as u64;
        let ok = if e.first == 0 {
            e.size == 0
        } else {
            self.valid(e.first) && e.size <= most && (!e.row || e.first - 2 + self.clusters_of(e.size) <= self.clusters)
        };
        if ok { Ok(()) } else { Err(Error::Damaged) }
    }
    pub fn open_entry(&mut self, e: &Entry, writes: bool, turn: u32) -> Result<Open, Error> {
        self.check(e)?;
        let (count, last) = match e.first {
            0 => (0, 0),
            first if e.row && e.size > 0 => (self.clusters_of(e.size), first + self.clusters_of(e.size) - 1),
            _ => (UNKNOWN, 0),
        };
        // (an empty file with a cluster in no chain: that cluster is all)
        let (count, last) = if e.row && e.size == 0 && e.first != 0 { (1, e.first) } else { (count, last) };
        Ok(Open { turn, writes, place: e.place, main: e.main, first: e.first, row: e.row, size: e.size, valid: e.valid, count, last, ..Open::CLOSED })
    }
    /// Empties a file that is there.
    pub fn empty(&mut self, e: &mut Entry) -> Result<(), Error> {
        let (first, row, count) = (e.first, e.row, self.clusters_of(e.size));
        (e.first, e.size, e.valid, e.row) = (0, 0, 0, false);
        let mut f = Open { changed: true, ..self.open_entry(e, true, 0)? };
        self.save(&mut f)?;
        if first != 0 {
            self.cache.flush(Kind::Directory)?;
            self.release(first, row, count)?;
        }
        Ok(())
    }

    /// Cluster number `at` of the file, and how many, up to `want`, follow it.
    fn run(&mut self, f: &mut Open, at: u32, want: u32) -> Result<(u32, u32), Error> {
        if f.row {
            return if at < f.count { Ok((f.first + at, want.min(f.count - at))) } else { Err(Error::Damaged) };
        }
        if f.runs.count == 0 {
            f.runs.add(0, f.first);
        }
        loop {
            // the last row before it, gone on with as far as needed
            let k = f.runs.upto(at);
            let r = f.runs.list[k - 1];
            let (end, limit) = (r.0 + r.2, if k < f.runs.count { f.runs.list[k].0 } else { UNKNOWN });
            if at < end && (end - at >= want || end == limit) {
                return Ok((r.1 + at - r.0, want.min(end - at)));
            }
            match self.next(r.1 + r.2 - 1) {
                Ok(Some(c)) if at < end && c != r.1 + r.2 => return Ok((r.1 + at - r.0, end - at)),
                Ok(Some(c)) => f.runs.add(end, c),
                _ if at < end => return Ok((r.1 + at - r.0, end - at)),
                Ok(None) => return Err(Error::Damaged),
                Err(e) => return Err(e),
            }
            if end > self.clusters {
                return Err(Error::Damaged);
            }
        }
    }

    /// Finds the end of the chain.
    fn find_end(&mut self, f: &mut Open) -> Result<(), Error> {
        if f.count != UNKNOWN {
            return Ok(());
        }
        let (mut at, mut last) = match f.runs.count {
            0 => (0, f.first),
            n => (f.runs.list[n - 1].0 + f.runs.list[n - 1].2 - 1, f.runs.list[n - 1].1 + f.runs.list[n - 1].2 - 1),
        };
        if f.runs.count == 0 {
            f.runs.add(0, f.first);
        }
        while let Some(c) = self.next(last)? {
            (at, last) = (at + 1, c);
            if at >= self.clusters {
                return Err(Error::Damaged);
            }
            f.runs.add(at, c);
        }
        (f.count, f.last) = (at + 1, last);
        Ok(())
    }
    /// Makes the file's clusters reach `end` bytes; how far they do, less if the volume is full.
    fn reach(&mut self, f: &mut Open, end: u64) -> Result<u64, Error> {
        if end <= f.size {
            return Ok(end);
        }
        let need = self.clusters_of(end);
        self.find_end(f)?;
        while f.count < need {
            let row = f.row;
            match self.extend(f.first, f.last, &mut f.row) {
                Ok(c) => {
                    if row && !f.row {
                        f.runs = Runs::EMPTY;
                        f.runs.list[0] = (0, f.first, f.count);
                        f.runs.count = 1;
                    }
                    if f.count == 0 {
                        f.first = c;
                    }
                    if !f.row {
                        f.runs.add(f.count, c);
                    }
                    (f.count, f.last, f.changed) = (f.count + 1, c, true);
                }
                Err(Error::Full) => break,
                Err(e) => return Err(e),
            }
        }
        Ok(end.min(f.count as u64 * self.cluster_bytes() as u64))
    }

    /// The disk's sector for the file's position, the offset in it, and how many bytes follow there, up to `want`.
    fn locate(&mut self, f: &mut Open, at: u64, want: usize) -> Result<(u32, usize, usize), Error> {
        let bytes = self.cluster_bytes() as u64;
        let within = (at % bytes) as u32;
        let (c, count) = self.run(f, (at / bytes) as u32, self.clusters_of(within as u64 + want as u64))?;
        self.sector_of(c + count - 1)?;
        let there = count as u64 * bytes - within as u64;
        Ok((self.sector_of(c)? + within / SECTOR as u32, within as usize % SECTOR, there.min(want as u64) as usize))
    }

    pub fn read(&mut self, f: &mut Open, out: &mut [u8]) -> Result<usize, Error> {
        let n = (f.size.saturating_sub(f.at)).min(out.len() as u64) as usize;
        let mut done = 0;
        while done < n {
            let out = &mut out[done..n];
            if f.at >= f.valid {
                out.fill(0);
                f.at += out.len() as u64;
                break;
            }
            let want = (f.valid - f.at).min(out.len() as u64) as usize;
            let (sector, skip, there) = self.locate(f, f.at, want)?;
            let n = if skip == 0 && there >= SECTOR {
                let n = there / SECTOR * SECTOR;
                self.cache.read(sector, &mut out[..n])?;
                n
            } else {
                let n = there.min(SECTOR - skip);
                out[..n].copy_from_slice(&self.cache.sector(sector, Fill::One)?[skip..skip + n]);
                n
            };
            done += n;
            f.at += n as u64;
        }
        Ok(n)
    }

    fn largest(&self) -> u64 {
        if self.format == Format::ExFat { u64::MAX } else { u32::MAX as u64 }
    }
    /// Puts `length` bytes at `at`, where the file has clusters: `data`, or zeros.
    fn put_bytes(&mut self, f: &mut Open, mut at: u64, data: Option<&[u8]>, length: u64) -> Result<(), Error> {
        let mut done = 0u64;
        while done < length {
            let want = (length - done).min(1 << 24) as usize;
            let (sector, skip, there) = self.locate(f, at, want)?;
            let n = match data {
                Some(data) if skip == 0 && there >= SECTOR => {
                    let n = there / SECTOR * SECTOR;
                    self.cache.write(sector, &data[done as usize..done as usize + n])?;
                    n
                }
                _ => {
                    let n = there.min(SECTOR - skip);
                    let fill = if at - skip as u64 >= f.valid { Fill::Zero } else { Fill::One };
                    let to = &mut self.cache.sector_mut(sector, fill, Kind::Data)?[skip..skip + n];
                    match data {
                        Some(data) => to.copy_from_slice(&data[done as usize..done as usize + n]),
                        None => to.fill(0),
                    }
                    n
                }
            };
            done += n as u64;
            at += n as u64;
            f.changed = true;
            f.valid = f.valid.max(at);
            f.size = f.size.max(at);
        }
        Ok(())
    }
    /// Writes what there is room for; [`Error::Full`] if that is not all.
    pub fn write(&mut self, f: &mut Open, data: &[u8]) -> Result<(), Error> {
        let end = (f.at + data.len() as u64).min(self.largest());
        let end = self.reach(f, end)?;
        let n = end.saturating_sub(f.at);
        if n > 0 && f.at > f.valid {
            self.put_bytes(f, f.valid, None, f.at - f.valid)?;
        }
        let from = f.at;
        self.put_bytes(f, from, Some(data), n)?;
        f.at = from + n;
        if n < data.len() as u64 { Err(Error::Full) } else { Ok(()) }
    }
    pub fn seek(&mut self, f: &mut Open, to: u64) -> Result<(), Error> {
        if to > f.size {
            if !f.writes {
                f.at = f.size;
                return Ok(());
            }
            let end = self.reach(f, to.min(self.largest()))?;
            f.at = end.max(f.size);
            f.changed = true;
            f.size = f.at;
            if self.format != Format::ExFat {
                f.valid = f.size;
            }
        } else {
            f.at = to;
        }
        Ok(())
    }
    pub fn truncate(&mut self, f: &mut Open) -> Result<(), Error> {
        if f.at < f.size {
            self.find_end(f)?;
            f.size = f.at;
            f.valid = f.valid.min(f.at);
            f.changed = true;
            self.save(f)?;
        }
        Ok(())
    }

    /// Brings the file's name up to date, and gives back the clusters past its end.
    pub fn save(&mut self, f: &mut Open) -> Result<(), Error> {
        if !f.changed {
            return Ok(());
        }
        let keep = self.clusters_of(f.size);
        let first = if keep == 0 { 0 } else { f.first };
        let now = self.now().packed().to_le_bytes();
        if self.format == Format::ExFat {
            let (size, valid, row) = (f.size, f.valid, f.row && first != 0);
            self.edit_set(f.place, |set| {
                set[4] |= ARCHIVE;
                put(set, 12, now);
                put(set, 16, now);
                (set[21], set[23], set[24]) = (0, 0, 0);
                set[33] = 1 | (row as u8) << 1;
                put(set, 40, valid.to_le_bytes());
                put(set, 52, first.to_le_bytes());
                put(set, 56, size.to_le_bytes());
            })?;
        } else {
            let (sector, at) = f.main;
            let s = &mut self.cache.sector_mut(sector, Fill::Line, Kind::Directory)?[at as usize..at as usize + 32];
            s[11] |= ARCHIVE;
            put(s, 18, [now[2], now[3]]);
            put(s, 22, now);
            put(s, 20, ((first >> 16) as u16).to_le_bytes());
            put(s, 26, (first as u16).to_le_bytes());
            put(s, 28, (f.size as u32).to_le_bytes());
        }
        if f.count != UNKNOWN && f.count > keep {
            self.cache.flush(Kind::Directory)?;
            if f.row || keep == 0 {
                self.release(f.first + keep, f.row, f.count - keep)?;
                f.last = if keep == 0 { 0 } else { f.first + keep - 1 };
            } else {
                let (last, _) = self.run(f, keep - 1, 1)?;
                if let Some(rest) = self.next(last)? {
                    self.set_entry(last, u32::MAX)?;
                    self.release(rest, false, 0)?;
                }
                f.last = last;
            }
            (f.first, f.count) = (first, keep);
            f.runs.cut(keep);
        }
        f.changed = false;
        Ok(())
    }
}
