//! The memory card: its volume (FAT12, 16, 32 or exFAT; long names, UTF-8) by the `fat` crate, on the card driver of `jt5295`.
//!
//! The card in the camera is the owner's: nothing here writes unless the program opens a file for writing, creates a directory, removes or
//! renames something, or asks for [`Card::format`]. Files and directory listings borrow the [`Card`], so it cannot be unmounted under them.
//! What is written is safe from [`File::sync`] or [`File::close`] on; the end of the program closes what is still open.
//!
//! Paths are absolute, `/PHOTOS/IMG0001.BMP`. Up to 8 files are open at once.
use alloc::{boxed::Box, string::String, vec::Vec};
use core::marker::PhantomData;
use core::sync::atomic::{AtomicBool, Ordering};
use fat::{Disk, DiskError, FileId, Listing, Volume};
use jt5295::{global::Global, println, sd, service};

pub use fat::Mode;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CardError {
    /// A [`Card`] is already mounted, or at work for the caller of the function this happens in.
    InUse,
    /// No card, or it does not answer.
    NoCard,
    /// The card holds no FAT or exFAT volume.
    NoFilesystem,
    /// The volume says things that cannot be; a computer may repair it.
    Damaged,
    NotFound,
    Exists,
    /// The path is not absolute, or holds characters a FAT name cannot have.
    BadPath,
    /// Read-only file, full directory, or a directory that is not empty.
    Denied,
    WriteProtected,
    /// The card is full.
    Full,
    /// The file is open elsewhere.
    Locked,
    NoMemory,
    /// The card failed during a transfer.
    Io,
    /// Something else, by a number of whoever says it; 18: too many open files.
    Other(u32),
}

impl From<fat::Error> for CardError {
    fn from(e: fat::Error) -> CardError {
        use fat::Error::*;
        match e {
            NoCard | Closed => CardError::NoCard,
            Io => CardError::Io,
            WriteProtected => CardError::WriteProtected,
            NoFilesystem => CardError::NoFilesystem,
            Damaged => CardError::Damaged,
            NotFound => CardError::NotFound,
            Exists => CardError::Exists,
            BadName => CardError::BadPath,
            Denied => CardError::Denied,
            Full => CardError::Full,
            Locked => CardError::Locked,
            TooMany => CardError::Other(18),
        }
    }
}

struct Sectors;

fn done(r: Result<(), sd::Error>) -> Result<(), DiskError> {
    r.map_err(|e| if e == sd::Error::NoCard { DiskError::Gone } else { DiskError::Failed })
}
impl Disk for Sectors {
    fn sectors(&self) -> u32 {
        sd::sectors()
    }
    fn read(&mut self, sector: u32, to: &mut [u8]) -> Result<(), DiskError> {
        done(sd::read(sector, to))
    }
    fn write(&mut self, sector: u32, from: &[u8]) -> Result<(), DiskError> {
        if sd::write_protected() {
            return Err(DiskError::ReadOnly);
        }
        done(sd::write(sector, from))
    }
    // Only the order matters to the file system. Who needs it on the card calls `on_card`.
    fn sync(&mut self) -> Result<(), DiskError> {
        done(sd::in_order())
    }
}

/// The volume, with 24 KB of cache.
static VOLUME: Global<Volume<Sectors, 6, 8>> = Global::new(Volume::new(Sectors));
static BUSY: AtomicBool = AtomicBool::new(false);

/// Runs `f` on the volume. The card's driver serves the program's functions while it waits: one that uses the card gets an error.
fn volume<R>(f: impl FnOnce(&mut Volume<Sectors, 6, 8>) -> Result<R, fat::Error>) -> Result<R, CardError> {
    if BUSY.load(Ordering::Relaxed) {
        return Err(CardError::InUse);
    }
    BUSY.store(true, Ordering::Relaxed);
    // SAFETY: BUSY keeps all others from it. (Not inside `with`, since those functions run meanwhile.)
    let r = f(unsafe { &mut *VOLUME.with(|v| v as *mut _) });
    BUSY.store(false, Ordering::Relaxed);
    Ok(r?)
}

/// Waits for what [`Card::write_behind`] left to be written; `r` if that was an error already.
fn on_card<T>(r: Result<T, CardError>) -> Result<T, CardError> {
    if sd::sectors() == 0 && r.is_err() {
        return r;
    }
    match sd::sync() {
        Err(sd::Error::NoCard) if r.is_ok() => Err(CardError::NoCard),
        Err(_) if r.is_ok() => Err(CardError::Io),
        _ => r,
    }
}

/// At the end of the program. A card that fails twice does not keep the camera from being turned off.
fn close_all() -> bool {
    if let Err(e) = on_card(volume(|v| v.flush())).or_else(|_| on_card(volume(|v| v.flush()))) {
        println!("apx: card: not all was written: {e:?}");
    }
    true
}

#[cfg(feature = "clock")]
fn now() -> fat::Time {
    match crate::clock::now() {
        Some(t) => fat::Time { year: t.year, month: t.month, day: t.day, hour: t.hour, minute: t.minute, second: t.second },
        None => fat::Time::DEFAULT,
    }
}

/// Mounts what the card holds; the card is started if it is not, or if it does not answer (it may be another one).
fn mount() -> Result<(), CardError> {
    service::on_close(close_all);
    #[cfg(feature = "clock")]
    volume(|v| Ok(v.set_clock(now)))?;
    if sd::sectors() != 0 {
        match volume(|v| v.mount()) {
            Err(CardError::Io | CardError::NoCard) => {}
            r => return r,
        }
    }
    sd::start().map_err(|_| CardError::NoCard)?;
    volume(|v| v.mount())
}

static MOUNTED: AtomicBool = AtomicBool::new(false);

/// How many times a written file was closed, or a name removed or changed, through this module.
#[cfg(feature = "livedisk")]
static CHANGES: core::sync::atomic::AtomicU32 = core::sync::atomic::AtomicU32::new(0);
#[cfg(feature = "livedisk")]
pub(crate) fn changes() -> u32 {
    CHANGES.load(Ordering::Relaxed)
}
/// Runs `what`, whose writes are no news for a computer that has the card as a disk (a log, say): [`crate::livedisk`]'s
/// [`Notice`](crate::livedisk::Notice) does not count them.
pub fn unnoticed<T>(what: impl FnOnce() -> T) -> T {
    #[cfg(feature = "livedisk")]
    let before = changes();
    let done = what();
    #[cfg(feature = "livedisk")]
    CHANGES.store(before, Ordering::Relaxed);
    done
}
fn changed() {
    #[cfg(feature = "livedisk")]
    CHANGES.store(CHANGES.load(Ordering::Relaxed).wrapping_add(1), Ordering::Relaxed);
}

/// The mounted card. Dropping it unmounts it; [`Card::unmount`] does so and says whether it worked.
pub struct Card(());

impl Card {
    pub fn mount() -> Result<Card, CardError> {
        if MOUNTED.load(Ordering::Relaxed) {
            return Err(CardError::InUse);
        }
        mount()?;
        MOUNTED.store(true, Ordering::Relaxed);
        Ok(Card(()))
    }
    /// Formats the card as FAT or FAT32 (by its size), which erases all on it, and mounts it. Also takes a card that does not
    /// mount. There must be no [`Card`]. Takes seconds, during which nothing else is served but by the card's driver.
    #[cfg(feature = "card-format")]
    pub fn format() -> Result<Card, CardError> {
        if MOUNTED.load(Ordering::Relaxed) {
            return Err(CardError::InUse);
        }
        sd::start().map_err(|_| CardError::NoCard)?;
        on_card(volume(|v| v.format()))?;
        mount()?;
        MOUNTED.store(true, Ordering::Relaxed);
        Ok(Card(()))
    }
    /// Writes out what is pending and lets the card go: after this it may be taken out.
    pub fn unmount(self) -> Result<(), CardError> {
        let r = on_card(volume(|v| v.unmount()));
        core::mem::forget(self);
        MOUNTED.store(false, Ordering::Relaxed);
        r
    }
    /// Unmounts for [`crate::usbdisk`]: nobody can mount until [`Card::lent_done`].
    #[cfg(feature = "usbdisk")]
    pub(crate) fn lend(self) -> Result<(), CardError> {
        on_card(volume(|v| v.unmount()))?; // on an error `self` is dropped, which frees it
        core::mem::forget(self);
        Ok(())
    }
    #[cfg(feature = "usbdisk")]
    pub(crate) fn lent_done() {
        MOUNTED.store(false, Ordering::Relaxed);
    }
    /// Writes that do not wait for the card, as long as there is room in `buffer`: they are copied there, and go to the card during
    /// [`crate::service`], which must be called often. For a film: some cards stop for a third of a second now and then. 256 KB holds one second at
    /// 230 KB/s. An error is told by a later write, or by [`File::close`], which waits for everything.
    /// `None`: writes wait again. Returns the former buffer, once all of it is on the card.
    pub fn write_behind(&self, buffer: Option<Vec<u8>>) -> Result<Option<Vec<u8>>, CardError> {
        let given = buffer.map(|b| Box::into_raw(b.into_boxed_slice()));
        // SAFETY: from `into_raw` just above; the driver has it until it is returned here.
        match sd::write_behind(given.map(|b| unsafe { &mut *b })) {
            Ok(former) => Ok(former.map(|b| Vec::from(unsafe { Box::from_raw(b) }))),
            Err(_) => {
                drop(given.map(|b| unsafe { Box::from_raw(b) }));
                Err(CardError::InUse)
            }
        }
    }
    /// Bytes written that are still to go to the card.
    pub fn behind(&self) -> usize {
        sd::behind()
    }
    /// The size of the card (not of its volume).
    pub fn bytes(&self) -> u64 {
        sd::sectors() as u64 * 512
    }
    /// Data lines in use: the three others are the printer's motor on this board.
    pub fn bus_width(&self) -> u32 {
        1
    }
    /// What is free on the volume. The first time it may have to look through the whole FAT.
    pub fn free_bytes(&self) -> Result<u64, CardError> {
        volume(|v| v.free_bytes())
    }

    pub fn open(&self, path: &str) -> Result<File<'_>, CardError> {
        self.open_with(path, Mode::Read)
    }
    pub fn open_with(&self, path: &str, mode: Mode) -> Result<File<'_>, CardError> {
        open_file(path, mode)
    }
    /// A file that keeps the card with it, for a program that writes it a piece at a time between other work:
    /// [`OwnedFile::finish`] gives the card back.
    pub fn into_file(self, path: &str, mode: Mode) -> Result<OwnedFile, (Card, CardError)> {
        match open_file(path, mode) {
            Ok(file) => Ok(OwnedFile { file, card: self }),
            Err(e) => Err((self, e)),
        }
    }
    /// The whole file. Mind the heap: it is a few tens of kilobytes.
    pub fn read(&self, path: &str) -> Result<Vec<u8>, CardError> {
        let mut f = self.open(path)?;
        let mut v = Vec::new();
        v.try_reserve_exact(usize::try_from(f.len()).map_err(|_| CardError::NoMemory)?).map_err(|_| CardError::NoMemory)?;
        v.resize(f.len() as usize, 0);
        let n = f.read(&mut v)?;
        v.truncate(n);
        Ok(v)
    }
    pub fn read_dir(&self, path: &str) -> Result<ReadDir<'_>, CardError> {
        Ok(ReadDir { listing: volume(|v| v.list(path))?, done: false, card: PhantomData })
    }
    pub fn metadata(&self, path: &str) -> Result<Entry, CardError> {
        let mut e = fat::Entry::EMPTY;
        volume(|v| v.stat(path, &mut e))?;
        Ok(Entry::from(&e))
    }
    pub fn exists(&self, path: &str) -> bool {
        self.metadata(path).is_ok()
    }
    pub fn create_dir(&self, path: &str) -> Result<(), CardError> {
        volume(|v| v.create_dir(path))
    }
    /// Removes a file, or a directory that is empty.
    pub fn remove(&self, path: &str) -> Result<(), CardError> {
        volume(|v| v.remove(path))?;
        changed();
        Ok(())
    }
    pub fn rename(&self, from: &str, to: &str) -> Result<(), CardError> {
        volume(|v| v.rename(from, to))?;
        changed();
        Ok(())
    }
}

/// The open itself; who calls decides what the file borrows.
fn open_file<'c>(path: &str, mode: Mode) -> Result<File<'c>, CardError> {
    Ok(File { id: Some(volume(|v| v.open(path, mode))?), written: false, card: PhantomData })
}

/// An open file and the card under it (see [`Card::into_file`]). Dropping it closes the file, then unmounts the card.
pub struct OwnedFile {
    // (in this order: dropped in it)
    file: File<'static>,
    card: Card,
}

impl OwnedFile {
    pub fn write(&mut self, data: &[u8]) -> Result<(), CardError> {
        self.file.write(data)
    }
    /// Closes the file and says whether that worked.
    pub fn finish(self) -> (Card, Result<(), CardError>) {
        let r = self.file.close();
        (self.card, r)
    }
}

impl Drop for Card {
    fn drop(&mut self) {
        let _ = on_card(volume(|v| v.unmount()));
        MOUNTED.store(false, Ordering::Relaxed);
    }
}

/// Before a print: no write left open on the card, so nothing talks to it while the head heats.
#[cfg(feature = "printer")]
pub(crate) fn settle() {
    if sd::sectors() != 0 {
        let _ = sd::sync();
    }
}

/// An open file. Dropping it closes it; [`File::close`] does so and says whether the last writes reached the card.
pub struct File<'c> {
    /// `None` once closed.
    id: Option<FileId>,
    written: bool,
    card: PhantomData<&'c Card>,
}

impl File<'_> {
    fn id(&self) -> Result<FileId, fat::Error> {
        self.id.ok_or(fat::Error::Closed)
    }
    /// Reads until `out` is full or the file ends; returns the bytes read. Whole sectors go straight to `out`, the fastest way if it is
    /// aligned to 16 bytes and `position` to 512.
    pub fn read(&mut self, out: &mut [u8]) -> Result<usize, CardError> {
        volume(|v| v.read(self.id()?, out))
    }
    /// Writes all of `data`, or what there is room for and fails with [`CardError::Full`].
    pub fn write(&mut self, data: &[u8]) -> Result<(), CardError> {
        self.written = true;
        volume(|v| v.write(self.id()?, data))
    }
    /// Moves to `position` bytes from the start. Past the end, a file open for writing grows (as far as there is room, see
    /// [`File::position`]); one open for reading stops at its end.
    pub fn seek(&mut self, position: u64) -> Result<(), CardError> {
        volume(|v| v.seek(self.id()?, position))
    }
    pub fn position(&self) -> u64 {
        volume(|v| Ok(v.position(self.id()?))).unwrap_or(0)
    }
    pub fn len(&self) -> u64 {
        volume(|v| Ok(v.len(self.id()?))).unwrap_or(0)
    }
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }
    /// Cuts the file at the present position.
    pub fn truncate(&mut self) -> Result<(), CardError> {
        self.written = true;
        volume(|v| v.truncate(self.id()?))
    }
    /// Writes out what is pending, the directory entry included. With [`Card::write_behind`] it does not wait for the card: what is written later cannot
    /// reach it before this, which is what a file needs to survive a power cut.
    pub fn sync(&mut self) -> Result<(), CardError> {
        volume(|v| v.sync(self.id()?))
    }
    pub fn close(mut self) -> Result<(), CardError> {
        self.close_now()
    }
    fn close_now(&mut self) -> Result<(), CardError> {
        let Some(id) = self.id.take() else { return Ok(()) };
        let mut closed = volume(|v| v.close(id));
        if self.written {
            closed = on_card(closed);
            changed();
        }
        closed
    }
}

impl core::fmt::Write for File<'_> {
    fn write_str(&mut self, s: &str) -> core::fmt::Result {
        self.write(s.as_bytes()).map_err(|_| core::fmt::Error)
    }
}

impl Drop for File<'_> {
    fn drop(&mut self) {
        let _ = self.close_now();
    }
}

/// One name in a directory.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Entry {
    pub name: String,
    pub size: u64,
    pub is_dir: bool,
}

impl Entry {
    fn from(e: &fat::Entry) -> Entry {
        Entry { name: e.name().collect(), size: e.size(), is_dir: e.is_dir() }
    }
}

/// The entries of a directory, in the card's order.
pub struct ReadDir<'c> {
    listing: Listing,
    done: bool,
    card: PhantomData<&'c Card>,
}

impl Iterator for ReadDir<'_> {
    type Item = Result<Entry, CardError>;
    fn next(&mut self) -> Option<Self::Item> {
        if self.done {
            return None;
        }
        let mut e = fat::Entry::EMPTY;
        let r = volume(|v| v.next(&mut self.listing, &mut e));
        self.done = !matches!(r, Ok(true));
        match r {
            Ok(true) => Some(Ok(Entry::from(&e))),
            Ok(false) => None,
            Err(e) => Some(Err(e)),
        }
    }
}
