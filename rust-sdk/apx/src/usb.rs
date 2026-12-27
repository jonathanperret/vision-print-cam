//! What [`crate::usbdisk`], [`crate::livedisk`] and [`crate::webcam`] share: whether the camera is something else than the debug link on
//! USB, and whether a computer is there. The drivers are `jt5295::usb`.
//!
//! **The debug link** (`tools/apxd.py`, `tools/ramlaunch.py`) is gone while the camera is a disk or a webcam, and comes back when that ends
//! (`stop`, or dropping the value); meanwhile its questions are answered on endpoint 0, which the tools know. The log is a ring buffer:
//! what was printed meanwhile can be read then.
//!
//! USB ids (vendor 1908 is the one the stock firmware uses): debug 1908:3319, disk 1908:3318, webcam 1908:3317, webcam and disk 1908:3316.
//!
//! Nothing is transferred unless the program polls (there is no USB DMA and no interrupt), and the printer's jobs do not poll: no
//! USB transfer runs while the print head's supply is on.
use crate::time::Instant;
use jt5295::usb;

/// The camera is a disk or a webcam.
pub(crate) fn busy() -> bool {
    !usb::is(&usb::debug::LINK)
}

/// The cable, as far as the USB core tells: a computer that sleeps looks like one unplugged.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Link {
    Waiting,
    Up,
    Lost,
}

pub(crate) struct Watch {
    seen: bool,
    down_since: Option<Instant>,
}

impl Watch {
    pub(crate) const fn new() -> Watch {
        Watch { seen: false, down_since: None }
    }
    pub(crate) fn link(&mut self) -> Link {
        if usb::connected() {
            (self.seen, self.down_since) = (true, None);
            Link::Up
        } else if !self.seen {
            Link::Waiting
        } else if self.down_since.get_or_insert_with(Instant::now).ms_since() < 1000 {
            Link::Up
        } else {
            Link::Lost
        }
    }
}
