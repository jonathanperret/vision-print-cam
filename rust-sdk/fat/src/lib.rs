//! FAT12, FAT16, FAT32 and exFAT volumes, read and written: long names (UTF-8 outside, any case found), several files open at once.
//! No heap and no panics: a [`Volume`] has all its memory in itself, so that it can be a `static`, and is all zeros until mounted.
//!
//! What a program writes is in the cache until [`Volume::sync`], [`Volume::close`] or [`Volume::flush`], in an order that keeps the volume sound if
//! the power goes: data, then the clusters taken, then the names; names first when something is removed. Whole sectors go straight between the
//! disk and the caller's buffer, all that lie in a row in one call.
#![no_std]

mod cache;
mod dir;
mod file;
mod format;
mod mount;
mod name;
mod table;

use dir::{Dir, READ_ONLY, Walk};
use file::Open;
use name::Name;
use table::Fs;

/// Sectors of 512 bytes. The buffers are whole sectors.
pub trait Disk {
    /// 0 if there is no disk.
    fn sectors(&self) -> u32;
    fn read(&mut self, sector: u32, to: &mut [u8]) -> Result<(), DiskError>;
    fn write(&mut self, sector: u32, from: &[u8]) -> Result<(), DiskError>;
    /// Returns when all that was written is there to stay.
    fn sync(&mut self) -> Result<(), DiskError>;
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DiskError {
    Gone,
    Failed,
    ReadOnly,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Error {
    /// No disk, or nothing mounted.
    NoCard,
    Io,
    WriteProtected,
    NoFilesystem,
    /// The volume says things that cannot be.
    Damaged,
    NotFound,
    Exists,
    /// Not absolute, or with characters or a length that names cannot have.
    BadName,
    /// Read-only, not empty, a directory in the place of a file, or a directory that takes no more names.
    Denied,
    Full,
    /// Open elsewhere: a file is open for reading any number of times, or once for writing.
    Locked,
    /// Too many open files.
    TooMany,
    /// The file is not open any more: the volume was mounted again.
    Closed,
}
impl From<DiskError> for Error {
    fn from(e: DiskError) -> Error {
        match e {
            DiskError::Gone => Error::NoCard,
            DiskError::Failed => Error::Io,
            DiskError::ReadOnly => Error::WriteProtected,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Format {
    None,
    Fat12,
    Fat16,
    Fat32,
    ExFat,
}

/// Local time, 1980 to 2107.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Time {
    pub year: u16,
    pub month: u8,
    pub day: u8,
    pub hour: u8,
    pub minute: u8,
    pub second: u8,
}
impl Time {
    pub const DEFAULT: Time = Time { year: 2026, month: 1, day: 1, hour: 0, minute: 0, second: 0 };
    /// As both file systems keep it, to 2 seconds.
    fn packed(self) -> u32 {
        (self.year.clamp(1980, 2107) as u32 - 1980) << 25 | (self.month as u32 & 15) << 21 | (self.day as u32 & 31) << 16
            | (self.hour as u32 & 31) << 11 | (self.minute as u32 & 63) << 5 | self.second as u32 / 2 & 31
    }
    fn unpacked(v: u32) -> Time {
        let part = |at: u32, bits: u32| (v >> at & ((1 << bits) - 1)) as u8;
        Time { year: 1980 + (v >> 25) as u16, month: part(21, 4), day: part(16, 5), hour: part(11, 5), minute: part(5, 6), second: part(0, 5) * 2 }
    }
}

/// How [`Volume::open`] opens a file.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    /// Reading only.
    Read,
    /// Reading and writing a file that exists.
    Edit,
    /// Writing (and reading back) a new file; fails if the name exists.
    CreateNew,
    /// Writing (and reading back), emptying the file if it exists.
    Replace,
    /// Writing at the end, creating the file if needed.
    Append,
}

/// A name in a directory. About 600 bytes.
#[derive(Clone)]
pub struct Entry {
    name: Name,
    attributes: u8,
    first: u32,
    row: bool,
    size: u64,
    valid: u64,
    modified: u32,
    place: Walk,
    slots: u32,
    main: (u32, u32),
}
impl Entry {
    pub const EMPTY: Entry =
        Entry { name: Name::EMPTY, attributes: 0, first: 0, row: false, size: 0, valid: 0, modified: 0, place: Walk::NONE, slots: 0, main: (0, 0) };
    /// The name, to be collected in a `String` or compared.
    pub fn name(&self) -> impl Iterator<Item = char> + '_ {
        self.name.chars()
    }
    pub fn is_dir(&self) -> bool {
        self.attributes & dir::DIRECTORY != 0
    }
    pub fn is_read_only(&self) -> bool {
        self.attributes & READ_ONLY != 0
    }
    /// Hidden files, and the system's.
    pub fn is_hidden(&self) -> bool {
        self.attributes & 6 != 0
    }
    /// 0 for a directory.
    pub fn size(&self) -> u64 {
        if self.is_dir() { 0 } else { self.size }
    }
    pub fn modified(&self) -> Time {
        Time::unpacked(self.modified)
    }
}

/// Where a listing has got to; see [`Volume::list`].
#[derive(Clone, Copy)]
pub struct Listing(Walk);

/// An open file. It is only a number: [`Volume::close`] it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FileId {
    index: u8,
    turn: u32,
}

/// A volume with a cache of `LINES` times 4 KB (3 at least) and room for `FILES` open files.
pub struct Volume<D, const LINES: usize = 6, const FILES: usize = 8> {
    fs: Fs<D, LINES>,
    files: [Open; FILES],
}

impl<D: Disk, const LINES: usize, const FILES: usize> Volume<D, LINES, FILES> {
    pub const fn new(disk: D) -> Self {
        Volume { fs: Fs::new(disk), files: [Open::CLOSED; FILES] }
    }
    /// Where the times of the files come from; [`Time::DEFAULT`] without.
    pub fn set_clock(&mut self, clock: fn() -> Time) {
        self.fs.clock = Some(clock);
    }
    pub fn disk(&mut self) -> &mut D {
        &mut self.fs.cache.disk
    }

    /// Reads what the volume is. What was mounted before is forgotten, unwritten changes included, and its files are closed.
    pub fn mount(&mut self) -> Result<(), Error> {
        self.forget();
        self.fs.mount()
    }
    /// Writes everything and lets go of the volume, which is unmounted even if that fails.
    pub fn unmount(&mut self) -> Result<(), Error> {
        let r = self.flush();
        self.forget();
        r
    }
    fn forget(&mut self) {
        self.files.iter_mut().for_each(|f| f.turn = f.turn.next_multiple_of(2));
        self.fs.format = Format::None;
        self.fs.cache.reset();
    }
    /// Makes one partition with an empty FAT volume, FAT32 above 2 GB, on the whole disk; it is not mounted.
    pub fn format(&mut self) -> Result<(), Error> {
        self.forget();
        self.fs.format()
    }
    /// Writes everything, the sizes of the open files included.
    pub fn flush(&mut self) -> Result<(), Error> {
        if self.fs.format == Format::None {
            return Ok(());
        }
        for f in self.files.iter_mut().filter(|f| f.turn & 1 != 0) {
            self.fs.save(f)?;
        }
        self.fs.commit()
    }

    /// [`Format::None`] if it is not mounted.
    pub fn kind(&self) -> Format {
        self.fs.format
    }
    pub fn cluster_bytes(&self) -> u32 {
        self.fs.cluster_bytes()
    }
    pub fn total_bytes(&self) -> u64 {
        self.fs.clusters as u64 * self.fs.cluster_bytes() as u64
    }
    /// The first time it may have to look through the whole FAT.
    pub fn free_bytes(&mut self) -> Result<u64, Error> {
        self.mounted()?;
        Ok(self.fs.count_free()? as u64 * self.fs.cluster_bytes() as u64)
    }
    fn mounted(&self) -> Result<(), Error> {
        if self.fs.format == Format::None { Err(Error::NoCard) } else { Ok(()) }
    }

    fn busy(files: &[Open], e: &Entry, writes: bool) -> bool {
        files.iter().any(|f| f.turn & 1 != 0 && f.main == e.main && (writes || f.writes))
    }

    pub fn open(&mut self, path: &str, mode: Mode) -> Result<FileId, Error> {
        let fs = &mut self.fs;
        let mut e = Entry::EMPTY;
        let mut t = fs.resolve(path, &mut e, 0)?;
        let writes = mode != Mode::Read;
        if t.name.len == 0 {
            return Err(if writes { Error::Denied } else { Error::NotFound });
        }
        let index = self.files.iter().position(|f| f.turn & 1 == 0).ok_or(Error::TooMany)?;
        if t.there {
            if mode == Mode::CreateNew {
                return Err(Error::Exists);
            }
            if e.is_dir() {
                return Err(if writes { Error::Denied } else { Error::NotFound });
            }
            if writes && e.is_read_only() {
                return Err(Error::Denied);
            }
            if Self::busy(&self.files, &e, writes) {
                return Err(Error::Locked);
            }
            if mode == Mode::Replace {
                fs.empty(&mut e)?;
            }
        } else if matches!(mode, Mode::Read | Mode::Edit) {
            return Err(Error::NotFound);
        } else {
            let record = fs.new_record(dir::ARCHIVE, 0, 0);
            fs.add(&mut t.dir, &t.name, &record, &mut e)?;
        }
        let turn = self.files[index].turn.wrapping_add(1);
        self.files[index] = fs.open_entry(&e, writes, turn)?;
        if mode == Mode::Append {
            self.files[index].at = e.size;
        }
        Ok(FileId { index: index as u8, turn })
    }
    fn file(&mut self, id: FileId) -> Result<(&mut Fs<D, LINES>, &mut Open), Error> {
        match self.files.get_mut(id.index as usize) {
            Some(f) if f.turn == id.turn => Ok((&mut self.fs, f)),
            _ => Err(Error::Closed),
        }
    }
    fn file_to_write(&mut self, id: FileId) -> Result<(&mut Fs<D, LINES>, &mut Open), Error> {
        let (fs, f) = self.file(id)?;
        if f.writes { Ok((fs, f)) } else { Err(Error::Denied) }
    }

    /// Until `to` is full or the file ends; the bytes read. Whole sectors into a buffer that suits the disk go without a copy.
    pub fn read(&mut self, id: FileId, to: &mut [u8]) -> Result<usize, Error> {
        let (fs, f) = self.file(id)?;
        fs.read(f, to)
    }
    /// All of it; if there is no room for that, what there is room for, and [`Error::Full`]. FAT files end at 4 GB.
    pub fn write(&mut self, id: FileId, from: &[u8]) -> Result<(), Error> {
        let (fs, f) = self.file_to_write(id)?;
        fs.write(f, from)
    }
    /// Past the end, a file open for writing grows as far as there is room, one open for reading stops at its end. What is in the part gained is
    /// what the card had there on FAT, and zeros on exFAT.
    pub fn seek(&mut self, id: FileId, to: u64) -> Result<(), Error> {
        let (fs, f) = self.file(id)?;
        fs.seek(f, to)
    }
    /// Cuts the file at the present position.
    pub fn truncate(&mut self, id: FileId) -> Result<(), Error> {
        let (fs, f) = self.file_to_write(id)?;
        fs.truncate(f)
    }
    /// 0 for a file that is closed.
    pub fn position(&self, id: FileId) -> u64 {
        self.files.get(id.index as usize).filter(|f| f.turn == id.turn).map_or(0, |f| f.at)
    }
    pub fn len(&self, id: FileId) -> u64 {
        self.files.get(id.index as usize).filter(|f| f.turn == id.turn).map_or(0, |f| f.size)
    }
    /// Writes everything out, this file's size included.
    pub fn sync(&mut self, id: FileId) -> Result<(), Error> {
        let (fs, f) = self.file(id)?;
        if f.writes {
            fs.save(f)?;
            fs.commit()?;
        }
        Ok(())
    }
    /// It is closed even if its last changes cannot be written.
    pub fn close(&mut self, id: FileId) -> Result<(), Error> {
        let r = self.sync(id);
        if let Ok((_, f)) = self.file(id) {
            f.turn = f.turn.wrapping_add(1);
        }
        r
    }

    /// The names of a directory, in the volume's order: [`Volume::next`] gives them.
    pub fn list(&mut self, path: &str) -> Result<Listing, Error> {
        let mut e = Entry::EMPTY;
        Ok(Listing(self.fs.open_dir(path, &mut e)?.walk()))
    }
    /// False at the end.
    pub fn next(&mut self, listing: &mut Listing, entry: &mut Entry) -> Result<bool, Error> {
        self.mounted()?;
        self.fs.read_entry(&mut listing.0, entry)
    }
    /// What a path is. The root directory has no name.
    pub fn stat(&mut self, path: &str, entry: &mut Entry) -> Result<(), Error> {
        let t = self.fs.resolve(path, entry, 0)?;
        if t.name.len == 0 {
            *entry = Entry { attributes: dir::DIRECTORY, ..Entry::EMPTY };
        }
        if t.there { Ok(()) } else { Err(Error::NotFound) }
    }
    pub fn create_dir(&mut self, path: &str) -> Result<(), Error> {
        let mut e = Entry::EMPTY;
        self.fs.make_dir(path, &mut e)
    }
    /// A file that is not open, or an empty directory.
    pub fn remove(&mut self, path: &str) -> Result<(), Error> {
        let (fs, mut e) = (&mut self.fs, Entry::EMPTY);
        let t = fs.resolve(path, &mut e, 0)?;
        if t.name.len == 0 || t.there && e.is_read_only() {
            return Err(Error::Denied);
        }
        if !t.there {
            return Err(Error::NotFound);
        }
        if Self::busy(&self.files, &e, true) {
            return Err(Error::Locked);
        }
        let (place, slots, first, row, count) = (e.place, e.slots, e.first, e.row, fs.clusters_of(e.size));
        if e.is_dir() {
            let dir: Dir = fs.dir_of(&e)?;
            if !fs.is_empty(&dir, &mut e)? {
                return Err(Error::Denied);
            }
        }
        fs.delete_slots(place, slots)?;
        fs.cache.flush(cache::Kind::Directory)?;
        if first != 0 {
            fs.release(first, row, count)?;
        }
        fs.commit()
    }
    /// Also from one directory to another. The new name must be free, but may be the old one with other capitals.
    pub fn rename(&mut self, from: &str, to: &str) -> Result<(), Error> {
        let (files, mut e) = (&self.files, Entry::EMPTY);
        self.fs.rename(from, to, &mut e, |e| Self::busy(files, e, true))
    }
}
