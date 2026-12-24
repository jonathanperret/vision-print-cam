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
//!
//! The program's Makefile needs the card's C (see `../devices/Makefile`) and the SDK's USB built with `-DAPX_USB_MSC=1`,
//! `msc_device.c` in, **compiled without `-flto`** (else its empty default callbacks stay, silently), and `msc_disk.c` out (its
//! callbacks are [`crate::usb`]'s).
use crate::card::{Card, CardError};
use crate::time::{Instant, TICK_HZ};
use crate::usb::{self, Link, Watch};
use crate::{println, sys};
use core::sync::atomic::Ordering::Relaxed;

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

unsafe extern "C" {
    fn apx_sd_init() -> i32;
}

impl UsbDisk {
    /// Unmounts the card and shows it to the computer. On an error the card is left unmounted and free to mount again.
    pub fn start(card: Card) -> Result<UsbDisk, CardError> {
        card.lend()?;
        let give_up = |e| {
            Card::lent_done();
            Err(e)
        };
        if unsafe { apx_sd_init() } != 0 {
            return give_up(CardError::NoCard);
        }
        // SAFETY: the SDK returns the address of its own static structure.
        let info = unsafe { &*sys::card::apx_sd_get_info() };
        let blocks = u32::try_from(info.sectors).unwrap_or(0);
        if blocks == 0 {
            return give_up(CardError::Io);
        }
        for counter in [&usb::READ, &usb::WRITTEN, &usb::ERRORS] {
            counter.store(0, Relaxed);
        }
        usb::WRITABLE.store(info.write_protected == 0, Relaxed);
        usb::BLOCKS.store(blocks, Relaxed);
        if !usb::set_mode(usb::MODE_DISK) {
            usb::BLOCKS.store(0, Relaxed);
            return give_up(CardError::Other(0));
        }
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
            _ if usb::EJECTED.load(Relaxed) => DiskState::Ejected,
            Link::Waiting => DiskState::Waiting,
            Link::Up => DiskState::Connected,
            Link::Lost => DiskState::Unplugged,
        }
    }
    /// Blocks of 512 bytes the computer has read, and written, and the card's failures.
    pub fn counts(&self) -> (u32, u32, u32) {
        (usb::READ.load(Relaxed), usb::WRITTEN.load(Relaxed), usb::ERRORS.load(Relaxed))
    }

    fn end(&mut self) {
        if !self.stopped {
            self.stopped = true;
            let (read, written, errors) = self.counts();
            usb::set_mode(usb::MODE_DEBUG);
            usb::BLOCKS.store(0, Relaxed);
            unsafe { sys::card::apx_sd_sync() };
            Card::lent_done();
            println!("apx: usb disk: over, {read} blocks read, {written} written, {errors} errors");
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
