//! The memory card as a USB disk, read and write, with a hand-over: the program gives its mounted [`Card`] (which no open file
//! can then borrow), the computer has the card, and [`UsbDisk::stop`] mounts it again.
//!
//! ```ignore
//! let mut disk = UsbDisk::start(card)?;                  // or Card::mount()?
//! loop {
//!     let state = disk.poll();                           // moves the data: call it all the time
//!     if matches!(state, DiskState::Ejected | DiskState::Unplugged) || back_pressed() { break; }
//! }
//! let card = disk.stop()?;                               // the debug link is back, the card is mounted
//! ```
//! - [`DiskState::Ejected`]: the computer ejected the disk; everything it wrote is on the card. `diskutil unmount` and the like
//!   only unmount and are not seen here.
//! - [`DiskState::Unplugged`]: the computer was there and has not been heard for a second (also when it sleeps).
//! - Leaving while the computer has the disk mounted (a key) may lose what it had not written yet: ask to eject first.
//!
//! While it exists, [`Card::mount`] answers [`CardError::InUse`]. See [`crate::usb`] for the debug link.
use crate::card::{Card, CardError};
use crate::println;
use crate::time::{Instant, TICK_HZ};
use crate::usb::{self, Link, Watch};
use jt5295::{sd, usb::{self as link, disk}};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DiskState {
    /// No computer yet.
    Waiting,
    Connected,
    Ejected,
    Unplugged,
}

pub struct UsbDisk {
    watch: Watch,
    stopped: bool,
}

/// Unmounts the card for the computer; how many blocks it has. On an error it is free to mount again.
pub(crate) fn take_over(card: Card) -> Result<u32, CardError> {
    card.lend()?;
    sd::start().map_err(|e| {
        Card::lent_done();
        if e == sd::Error::NoCard { CardError::NoCard } else { CardError::Io }
    })
}

impl UsbDisk {
    /// Unmounts the card and shows it to the computer. On an error the card is left unmounted and free to mount again.
    pub fn start(card: Card) -> Result<UsbDisk, CardError> {
        if usb::busy() {
            return Err(CardError::InUse); // `card` is dropped: free to mount again
        }
        let blocks = take_over(card)?;
        disk::start(&disk::CARD);
        println!("apx: usb disk: {blocks} blocks");
        Ok(UsbDisk { watch: Watch::new(), stopped: false })
    }

    /// Serves the computer for about 10 ms ([`crate::service`] included) and says how things stand.
    pub fn poll(&mut self) -> DiskState {
        let from = Instant::now();
        while from.ticks_since() < TICK_HZ / 100 {
            crate::service();
        }
        match self.watch.link() {
            _ if disk::ejected() => DiskState::Ejected,
            Link::Waiting => DiskState::Waiting,
            Link::Up => DiskState::Connected,
            Link::Lost => DiskState::Unplugged,
        }
    }
    /// Blocks of 512 bytes the computer has read, and written, and the card's failures.
    pub fn counts(&self) -> (u32, u32, u32) {
        let c = disk::counts();
        (c.read, c.written, c.errors)
    }

    fn end(&mut self) {
        if !self.stopped {
            self.stopped = true;
            let (read, written, errors) = self.counts();
            link::start();
            let safe = sd::sync().is_ok();
            Card::lent_done();
            println!("apx: usb disk: over, {read} blocks read, {written} written, {errors} errors{}", if safe { "" } else { ", the last writing failed" });
        }
    }
    /// Back to the debug link, and the card mounted again (an error if it is gone or no longer holds a volume).
    pub fn stop(mut self) -> Result<Card, CardError> {
        self.end();
        Card::mount()
    }
}

impl Drop for UsbDisk {
    fn drop(&mut self) {
        self.end();
    }
}
