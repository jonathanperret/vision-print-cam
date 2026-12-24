//! The menu's side of the kernel (../kernel): the card, its files, and starting a program. The camera application (../../camera-app) uses
//! this file too: it is the one place where a program is started.
#[path = "../kernel/src/api.rs"]
mod api;
use alloc::string::String;
use api::{
    Entry, MORE, kernel_card_off, kernel_check, kernel_check_more, kernel_find, kernel_mount, kernel_next, kernel_open_folder, kernel_read, kernel_returned, kernel_start,
};
use apx::sys;

pub use api::Error;

/// A file, as the folder has it: what is checked and started is what was listed.
#[derive(Clone, Copy, PartialEq, Eq)]
pub struct File {
    cluster: u32,
    pub size: u32,
}

fn result(code: u32) -> Result<(), Error> {
    Err(match code {
        0 => return Ok(()),
        1 => Error::NoCard,
        2 => Error::Read,
        3 => Error::NoFilesystem,
        4 => Error::NotFound,
        6 => Error::Format,
        7 => Error::OtherBoard,
        8 => Error::KernelMemory,
        9 => Error::NotOurs,
        _ => Error::Damaged,
    })
}

extern "C" fn idle() {
    apx::service();
}

/// Starts the card and chooses a folder of its root.
pub fn mount(folder: &str) -> Result<(), Error> {
    result(unsafe { kernel_mount(idle) })?;
    result(unsafe { kernel_open_folder(folder.as_ptr(), folder.len()) })
}

/// The next file of the folder and its name. Folders are left out.
pub fn next() -> Result<Option<(File, String)>, Error> {
    let mut e = Entry::EMPTY;
    loop {
        match result(unsafe { kernel_next(&mut e) }) {
            Err(Error::NotFound) => return Ok(None),
            r => r?,
        }
        if !e.folder {
            let name = e.name.get(..e.name_len as usize).unwrap_or(&[]);
            return Ok(Some((File { cluster: e.cluster, size: e.size }, String::from_utf8_lossy(name).into_owned())));
        }
    }
}

/// The file that has this name, long or short.
pub fn find(name: &[u8]) -> Result<File, Error> {
    let mut e = Entry::EMPTY;
    result(unsafe { kernel_find(name.as_ptr(), name.len(), &mut e) })?;
    Ok(File { cluster: e.cluster, size: e.size })
}

/// The program that has just ended, if this is a return from one.
pub fn returned() -> Option<File> {
    let (mut cluster, mut size) = (0, 0);
    result(unsafe { kernel_returned(&mut cluster, &mut size) }).ok().map(|_| File { cluster, size })
}

impl File {
    /// The beginning of the file, as much as `to` holds.
    pub fn read(self, to: &mut [u8]) -> Result<usize, Error> {
        let mut read = 0;
        result(unsafe { kernel_read(self.cluster, self.size, to.as_mut_ptr(), to.len(), &mut read) })?;
        Ok(read)
    }
}

/// The check of one program, in as many steps as wanted. Only one at a time: a new one ends the one before.
pub struct Check(());

/// The program last checked is good. Gone as soon as another check begins, by not being copied.
pub struct Good(());

impl Check {
    pub fn begin(file: File) -> Result<Check, Error> {
        result(unsafe { kernel_check(file.cluster, file.size) }).map(|_| Check(()))
    }
    /// `None`: not finished.
    pub fn step(&mut self, sectors: u32) -> Option<Result<Good, Error>> {
        match unsafe { kernel_check_more(sectors) } {
            MORE => None,
            code => Some(result(code).map(|_| Good(()))),
        }
    }
    pub fn finish(mut self) -> Result<Good, Error> {
        loop {
            if let Some(r) = self.step(256) {
                return r;
            }
        }
    }
}

unsafe extern "C" {
    fn apx_exception_restore();
    /// What the start-up code found: the stack pointer first (appotech-sdk/src/startup.S).
    static apx_boot_context: [u32; 6];
}

/// Stops the card's controller.
pub fn card_off() {
    unsafe { kernel_card_off() }
}

/// Puts away what only the menu knows how to, then lets the kernel replace the menu by the program. `home`: what comes after it, 0 the
/// launcher (../kernel/src/record.rs).
pub fn start(_: Good, home: u32) -> ! {
    unsafe {
        sys::apx_delay_ms(100); // the last lines of the log go to the computer
        apx_exception_restore();
        sys::apx_uart_shutdown();
        sys::apx_buttons_shutdown();
        sys::apx_display_shutdown();
        kernel_start(apx_boot_context[0], home)
    }
}
