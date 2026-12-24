//! The memory card as a **read-only** disk of the computer all the time the cable is in, while the program goes on using the card: the
//! program stays the only writer, so neither side can spoil the other's picture of the file system.
//!
//! ```ignore
//! livedisk::start();
//! loop {
//!     apx::service();
//!     livedisk::serve(livedisk::TURN, busy);   // moves the disk's data: call it all the time
//!     // ... anything, the card included
//! }
//! ```
//! - Serving USB never touches the card. A read is only noted; [`serve`] does it, from the program's main loop, so that it can never
//!   fall inside one of the program's card commands. While the program writes, the computer waits.
//! - [`Notice`] says when the computer is told that the medium has changed, which makes it mount the volume again and see new files.
//! - [`answer`] keeps the computer's questions answered where [`crate::service`] must not be called (between a print's lines).
//! - The debug link's questions are answered on endpoint 0 ([`crate::usb`]).
//! - [`stop`] before anything else takes USB (`apx::usbdisk`, `apx::exit`).
use crate::{println, usb};
use jt5295::global::Global;
use jt5295::time::{HZ, ticks};
use jt5295::usb::disk::{self, Medium, Read, Sense};
use jt5295::{sd, usb as link};

/// While true, a computer's request to launch another program waits, 5 s at the most.
pub use jt5295::usb::debug::hold;

/// When the computer is told that the card has changed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Notice {
    /// Never: it sees new files when the cable is plugged in again.
    Never,
    /// After each file the program writes, renames or removes.
    EachFile,
    /// Once nothing has changed for [`QUIET_SECONDS`] and the program is not busy.
    WhenQuiet,
}
pub const QUIET_SECONDS: u32 = 5;
/// A turn of [`serve`] that leaves a live picture alone: 5 ms.
pub const TURN: u32 = HZ / 200;

/// The read the computer waits for.
#[derive(Clone, Copy, PartialEq)]
enum Wanted {
    Nothing,
    Asked { block: u32, bytes: usize },
    /// It is in [`STAGE`].
    Ready { block: u32, bytes: usize },
    Failed { block: u32 },
}
struct State {
    running: bool,
    notice: Notice,
    /// What the computer sees of the card: 0 for none.
    blocks: u32,
    /// The computer is to hear of a change at its next question.
    changed: bool,
    /// [`crate::card`]'s count of changes when last looked at; whether the computer has not heard of the last ones, and when they were.
    seen: u32,
    dirty: bool,
    changed_at: u32,
    wanted: Wanted,
    asked_at: u32,
    /// Blocks read at the last line of the log about them, and when that was.
    reported: (u32, u32),
}
static STATE: Global<State> = Global::new(State {
    running: false,
    notice: Notice::Never,
    blocks: 0,
    changed: false,
    seen: 0,
    dirty: false,
    changed_at: 0,
    wanted: Wanted::Nothing,
    asked_at: 0,
    reported: (0, 0),
});
#[repr(C, align(32))]
struct Stage([u8; disk::BLOCKS * disk::BLOCK]);
static STAGE: Global<Stage> = Global::new(Stage([0; disk::BLOCKS * disk::BLOCK]));

impl State {
    fn forget(&mut self) {
        (self.wanted, self.changed, self.dirty) = (Wanted::Nothing, false, false);
    }
}

/// What USB sees; no card here.
struct Live;
static LIVE: Live = Live;
impl Medium for Live {
    fn blocks(&self) -> u32 {
        STATE.with(|s| s.blocks)
    }
    fn ready(&self) -> Result<(), Sense> {
        if STATE.with(|s| core::mem::replace(&mut s.changed, false)) {
            println!("apx: live disk: the computer is told the card changed");
            return Err(Sense::CHANGED);
        }
        Ok(())
    }
    /// Refuses to be locked in. macOS then asks every second whether the medium is still the same, and only then does it hear of a change
    /// (Apple's IOSCSIBlockCommandsDevice.cpp, PollForMediaRemoval).
    fn keep_in(&self, on: bool) -> Result<(), Sense> {
        if on { Err(Sense::BAD_FIELD) } else { Ok(()) }
    }
    fn read(&self, block: u32, to: &mut [u8]) -> Read {
        let asked = Wanted::Asked { block, bytes: to.len() };
        STATE.with(|s| match s.wanted {
            Wanted::Ready { block: b, bytes } if (b, bytes) == (block, to.len()) => {
                STAGE.with(|stage| to.copy_from_slice(&stage.0[..bytes]));
                s.wanted = Wanted::Nothing;
                Read::Done
            }
            Wanted::Failed { block: b } if b == block => {
                s.wanted = Wanted::Nothing;
                Read::Failed(Sense::READ_ERROR)
            }
            w => {
                if w != asked {
                    (s.wanted, s.asked_at) = (asked, ticks());
                }
                Read::NotYet
            }
        })
    }
}

pub fn running() -> bool {
    STATE.with(|s| s.running)
}

/// Makes the camera a disk, empty until [`serve`] finds the card ready. False if it could not.
pub fn start() -> bool {
    if usb::busy() {
        return false;
    }
    STATE.with(|s| {
        s.forget();
        (s.blocks, s.seen, s.reported, s.running) = (0, crate::card::changes(), (0, ticks()), true);
    });
    disk::start(&LIVE);
    println!("apx: live disk: on, read only");
    true
}

/// Takes the disk away: the computer sees the camera leave, and the bulk debug link is back.
pub fn stop() {
    if !running() {
        return;
    }
    abandon();
    hold(false);
    link::start();
    STATE.with(|s| s.running = false);
    let counts = disk::counts();
    println!("apx: live disk: off, {} blocks read, {} errors", counts.read, counts.errors);
}

/// No more card from here on: a read that waits is refused.
pub(crate) fn abandon() {
    STATE.with(|s| (s.blocks, s.wanted) = (0, Wanted::Nothing))
}

/// The computer is to read everything afresh, whatever the [`Notice`]: the card has been formatted.
pub fn reload() {
    STATE.with(|s| s.changed |= s.running)
}

pub fn set_notice(n: Notice) {
    STATE.with(|s| s.notice = n);
    println!("apx: live disk: notice {n:?}");
}
pub fn notice() -> Notice {
    STATE.with(|s| s.notice)
}

/// Does the read that is wanted, if any.
fn give() {
    let Wanted::Asked { block, bytes } = STATE.with(|s| s.wanted) else { return };
    let ok = STAGE.with(|stage| sd::read(block, &mut stage.0[..bytes])).is_ok();
    // the card's driver may serve USB while it works: the computer may have given this read up meanwhile
    STATE.with(|s| {
        if s.wanted == (Wanted::Asked { block, bytes }) {
            s.wanted = if ok { Wanted::Ready { block, bytes } } else { Wanted::Failed { block } };
        }
    })
}

/// Serves the disk: the computer's reads, for `most` ticks of 1/32768 s at the longest, and less if it stops asking. `busy` says that the
/// program still has files to write (a [`Notice::WhenQuiet`] waits, and so does a request to leave).
pub fn serve(most: u32, busy: bool) {
    if !running() {
        return;
    }
    hold(busy);
    let changes = crate::card::changes();
    if !link::connected() {
        STATE.with(|s| {
            s.forget();
            s.seen = changes;
        });
        disk::insert(); // an eject lasts until the cable is out
    }
    let blocks = sd::sectors();
    let before = STATE.with(|s| core::mem::replace(&mut s.blocks, blocks));
    if blocks != before {
        println!("apx: live disk: {blocks} blocks");
    }

    let now = ticks();
    STATE.with(|s| {
        // another card without a moment of none
        s.changed |= blocks != before && before != 0 && blocks != 0;
        if changes != s.seen {
            (s.seen, s.changed_at, s.dirty) = (changes, now, true);
        }
        if s.dirty {
            let due = match s.notice {
                Notice::Never => false,
                Notice::EachFile => true,
                Notice::WhenQuiet => !busy && now.wrapping_sub(s.changed_at) >= QUIET_SECONDS * HZ,
            };
            s.changed |= due;
            s.dirty = !due && s.notice != Notice::Never;
        }
    });

    loop {
        link::poll();
        give();
        let (waits, asked_at) = STATE.with(|s| (s.wanted != Wanted::Nothing, s.asked_at));
        let then = ticks();
        // go on while the computer is in the middle of reading: its next request is milliseconds away
        if then.wrapping_sub(now) >= most || !waits && then.wrapping_sub(asked_at) > HZ / 300 {
            break;
        }
    }

    let read = disk::counts().read;
    let (reported, at) = STATE.with(|s| s.reported);
    if read != reported && ticks().wrapping_sub(at) >= 5 * HZ {
        println!("apx: live disk: {read} blocks read in all, {} since the last line", read.wrapping_sub(reported));
        STATE.with(|s| s.reported = (read, ticks()));
    }
}

/// Only USB, no card: answers what the computer asks while [`crate::service`] must not be called. A read that is asked for waits for
/// [`serve`]. Takes some tens of microseconds.
pub fn answer() {
    if running() {
        for _ in 0..4 {
            link::poll();
        }
    }
}
