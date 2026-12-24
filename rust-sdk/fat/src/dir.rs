//! Directories: their 32-byte slots, the names made of several of them, looking up, adding, removing.
use crate::cache::{Fill, Kind, SECTOR};
use crate::name::{self, Name, Short};
use crate::table::{Fs, put, u16_at, u32_at, u64_at};
use crate::{Disk, Entry, Error, Format};

pub const READ_ONLY: u8 = 1;
const LABEL: u8 = 8;
pub const DIRECTORY: u8 = 16;
pub const ARCHIVE: u8 = 32;
const LONG: u8 = 15;

const SLOT: usize = 32;
/// The longest set of slots: 21 on FAT, 19 on exFAT.
const SET: usize = 21 * SLOT;
/// The most slots looked at in a directory: FAT's limit, and one for exFAT.
const MOST_FAT: u32 = 65536;
const MOST_EXFAT: u32 = 1 << 18;

#[derive(Clone, Copy)]
pub struct Dir {
    /// 0: the fixed root directory of FAT12 and 16.
    pub first: u32,
    pub row: bool,
    /// At most.
    pub slots: u32,
    /// exFAT: its own name, which keeps its size.
    pub own: Option<Walk>,
}

/// A slot of a directory.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Walk {
    first: u32,
    row: bool,
    slots: u32,
    index: u32,
    /// The cluster it is in; once `ended`, the last one.
    cluster: u32,
    pub ended: bool,
}
impl Walk {
    pub const NONE: Walk = Walk { first: 0, row: false, slots: 0, index: 0, cluster: 0, ended: false };
}

impl Dir {
    pub fn walk(&self) -> Walk {
        Walk { first: self.first, row: self.row, slots: self.slots, index: 0, cluster: self.first, ended: self.slots == 0 }
    }
}

/// A name that is looked for.
struct Wanted<'a> {
    upper: &'a Name,
    hash: u16,
    short: Option<[u8; 11]>,
}

/// The end of a path.
pub struct Target {
    pub dir: Dir,
    /// Empty for the root directory.
    pub name: Name,
    pub there: bool,
}

fn set_sum(set: &[u8]) -> u16 {
    set.iter().enumerate().filter(|(i, _)| *i != 2 && *i != 3).fold(0u16, |s, (_, &b)| s.rotate_right(1).wrapping_add(b as u16))
}

impl<D: Disk, const LINES: usize> Fs<D, LINES> {
    pub fn root_dir(&self) -> Dir {
        match self.format {
            Format::Fat12 | Format::Fat16 => Dir { first: 0, row: false, slots: self.root_slots, own: None },
            Format::Fat32 => Dir { first: self.root, row: false, slots: MOST_FAT, own: None },
            _ => Dir { first: self.root, row: false, slots: MOST_EXFAT, own: None },
        }
    }
    pub fn dir_of(&self, e: &Entry) -> Result<Dir, Error> {
        if !self.valid(e.first) {
            return Err(Error::Damaged);
        }
        Ok(if self.format == Format::ExFat {
            Dir { first: e.first, row: e.row, slots: (e.size / SLOT as u64).min(MOST_EXFAT as u64) as u32, own: Some(e.place) }
        } else {
            Dir { first: e.first, row: false, slots: MOST_FAT, own: None }
        })
    }

    fn slot_at(&self, w: &Walk) -> Result<(u32, usize), Error> {
        if w.ended {
            return Err(Error::Damaged);
        }
        let (sector, slot) = if w.first == 0 {
            (self.root + w.index / 16, w.index)
        } else {
            (self.sector_of(w.cluster)? + w.index / 16 % self.sectors, w.index)
        };
        Ok((sector, slot as usize % 16 * SLOT))
    }
    fn slot(&mut self, w: &Walk) -> Result<[u8; SLOT], Error> {
        let (sector, at) = self.slot_at(w)?;
        let mut s = [0; SLOT];
        s.copy_from_slice(&self.cache.sector(sector, Fill::Line)?[at..at + SLOT]);
        Ok(s)
    }
    fn step(&mut self, w: &mut Walk) -> Result<(), Error> {
        let index = w.index + 1;
        if index >= w.slots {
            w.ended = true;
            return Ok(());
        }
        if w.first != 0 && index.is_multiple_of(self.sectors * 16) {
            match if w.row { Some(w.cluster + 1) } else { self.next(w.cluster)? } {
                Some(c) => w.cluster = c,
                None => {
                    w.ended = true;
                    return Ok(());
                }
            }
        }
        w.index = index;
        Ok(())
    }

    fn write_slots(&mut self, mut place: Walk, slots: &[u8]) -> Result<(), Error> {
        for s in slots.chunks_exact(SLOT) {
            let (sector, at) = self.slot_at(&place)?;
            self.cache.sector_mut(sector, Fill::Line, Kind::Directory)?[at..at + SLOT].copy_from_slice(s);
            self.step(&mut place)?;
        }
        Ok(())
    }
    pub fn delete_slots(&mut self, mut place: Walk, count: u32) -> Result<(), Error> {
        for _ in 0..count {
            let (sector, at) = self.slot_at(&place)?;
            let b = &mut self.cache.sector_mut(sector, Fill::Line, Kind::Directory)?[at];
            *b = if self.format == Format::ExFat { *b & 0x7f } else { 0xe5 };
            self.step(&mut place)?;
        }
        Ok(())
    }

    /// Goes to the next name in a directory, and past it. False at the end.
    pub fn read_entry(&mut self, w: &mut Walk, e: &mut Entry) -> Result<bool, Error> {
        self.read_wanted(w, e, None)
    }
    fn read_wanted(&mut self, w: &mut Walk, e: &mut Entry, wanted: Option<&Wanted>) -> Result<bool, Error> {
        if self.format == Format::ExFat { self.read_exfat(w, e, wanted) } else { self.read_fat(w, e, wanted) }
    }

    fn read_fat(&mut self, w: &mut Walk, e: &mut Entry, wanted: Option<&Wanted>) -> Result<bool, Error> {
        // parts of a long name still to come (they come last first), and its short name's sum; 0 parts and `long`: all there
        let (mut parts, mut sum, mut long, mut start) = (0u8, 0u8, false, *w);
        while !w.ended {
            let here = *w;
            let s = self.slot(w)?;
            self.step(w)?;
            let attributes = s[11];
            if s[0] == 0 {
                w.ended = true;
                break;
            }
            if s[0] == 0xe5 || s[0] == b'.' {
                (parts, long) = (0, false);
            } else if attributes & 0x3f == LONG {
                let n = s[0] & 0x3f;
                if s[0] & 0x40 != 0 && (1..=20).contains(&n) {
                    (parts, sum, start) = (n, s[13], here);
                    e.name.len = 0;
                    e.name.units.fill(0);
                } else if parts == 0 || n != parts || s[13] != sum {
                    (parts, long) = (0, false);
                    continue;
                }
                for (i, at) in [1, 3, 5, 7, 9, 14, 16, 18, 20, 22, 24, 28, 30].into_iter().enumerate() {
                    if let Some(u) = e.name.units.get_mut((n as usize - 1) * 13 + i) {
                        *u = u16_at(&s, at);
                    }
                }
                parts -= 1;
                long = parts == 0;
            } else if attributes & LABEL != 0 {
                (parts, long) = (0, false);
            } else {
                let short = &s[..11];
                if long && parts == 0 && name::short_sum(short) == sum {
                    e.name.len = e.name.units.iter().position(|&u| u == 0).unwrap_or(name::LONGEST);
                } else {
                    e.name.set_short(short, s[12]);
                    start = here;
                }
                (parts, long) = (0, false);
                if let Some(wanted) = wanted {
                    let same = e.name.len == wanted.upper.len && e.name.units().iter().zip(wanted.upper.units()).all(|(&a, &b)| name::upper(a) == b);
                    if !same && wanted.short.is_none_or(|s| s != short) {
                        continue;
                    }
                }
                e.attributes = attributes;
                let high = if self.format == Format::Fat32 { u16_at(&s, 20) as u32 & 0xfff } else { 0 };
                e.first = high << 16 | u16_at(&s, 26) as u32;
                e.row = false;
                e.size = u32_at(&s, 28) as u64;
                e.valid = e.size;
                e.modified = u32_at(&s, 22);
                (e.place, e.slots) = (start, here.index - start.index + 1);
                let (sector, at) = self.slot_at(&here)?;
                e.main = (sector, at as u32);
                return Ok(true);
            }
        }
        Ok(false)
    }

    /// The slots of a set from its first; how many bytes, or 0 if they do not make a set.
    fn read_set(&mut self, mut w: Walk, set: &mut [u8; SET]) -> Result<usize, Error> {
        let mut length = SLOT;
        let mut at = 0;
        while at < length {
            if w.ended {
                return Ok(0);
            }
            let s = self.slot(&w)?;
            match at {
                0 if s[0] == 0x85 && (2..=18).contains(&s[1]) => length = (s[1] as usize + 1) * SLOT,
                SLOT if s[0] == 0xc0 => {}
                _ if at > SLOT && s[0] & 0xc0 == 0xc0 => {}
                _ => return Ok(0),
            }
            set[at..at + SLOT].copy_from_slice(&s);
            at += SLOT;
            self.step(&mut w)?;
        }
        Ok(if set_sum(&set[..length]) == u16_at(set, 2) { length } else { 0 })
    }
    fn read_exfat(&mut self, w: &mut Walk, e: &mut Entry, wanted: Option<&Wanted>) -> Result<bool, Error> {
        let mut set = [0; SET];
        while !w.ended {
            let place = *w;
            let (sector, at) = self.slot_at(w)?;
            let kind = self.cache.sector(sector, Fill::Line)?[at];
            if kind == 0 {
                w.ended = true;
                break;
            }
            let length = if kind == 0x85 { self.read_set(place, &mut set)? } else { 0 };
            for _ in 0..(length / SLOT).max(1) {
                self.step(w)?;
            }
            let units = set[35] as usize;
            if length == 0 || units == 0 || (units.div_ceil(15) + 2) * SLOT > length {
                continue;
            }
            if wanted.is_some_and(|x| x.hash != u16_at(&set, 36) || x.upper.len != units) {
                continue;
            }
            e.name.len = 0;
            for i in 0..units {
                e.name.push(u16_at(&set, (2 + i / 15) * SLOT + 2 + i % 15 * 2));
            }
            if let Some(wanted) = wanted {
                let mut upper = e.name.clone();
                self.upper(&mut upper)?;
                if upper.units() != wanted.upper.units() {
                    continue;
                }
            }
            e.attributes = set[4];
            e.size = u64_at(&set, 56);
            e.valid = u64_at(&set, 40).min(e.size);
            e.first = u32_at(&set, 52);
            e.row = set[33] & 2 != 0;
            e.modified = u32_at(&set, 12);
            (e.place, e.slots, e.main) = (place, (length / SLOT) as u32, (sector, at as u32));
            return Ok(true);
        }
        Ok(false)
    }
    /// Changes an exFAT set in place.
    pub fn edit_set(&mut self, place: Walk, change: impl FnOnce(&mut [u8])) -> Result<(), Error> {
        let mut set = [0; SET];
        let length = self.read_set(place, &mut set)?;
        if length == 0 {
            return Err(Error::Damaged);
        }
        change(&mut set[..length]);
        let sum = set_sum(&set[..length]);
        put(&mut set, 2, sum.to_le_bytes());
        self.write_slots(place, &set[..length])
    }

    /// Upper case by the volume's own table, or by ours where it has none.
    fn upper(&mut self, n: &mut Name) -> Result<(), Error> {
        let (sector, bytes) = self.capitals;
        if self.format != Format::ExFat || bytes == 0 || n.units().iter().all(|&u| u < 0x80) {
            n.units[..n.len].iter_mut().for_each(|u| *u = name::upper(*u));
            return Ok(());
        }
        let from = n.clone();
        let (mut c, mut skip) = (0u32, false);
        for at in (0..bytes as usize).step_by(2) {
            let v = u16_at(self.cache.sector(sector + (at / SECTOR) as u32, Fill::Line)?, at % SECTOR);
            if skip {
                (c, skip) = (c + v as u32, false);
            } else if v == 0xffff && bytes < 0x20000 {
                skip = true;
            } else {
                if v as u32 != c {
                    for (to, &u) in n.units.iter_mut().zip(from.units()) {
                        if u as u32 == c {
                            *to = v;
                        }
                    }
                }
                c += 1;
            }
            if c > 0xffff {
                break;
            }
        }
        Ok(())
    }

    pub fn find(&mut self, dir: &Dir, name: &Name, e: &mut Entry) -> Result<bool, Error> {
        let mut upper = name.clone();
        self.upper(&mut upper)?;
        let short = Short::of(name);
        let wanted = Wanted { hash: name::hash(upper.units()), upper: &upper, short: short.exact.then_some(short.bytes) };
        self.read_wanted(&mut dir.walk(), e, Some(&wanted))
    }

    /// Follows a path to its last name, which may not be there; `e` is what it is if it is. `avoid`: a directory it must not go through.
    pub fn resolve(&mut self, path: &str, e: &mut Entry, avoid: u32) -> Result<Target, Error> {
        if self.format == Format::None {
            return Err(Error::NoCard);
        }
        let rest = path.strip_prefix('/').ok_or(Error::BadName)?;
        let mut t = Target { dir: self.root_dir(), name: Name::EMPTY, there: true };
        for part in rest.split('/').filter(|p| !p.is_empty() && *p != ".") {
            if t.name.len > 0 {
                if !t.there || !e.is_dir() {
                    return Err(Error::NotFound);
                }
                if e.first == avoid {
                    return Err(Error::Denied);
                }
                t.dir = self.dir_of(e)?;
            }
            t.name = Name::parse(part)?;
            t.there = self.find(&t.dir, &t.name, e)?;
        }
        Ok(t)
    }
    pub fn open_dir(&mut self, path: &str, e: &mut Entry) -> Result<Dir, Error> {
        let t = self.resolve(path, e, 0)?;
        if t.name.len == 0 {
            Ok(t.dir)
        } else if t.there && e.is_dir() {
            self.dir_of(e)
        } else {
            Err(Error::NotFound)
        }
    }

    /// One more cluster for a directory, empty.
    fn grow(&mut self, dir: &mut Dir, last: u32) -> Result<(), Error> {
        let c = self.extend(dir.first, last, &mut dir.row)?;
        self.cache.zero(self.sector_of(c)?, self.sectors)?;
        if let Some(own) = dir.own {
            dir.slots += self.sectors * 16;
            let (bytes, row) = (dir.slots as u64 * SLOT as u64, dir.row);
            self.edit_set(own, |set| {
                put(set, 40, bytes.to_le_bytes());
                put(set, 56, bytes.to_le_bytes());
                set[33] = 1 | (row as u8) << 1;
            })?;
        }
        Ok(())
    }

    /// Room for `need` slots one after the other. Also which short names `short` with `~1`..`~9` are taken.
    fn find_room(&mut self, dir: &mut Dir, need: u32, short: Option<&Short>) -> Result<(Walk, u16), Error> {
        let exfat = self.format == Format::ExFat;
        let most = if exfat { MOST_EXFAT } else { MOST_FAT };
        let (mut taken, mut room, mut length, mut end) = (0u16, Walk::NONE, 0, false);
        let mut w = dir.walk();
        loop {
            if w.ended {
                // the directory is at an end without room enough
                if dir.first == 0 || w.index + 1 >= most {
                    return Err(Error::Denied);
                }
                self.grow(dir, w.cluster)?;
                (w.ended, w.slots, w.row, room.slots, room.row) = (false, dir.slots, dir.row, dir.slots, dir.row);
                self.step(&mut w)?;
                if w.ended {
                    return Err(Error::Damaged);
                }
                end = true;
                continue;
            }
            let (sector, at) = self.slot_at(&w)?;
            let s = &self.cache.sector(sector, Fill::Line)?[at..at + SLOT];
            // after the end mark nothing counts, whatever it says
            end |= s[0] == 0;
            if end || s[0] == 0xe5 && !exfat || s[0] & 0x80 == 0 && exfat {
                if length == 0 {
                    room = w;
                }
                length += 1;
                // once the end is reached there are no more short names to see
                if length >= need && (end || short.is_none()) {
                    let mut after = w;
                    self.step(&mut after)?;
                    if end && !after.ended {
                        // the end mark moves behind the new name
                        let (sector, at) = self.slot_at(&after)?;
                        if self.cache.sector(sector, Fill::Line)?[at] != 0 {
                            self.cache.sector_mut(sector, Fill::Line, Kind::Directory)?[at..at + SLOT].fill(0);
                        }
                    }
                    return Ok((room, taken));
                }
            } else {
                if length < need {
                    length = 0;
                }
                if let Some(short) = short
                    && s[11] & LABEL == 0
                {
                    for n in 1..=9 {
                        if s[..11] == short.numbered(n) {
                            taken |= 1 << n;
                        }
                    }
                }
            }
            self.step(&mut w)?;
            if w.ended && length >= need {
                return Ok((room, taken));
            }
        }
    }

    /// A new name. `record` has what goes with it: on FAT the 32 bytes of the short name's slot, on exFAT the first two slots of the set.
    pub fn add(&mut self, dir: &mut Dir, name: &Name, record: &[u8; 2 * SLOT], e: &mut Entry) -> Result<(), Error> {
        let mut set = [0; SET];
        let (place, length) = if self.format == Format::ExFat {
            let mut upper = name.clone();
            self.upper(&mut upper)?;
            let parts = name.len.div_ceil(15);
            let length = (2 + parts) * SLOT;
            set[..2 * SLOT].copy_from_slice(record);
            (set[0], set[1], set[32], set[35]) = (0x85, 1 + parts as u8, 0xc0, name.len as u8);
            put(&mut set, 36, name::hash(upper.units()).to_le_bytes());
            for (i, part) in name.units().chunks(15).enumerate() {
                let s = &mut set[(2 + i) * SLOT..];
                s[0] = 0xc1;
                part.iter().enumerate().for_each(|(j, u)| put(s, 2 + 2 * j, u.to_le_bytes()));
            }
            let sum = set_sum(&set[..length]);
            put(&mut set, 2, sum.to_le_bytes());
            (self.find_room(dir, length as u32 / 32, None)?.0, length)
        } else {
            let mut short = Short::of(name);
            let long = !short.exact || short.mixed;
            let parts = if long { name.len.div_ceil(13) } else { 0 };
            let length = (parts + 1) * SLOT;
            let place = if short.exact {
                self.find_room(dir, parts as u32 + 1, None)?.0
            } else {
                let mut tries = 0u16;
                loop {
                    let (place, taken) = self.find_room(dir, parts as u32 + 1, Some(&short))?;
                    if let Some(n) = (1..=9).find(|n| taken & 1 << n == 0) {
                        short.bytes = short.numbered(n);
                        break place;
                    }
                    tries += 1;
                    if tries > 200 {
                        return Err(Error::Denied);
                    }
                    short = short.hashed(name::hash(name.units()).wrapping_add(tries.wrapping_mul(0x9e35)));
                }
            };
            let sum = name::short_sum(&short.bytes);
            for i in 0..parts {
                let s = &mut set[(parts - 1 - i) * SLOT..][..SLOT];
                s[0] = i as u8 + 1 | if i + 1 == parts { 0x40 } else { 0 };
                (s[11], s[13]) = (LONG, sum);
                for (j, at) in [1, 3, 5, 7, 9, 14, 16, 18, 20, 22, 24, 28, 30].into_iter().enumerate() {
                    let n = i * 13 + j;
                    let u = if n < name.len { name.units[n] } else if n == name.len { 0 } else { 0xffff };
                    put(s, at, u.to_le_bytes());
                }
            }
            let s = &mut set[parts * SLOT..][..SLOT];
            s.copy_from_slice(&record[..SLOT]);
            s[..11].copy_from_slice(&short.bytes);
            s[12] = if long { 0 } else { short.case };
            (place, length)
        };
        self.write_slots(place, &set[..length])?;
        let mut w = place;
        if !self.read_entry(&mut w, e)? || e.place != place { Err(Error::Damaged) } else { Ok(()) }
    }

    /// The record of a new file or directory for [`Fs::add`].
    pub fn new_record(&self, attributes: u8, first: u32, bytes: u64) -> [u8; 2 * SLOT] {
        let mut r = [0; 2 * SLOT];
        let now = self.now().packed().to_le_bytes();
        if self.format == Format::ExFat {
            r[4] = attributes;
            for at in [8, 12, 16] {
                put(&mut r, at, now);
            }
            r[33] = if first == 0 { 1 } else { 3 };
            put(&mut r, 40, bytes.to_le_bytes());
            put(&mut r, 52, first.to_le_bytes());
            put(&mut r, 56, bytes.to_le_bytes());
        } else {
            r[11] = attributes;
            put(&mut r, 14, now);
            put(&mut r, 18, [now[2], now[3]]);
            put(&mut r, 22, now);
            put(&mut r, 20, ((first >> 16) as u16).to_le_bytes());
            put(&mut r, 26, (first as u16).to_le_bytes());
        }
        r
    }
    /// The record of a name that is there.
    pub fn record(&mut self, e: &Entry) -> Result<[u8; 2 * SLOT], Error> {
        let mut r = [0; 2 * SLOT];
        if self.format == Format::ExFat {
            let mut set = [0; SET];
            if self.read_set(e.place, &mut set)? == 0 {
                return Err(Error::Damaged);
            }
            r.copy_from_slice(&set[..2 * SLOT]);
        } else {
            let at = e.main.1 as usize;
            r[..SLOT].copy_from_slice(&self.cache.sector(e.main.0, Fill::Line)?[at..at + SLOT]);
        }
        Ok(r)
    }

    pub fn is_empty(&mut self, dir: &Dir, e: &mut Entry) -> Result<bool, Error> {
        Ok(!self.read_entry(&mut dir.walk(), e)?)
    }

    pub fn make_dir(&mut self, path: &str, e: &mut Entry) -> Result<(), Error> {
        let mut t = self.resolve(path, e, 0)?;
        if t.there {
            return Err(Error::Exists);
        }
        let mut row = false;
        let c = self.extend(0, 0, &mut row)?;
        self.cache.zero(self.sector_of(c)?, self.sectors)?;
        let record = self.new_record(DIRECTORY, c, self.cluster_bytes() as u64);
        if self.format != Format::ExFat {
            let up = if t.dir.first == self.root_dir().first { 0 } else { t.dir.first };
            let mut slots = [0; 2 * SLOT];
            slots[..SLOT].copy_from_slice(&record[..SLOT]);
            slots[SLOT..].copy_from_slice(&self.new_record(DIRECTORY, up, 0)[..SLOT]);
            slots[..11].copy_from_slice(b".          ");
            slots[SLOT..SLOT + 11].copy_from_slice(b"..         ");
            let sector = self.sector_of(c)?;
            self.cache.sector_mut(sector, Fill::Line, Kind::Directory)?[..2 * SLOT].copy_from_slice(&slots);
        }
        if let Err(problem) = self.add(&mut t.dir, &t.name, &record, e) {
            // a full directory, or a full card: the new one's cluster goes back
            self.release(c, true, 1)?;
            return Err(problem);
        }
        self.commit()
    }

    pub fn rename(&mut self, from: &str, to: &str, e: &mut Entry, busy: impl Fn(&Entry) -> bool) -> Result<(), Error> {
        let source = self.resolve(from, e, 0)?;
        if source.name.len == 0 {
            return Err(Error::Denied);
        }
        if !source.there {
            return Err(Error::NotFound);
        }
        if busy(e) {
            return Err(Error::Locked);
        }
        let (place, slots, main, is_dir, first) = (e.place, e.slots, e.main, e.is_dir(), e.first);
        let same = e.name.clone();
        let record = self.record(e)?;
        let mut target = self.resolve(to, e, if is_dir { first } else { 0 })?;
        if target.there && (target.name.len == 0 || e.main != main) {
            return Err(Error::Exists);
        }
        if target.there && target.name.units() == same.units() {
            return Ok(());
        }
        self.add(&mut target.dir, &target.name, &record, e)?;
        self.cache.flush(Kind::Directory)?;
        self.delete_slots(place, slots)?;
        if is_dir && self.format != Format::ExFat && target.dir.first != source.dir.first {
            let up = if target.dir.first == self.root_dir().first { 0 } else { target.dir.first };
            let sector = self.sector_of(first)?;
            let b = &mut self.cache.sector_mut(sector, Fill::Line, Kind::Directory)?[SLOT..2 * SLOT];
            if b[..2] == *b".." {
                put(b, 20, ((up >> 16) as u16).to_le_bytes());
                put(b, 26, (up as u16).to_le_bytes());
            }
        }
        self.commit()
    }
}
