//! The memory card as a **read-only** disk of the computer all the time the cable is in, while the program goes on using the card: the
//! program stays the only writer, so neither side can spoil the other's picture of the file system.
//!
//! ```ignore
//! livedisk::start();
//! loop {
//!     apx::service();
//!     livedisk::serve(livedisk::TURN, busy, menu);   // moves the disk's data: call it all the time
//!     // ... anything, the card included
//! }
//! ```
//! - Serving USB never touches the card. A read is only noted; [`serve`] does it, from the program's main loop, so that it can never
//!   fall inside one of the program's card commands. While the program writes, the computer waits.
//! - A computer keeps what it has read, so new files show only when it reads the card afresh. When [`serve`] is told that this is a
//!   good moment (`menu`, and not `busy`) and files were written, removed or renamed since the computer last read
//!   the card ([`crate::card::unnoticed`] ones apart), the card is **taken out** for it, once: it is told that there is no medium, and
//!   [`ABSENT_MS`] after it has heard so (macOS asks every second) the card is back. That goes on wherever the program is by then.
//! - While the program records ([`hold_reads`]), the computer's reads wait: reading the card then would cost pictures. It gives up
//!   on a command after 30 s, so one that has waited [`HOLD_MS`] is served whole, recording or not, and the next one waits again.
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

/// How long the card stays away from a computer that has heard it is gone, for it to put the volume away.
pub const ABSENT_MS: u32 = 3000;
/// And from one that does not ask, at the longest.
const UNHEARD_MS: u32 = 10_000;
/// The longest a command of the computer waits for a recording.
pub const HOLD_MS: u32 = 20_000;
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
/// The card as the computer sees it.
#[derive(Clone, Copy, PartialEq)]
enum Card {
    There,
    /// Taken out, and the computer not told yet.
    Taken,
    /// The computer has heard.
    Heard,
}
struct State {
    running: bool,
    /// What the computer sees of the card: 0 for none.
    blocks: u32,
    /// The computer is to hear of a change at its next question.
    changed: bool,
    /// [`crate::card`]'s count of changes when the computer began to read the card.
    seen: u32,
    card: Card,
    /// When it was taken, then when the computer heard of it, then when it was given back.
    since: u32,
    /// It has been given back, and the computer has not asked since.
    returned: bool,
    wanted: Wanted,
    asked_at: u32,
    /// The program records: reads wait.
    holding: bool,
    /// When the read command under way began (it has several reads, one after the other), and whether it had to be served while recording.
    command_at: Option<u32>,
    overdue: bool,
    /// In this recording: commands served after [`HOLD_MS`].
    forced: u32,
    /// Blocks read at the last line of the log about them, and when that was.
    reported: (u32, u32),
}
static STATE: Global<State> = Global::new(State {
    running: false,
    blocks: 0,
    changed: false,
    seen: 0,
    card: Card::There,
    since: 0,
    returned: false,
    wanted: Wanted::Nothing,
    asked_at: 0,
    holding: false,
    command_at: None,
    overdue: false,
    forced: 0,
    reported: (0, 0),
});
#[repr(C, align(32))]
struct Stage([u8; disk::BLOCKS * disk::BLOCK]);
static STAGE: Global<Stage> = Global::new(Stage([0; disk::BLOCKS * disk::BLOCK]));

impl State {
    fn forget(&mut self) {
        (self.wanted, self.changed) = (Wanted::Nothing, false);
        (self.card, self.returned) = (Card::There, false);
        self.command_over();
    }
    fn command_over(&mut self) {
        (self.command_at, self.overdue) = (None, false);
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
        let (returned, since) = STATE.with(|s| (core::mem::replace(&mut s.returned, false), s.since));
        if returned {
            println!("apx: live disk: the computer looks again, {} ms after the card came back", ms_since(since));
        }
        if STATE.with(|s| core::mem::replace(&mut s.changed, false)) {
            println!("apx: live disk: the computer is told the card changed");
            return Err(Sense::CHANGED);
        }
        Ok(())
    }
    fn missed(&self) {
        let (card, since) = STATE.with(|s| (s.card, s.since));
        if card == Card::Taken {
            println!("apx: live disk: the computer asks and hears that the card is gone, {} ms after it was taken", ms_since(since));
            STATE.with(|s| (s.card, s.since) = (Card::Heard, ticks()));
        }
    }
    fn command_over(&self) {
        STATE.with(State::command_over)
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
                    s.command_at.get_or_insert(s.asked_at);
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
    begin(disk::start)
}
/// The same beside a webcam: `apx::webcam::Webcam::start_beside_disk` then gives it its pictures.
#[cfg(feature = "webcam")]
pub fn start_with_webcam() -> bool {
    begin(jt5295::usb::composite::start)
}
fn begin(start: fn(&'static dyn Medium)) -> bool {
    if usb::busy() {
        return false;
    }
    STATE.with(|s| {
        s.forget();
        (s.blocks, s.seen, s.reported, s.running) = (0, crate::card::changes(), (0, ticks()), true);
    });
    start(&LIVE);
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

/// What the computer remembers of the card is of no use any more (it has been formatted): as after a change of files.
pub fn stale() {
    STATE.with(|s| s.seen = crate::card::changes().wrapping_sub(1))
}

fn ms_since(from: u32) -> u32 {
    (ticks().wrapping_sub(from) as u64 * 1000 / HZ as u64) as u32
}

/// Says that a recording begins (`true`) or has ended: between the two the computer's reads wait, see above.
pub fn hold_reads(on: bool) {
    if STATE.with(|s| core::mem::replace(&mut s.holding, on)) == on {
        return;
    }
    if on {
        STATE.with(|s| s.forced = 0);
    } else if running() {
        let (waiting, forced) = STATE.with(|s| (if s.wanted == Wanted::Nothing { None } else { s.command_at }, s.forced));
        match waiting {
            None => println!("apx: live disk: recording over, no read waits ({forced} served during it)"),
            Some(since) => println!("apx: live disk: recording over, the computer's read waited {} ms ({forced} served during it)", ms_since(since)),
        }
    }
}
/// Whether the read that waits must go on waiting. One that has waited long enough is let through, with the rest of its command.
fn held() -> bool {
    let (on, since) = STATE.with(|s| (s.holding && !s.overdue, s.command_at));
    let Some(since) = since.filter(|_| on) else { return false };
    let ms = ms_since(since);
    if ms < HOLD_MS {
        return true;
    }
    STATE.with(|s| (s.overdue, s.forced) = (true, s.forced + 1));
    println!("apx: live disk: a read has waited {ms} ms for the recording: served now, before the computer gives up on it");
    false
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
/// program still has files to write (a request to leave waits). `menu` says that the user is not in the middle of something: a good moment,
/// once nothing is being written, to take the card out for the computer if files have changed.
pub fn serve(most: u32, busy: bool, menu: bool) {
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
    let (card, before, since, seen) = STATE.with(|s| (s.card, s.blocks, s.since, s.seen));
    let now = ticks();
    match card {
        Card::There if menu && !busy && before != 0 && blocks != 0 && !disk::ejected() && changes != seen => {
            println!("apx: live disk: files have changed: the card is taken from the computer");
            STATE.with(|s| (s.blocks, s.card, s.since, s.returned) = (0, Card::Taken, now, false));
        }
        Card::There if blocks != before => {
            println!("apx: live disk: {blocks} blocks");
            // another card without a moment of none
            STATE.with(|s| (s.blocks, s.changed) = (blocks, s.changed || before != 0 && blocks != 0));
        }
        Card::There => {}
        Card::Taken | Card::Heard => {
            let heard = card == Card::Heard;
            if ms_since(since) >= if heard { ABSENT_MS } else { UNHEARD_MS } {
                println!("apx: live disk: the card is given back{}", if heard { "" } else { " (the computer never asked)" });
                // what it reads from here on is as of now
                STATE.with(|s| (s.card, s.blocks, s.seen, s.since, s.returned) = (Card::There, blocks, changes, now, true));
            }
        }
    }

    loop {
        link::poll();
        let waits = STATE.with(|s| s.wanted != Wanted::Nothing);
        if waits && held() {
            break;
        }
        give();
        let (waits, asked_at, overdue) = STATE.with(|s| (s.wanted != Wanted::Nothing, s.asked_at, s.holding && s.overdue));
        let then = ticks();
        // a command served in the middle of a recording is served to its end, whatever the turn: it has few seconds left
        if overdue && then.wrapping_sub(now) < 2 * HZ {
            continue;
        }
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
