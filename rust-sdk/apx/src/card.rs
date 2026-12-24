//! The memory card, through the SDK's one-bit SD driver and FatFs (FAT12/16/32, exFAT; long names, UTF-8).
//!
//! The card in the camera is the owner's: nothing here writes unless the program opens a file for writing, creates a directory or
//! removes something, and there is no way to format. One data line only: the three others are the printer's motor on this board.
//! Files and directory listings borrow the [`Card`], so it cannot be unmounted under them.
//!
//! Paths are absolute, `/PHOTOS/IMG0001.BMP`.
use crate::sys::card as sys;
use alloc::{boxed::Box, string::String, vec::Vec};
use core::marker::PhantomData;
use core::mem::MaybeUninit;
use core::sync::atomic::{AtomicBool, Ordering};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CardError {
    /// A [`Card`] is already mounted.
    InUse,
    /// No card, or it does not answer.
    NoCard,
    /// The card holds no FAT or exFAT volume.
    NoFilesystem,
    NotFound,
    Exists,
    /// The path is not absolute, or holds characters a FAT name cannot have.
    BadPath,
    /// Read-only file, full or missing directory entry space, or a directory that is not empty.
    Denied,
    WriteProtected,
    /// The card is full.
    Full,
    /// The file is open elsewhere.
    Locked,
    NoMemory,
    /// The card failed during a transfer.
    Io,
    /// Another FatFs result code.
    Other(u32),
}

#[allow(non_upper_case_globals)]
fn check(r: sys::FRESULT) -> Result<(), CardError> {
    use sys::*;
    Err(match r {
        FRESULT_FR_OK => return Ok(()),
        FRESULT_FR_DISK_ERR | FRESULT_FR_TIMEOUT => CardError::Io,
        FRESULT_FR_NOT_READY => CardError::NoCard,
        FRESULT_FR_NO_FILE | FRESULT_FR_NO_PATH => CardError::NotFound,
        FRESULT_FR_INVALID_NAME => CardError::BadPath,
        FRESULT_FR_DENIED => CardError::Denied,
        FRESULT_FR_EXIST => CardError::Exists,
        FRESULT_FR_WRITE_PROTECTED => CardError::WriteProtected,
        FRESULT_FR_NO_FILESYSTEM => CardError::NoFilesystem,
        FRESULT_FR_LOCKED => CardError::Locked,
        FRESULT_FR_NOT_ENOUGH_CORE => CardError::NoMemory,
        other => CardError::Other(other),
    })
}

/// FatFs's form of a path: `0:/...`, ending in a zero.
pub(crate) fn c_path(path: &str) -> Result<Vec<u8>, CardError> {
    if !path.starts_with('/') || path.as_bytes().contains(&0) {
        return Err(CardError::BadPath);
    }
    let mut p = Vec::with_capacity(path.len() + 3);
    p.extend_from_slice(b"0:");
    p.extend_from_slice(path.as_bytes());
    p.push(0);
    Ok(p)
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

/// How [`Card::open_with`] opens a file.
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

impl Card {
    pub fn mount() -> Result<Card, CardError> {
        if MOUNTED.load(Ordering::Relaxed) {
            return Err(CardError::InUse);
        }
        check(unsafe { sys::apx_storage_mount() })?;
        MOUNTED.store(true, Ordering::Relaxed);
        Ok(Card(()))
    }
    /// Formats the card as FAT or FAT32 (by its size), which erases all on it, and mounts it. Also takes a card that does not
    /// mount. There must be no [`Card`]. Takes seconds, during which nothing else is served but by the card's driver.
    #[cfg(feature = "card-format")]
    pub fn format() -> Result<Card, CardError> {
        unsafe extern "C" {
            // appotech-sdk storage.h; FM_FAT | FM_FAT32 of ff.h, and the cluster size that goes with the card's
            fn apx_storage_format(format: core::ffi::c_uint, cluster_bytes: u32) -> sys::FRESULT;
        }
        if MOUNTED.load(Ordering::Relaxed) {
            return Err(CardError::InUse);
        }
        check(unsafe { apx_storage_format(0x01 | 0x02, 0) })?;
        MOUNTED.store(true, Ordering::Relaxed);
        Ok(Card(()))
    }
    /// Writes out what is pending and lets the card go: after this it may be taken out.
    pub fn unmount(self) -> Result<(), CardError> {
        let r = check(unsafe { sys::apx_storage_unmount() });
        core::mem::forget(self);
        MOUNTED.store(false, Ordering::Relaxed);
        r
    }
    /// Unmounts for [`crate::usbdisk`]: nobody can mount until [`Card::lent_done`].
    #[cfg(feature = "usbdisk")]
    pub(crate) fn lend(self) -> Result<(), CardError> {
        check(unsafe { sys::apx_storage_unmount() })?; // on an error `self` is dropped, which frees it
        core::mem::forget(self);
        Ok(())
    }
    #[cfg(feature = "usbdisk")]
    pub(crate) fn lent_done() {
        MOUNTED.store(false, Ordering::Relaxed);
    }
    /// The size of the card (not of its volume).
    pub fn bytes(&self) -> u64 {
        // SAFETY: the SDK returns the address of its own static structure.
        unsafe { (*sys::apx_sd_get_info()).sectors * 512 }
    }
    /// Data lines in use: 1 on this board.
    pub fn bus_width(&self) -> u32 {
        unsafe { (*sys::apx_sd_get_info()).bus_width }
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
        let path = c_path(path)?;
        let mut dir: Box<MaybeUninit<sys::DIR>> = Box::new(MaybeUninit::zeroed());
        check(unsafe { sys::f_opendir(dir.as_mut_ptr(), path.as_ptr().cast()) })?;
        Ok(ReadDir { dir, done: false, card: PhantomData })
    }
    pub fn metadata(&self, path: &str) -> Result<Entry, CardError> {
        let path = c_path(path)?;
        let mut info: sys::FILINFO = unsafe { core::mem::zeroed() };
        check(unsafe { sys::f_stat(path.as_ptr().cast(), &mut info) })?;
        Ok(Entry::from(&info))
    }
    pub fn exists(&self, path: &str) -> bool {
        self.metadata(path).is_ok()
    }
    pub fn create_dir(&self, path: &str) -> Result<(), CardError> {
        let path = c_path(path)?;
        check(unsafe { sys::f_mkdir(path.as_ptr().cast()) })
    }
    /// Removes a file, or a directory that is empty.
    pub fn remove(&self, path: &str) -> Result<(), CardError> {
        let path = c_path(path)?;
        check(unsafe { sys::f_unlink(path.as_ptr().cast()) })?;
        changed();
        Ok(())
    }
    pub fn rename(&self, from: &str, to: &str) -> Result<(), CardError> {
        let (from, to) = (c_path(from)?, c_path(to)?);
        check(unsafe { sys::f_rename(from.as_ptr().cast(), to.as_ptr().cast()) })?;
        changed();
        Ok(())
    }
}

/// The open itself; who calls decides what the file borrows.
fn open_file<'c>(path: &str, mode: Mode) -> Result<File<'c>, CardError> {
    let flags = match mode {
        Mode::Read => sys::FA_READ,
        Mode::Edit => sys::FA_READ | sys::FA_WRITE,
        Mode::CreateNew => sys::FA_READ | sys::FA_WRITE | sys::FA_CREATE_NEW,
        Mode::Replace => sys::FA_READ | sys::FA_WRITE | sys::FA_CREATE_ALWAYS,
        Mode::Append => sys::FA_WRITE | sys::FA_OPEN_APPEND,
    };
    let path = c_path(path)?;
    let mut fil: Box<MaybeUninit<sys::FIL>> = Box::new(MaybeUninit::zeroed());
    check(unsafe { sys::f_open(fil.as_mut_ptr(), path.as_ptr().cast(), flags as u8) })?;
    Ok(File { fil: Some(fil), written: false, card: PhantomData })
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
        // A File leaked with mem::forget keeps the volume locked: it then stays mounted, and mount() finds it as it is.
        unsafe { sys::apx_storage_unmount() };
        MOUNTED.store(false, Ordering::Relaxed);
    }
}

/// Before a print: no write left open on the card, so nothing talks to it while the head heats.
#[cfg(feature = "printer")]
pub(crate) fn settle() {
    unsafe {
        if (*sys::apx_sd_get_info()).initialized != 0 {
            sys::apx_sd_sync();
        }
    }
}

/// An open file. Dropping it closes it; [`File::close`] does so and says whether the last writes reached the card.
pub struct File<'c> {
    /// In a box, because FatFs keeps its address; `None` once closed.
    fil: Option<Box<MaybeUninit<sys::FIL>>>,
    written: bool,
    card: PhantomData<&'c Card>,
}

impl File<'_> {
    fn raw(&mut self) -> *mut sys::FIL {
        self.fil.as_mut().unwrap().as_mut_ptr()
    }
    fn fields(&self) -> &sys::FIL {
        // SAFETY: f_open filled it in, on top of zeroes.
        unsafe { self.fil.as_ref().unwrap().assume_init_ref() }
    }
    /// Reads until `out` is full or the file ends; returns the bytes read.
    pub fn read(&mut self, out: &mut [u8]) -> Result<usize, CardError> {
        let mut n = 0;
        check(unsafe { sys::f_read(self.raw(), out.as_mut_ptr().cast(), out.len() as u32, &mut n) })?;
        Ok(n as usize)
    }
    /// Writes all of `data`, or fails with [`CardError::Full`].
    pub fn write(&mut self, data: &[u8]) -> Result<(), CardError> {
        let mut n = 0;
        self.written = true;
        check(unsafe { sys::f_write(self.raw(), data.as_ptr().cast(), data.len() as u32, &mut n) })?;
        if n as usize == data.len() { Ok(()) } else { Err(CardError::Full) }
    }
    /// Moves to `position` bytes from the start. Past the end, a file open for writing grows; one open for reading stops at its end.
    pub fn seek(&mut self, position: u64) -> Result<(), CardError> {
        check(unsafe { sys::f_lseek(self.raw(), position) })
    }
    pub fn position(&self) -> u64 {
        self.fields().fptr
    }
    pub fn len(&self) -> u64 {
        self.fields().obj.objsize
    }
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }
    /// Cuts the file at the present position.
    pub fn truncate(&mut self) -> Result<(), CardError> {
        self.written = true;
        check(unsafe { sys::f_truncate(self.raw()) })
    }
    /// Writes out what is pending, the directory entry included.
    pub fn sync(&mut self) -> Result<(), CardError> {
        check(unsafe { sys::f_sync(self.raw()) })
    }
    pub fn close(mut self) -> Result<(), CardError> {
        self.close_now()
    }
    fn close_now(&mut self) -> Result<(), CardError> {
        match self.fil.take() {
            Some(mut fil) => {
                let closed = check(unsafe { sys::f_close(fil.as_mut_ptr()) });
                if self.written {
                    changed();
                }
                closed
            }
            None => Ok(()),
        }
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
    fn from(info: &sys::FILINFO) -> Entry {
        // SAFETY: FatFs ends the name with a zero, and it is UTF-8 (FF_LFN_UNICODE 2).
        let name = unsafe { core::ffi::CStr::from_ptr(info.fname.as_ptr()) };
        Entry { name: name.to_string_lossy().into_owned(), size: info.fsize, is_dir: info.fattrib as u32 & sys::AM_DIR != 0 }
    }
}

/// The entries of a directory, in the card's order.
pub struct ReadDir<'c> {
    dir: Box<MaybeUninit<sys::DIR>>,
    done: bool,
    card: PhantomData<&'c Card>,
}

impl Iterator for ReadDir<'_> {
    type Item = Result<Entry, CardError>;
    fn next(&mut self) -> Option<Self::Item> {
        if self.done {
            return None;
        }
        let mut info: sys::FILINFO = unsafe { core::mem::zeroed() };
        if let Err(e) = check(unsafe { sys::f_readdir(self.dir.as_mut_ptr(), &mut info) }) {
            self.done = true;
            return Some(Err(e));
        }
        if info.fname[0] == 0 {
            self.done = true;
            return None;
        }
        Some(Ok(Entry::from(&info)))
    }
}

impl Drop for ReadDir<'_> {
    fn drop(&mut self) {
        unsafe { sys::f_closedir(self.dir.as_mut_ptr()) };
    }
}
