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
//! - **Written by the computer instead**: [`lend`] gives it the card, as another disk, writable: the camera leaves the bus and joins it
//!   again. (macOS takes a disk that has once refused to be locked in for one that is ejected by hand, and never says so again; the read-only disk
//!   refuses.) [`Lent::stop`] does the same the other way round, but after an eject: the computer looks for a card by itself then, and the
//!   camera stays on the bus, a webcam beside it undisturbed. Writes wait for [`serve`] as reads do, so whatever else is on USB goes on
//!   while the card works.
//! - With a webcam beside it ([`start`]), the computer finds that too, and [`crate::webcam`] feeds it.
//! - [`stop`] before anything else takes USB (`apx::usbdisk`, `apx::exit`).
use crate::card::{Card as Mounted, CardError};
use crate::usb::{self, Link, Watch};
use crate::{println, usbdisk::{self, DiskState}};
use jt5295::global::Global;
use jt5295::time::{HZ, ticks};
use jt5295::usb::disk::{self, Medium, Answer, Sense};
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
    /// Blocks in [`STAGE`] for the card. The computer may send the next ones meanwhile, which wait.
    Write { block: u32, bytes: usize },
    /// All that was written has to be safe.
    Sync,
    Synced,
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
    /// Blocks taken from the computer could not be written: the next call says so.
    unwritten: bool,
    /// The computer is to have the card for writing; and whether that is how it sees the card now.
    lent: bool,
    writable: bool,
    /// It has joined the bus with the card lent: it may lock it in, and says when its user ejects it.
    locks: bool,
    /// A webcam is beside the disk.
    webcam: bool,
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
    unwritten: false,
    lent: false,
    writable: false,
    locks: false,
    webcam: false,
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
        (self.unwritten, self.writable) = (false, self.lent);
        self.command_over();
    }
    fn ask(&mut self, what: Wanted) -> Answer {
        (self.wanted, self.asked_at) = (what, ticks());
        Answer::NotYet
    }
    /// What the computer wrote is still on its way to the card.
    fn writing(&self) -> bool {
        matches!(self.wanted, Wanted::Write { .. } | Wanted::Sync)
    }
    /// The card is taken from the computer, which has to hear of it.
    fn take_out(&mut self) {
        (self.blocks, self.card, self.since, self.returned) = (0, Card::Taken, ticks(), false);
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
    fn writable(&self) -> bool {
        STATE.with(|s| s.writable)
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
    /// Refuses to be locked in while it is the program's card. macOS then asks every second whether the medium is still the same, and only then does it hear of a change
    /// (Apple's IOSCSIBlockCommandsDevice.cpp, PollForMediaRemoval).
    fn keep_in(&self, on: bool) -> Result<(), Sense> {
        if on && !STATE.with(|s| s.locks) { Err(Sense::BAD_FIELD) } else { Ok(()) }
    }
    fn read(&self, block: u32, to: &mut [u8]) -> Answer {
        let asked = Wanted::Asked { block, bytes: to.len() };
        STATE.with(|s| match s.wanted {
            Wanted::Ready { block: b, bytes } if (b, bytes) == (block, to.len()) => {
                STAGE.with(|stage| to.copy_from_slice(&stage.0[..bytes]));
                s.wanted = Wanted::Nothing;
                Answer::Done
            }
            Wanted::Failed { block: b } if b == block => {
                s.wanted = Wanted::Nothing;
                Answer::Failed(Sense::READ_ERROR)
            }
            _ if s.writing() => Answer::NotYet,
            w => {
                if w != asked {
                    (s.wanted, s.asked_at) = (asked, ticks());
                    s.command_at.get_or_insert(s.asked_at);
                }
                Answer::NotYet
            }
        })
    }
    fn write(&self, block: u32, from: &[u8]) -> Answer {
        STATE.with(|s| {
            if !s.writable {
                return Answer::Failed(Sense::WRITE_PROTECTED);
            }
            if s.writing() {
                return Answer::NotYet;
            }
            if core::mem::take(&mut s.unwritten) {
                return Answer::Failed(Sense::WRITE_ERROR);
            }
            STAGE.with(|stage| stage.0[..from.len()].copy_from_slice(from));
            s.ask(Wanted::Write { block, bytes: from.len() });
            Answer::Done
        })
    }
    fn sync(&self) -> Answer {
        STATE.with(|s| match s.wanted {
            _ if !s.writable => Answer::Done,
            Wanted::Write { .. } | Wanted::Sync => Answer::NotYet,
            Wanted::Synced => {
                s.wanted = Wanted::Nothing;
                if core::mem::take(&mut s.unwritten) { Answer::Failed(Sense::WRITE_ERROR) } else { Answer::Done }
            }
            _ => s.ask(Wanted::Sync),
        })
    }
}

pub fn running() -> bool {
    STATE.with(|s| s.running)
}

/// Makes the camera a disk, empty until [`serve`] finds the card ready; with `webcam`, a webcam and microphone too, to which
/// `apx::webcam` gives pictures and sound when the computer wants them. False if it could not.
pub fn start(webcam: bool) -> bool {
    if usb::busy() {
        return false;
    }
    STATE.with(|s| s.webcam = webcam);
    join();
    true
}
/// [`crate::webcam`] runs: the camera cannot leave the bus.
fn filming() -> bool {
    #[cfg(feature = "webcam")]
    return crate::webcam::running();
    #[cfg(not(feature = "webcam"))]
    false
}
/// On the bus, afresh if it was there: the card as it is now, the program's or lent.
fn join() {
    let (webcam, lent) = STATE.with(|s| {
        s.locks = s.lent;
        s.forget();
        (s.blocks, s.seen, s.reported, s.running) = (0, crate::card::changes(), (0, ticks()), true);
        (s.webcam, s.lent)
    });
    if webcam { link::composite::start(&LIVE) } else { disk::start(&LIVE) }
    println!("apx: live disk: on, {}{}", if lent { "writable" } else { "read only" }, if webcam { ", beside a webcam" } else { "" });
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

/// Does what is wanted of the card, if anything.
fn give() {
    let (block, bytes) = match STATE.with(|s| s.wanted) {
        Wanted::Asked { block, bytes } => (block, bytes),
        // (nobody touches the blocks meanwhile, nor what is wanted: until it is over the computer hears "not yet")
        Wanted::Write { block, bytes } => {
            let ok = STAGE.with(|stage| sd::write(block, &stage.0[..bytes])).is_ok();
            return STATE.with(|s| (s.wanted, s.unwritten, s.asked_at) = (Wanted::Nothing, s.unwritten || !ok, ticks()));
        }
        Wanted::Sync => {
            let ok = sd::sync().is_ok();
            return STATE.with(|s| (s.wanted, s.unwritten, s.asked_at) = (Wanted::Synced, s.unwritten || !ok, ticks()));
        }
        _ => return,
    };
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
    let (card, before, since, seen, turned) = STATE.with(|s| (s.card, s.blocks, s.since, s.seen, s.lent != s.writable));
    let now = ticks();
    match card {
        Card::There if menu && !busy && before != 0 && blocks != 0 && !disk::ejected() && changes != seen => {
            println!("apx: live disk: files have changed: the card is taken from the computer");
            STATE.with(State::take_out);
        }
        Card::There if turned => STATE.with(|s| if before != 0 { s.take_out() } else { s.writable = s.lent }),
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
                STATE.with(|s| {
                    (s.card, s.blocks, s.seen, s.since, s.returned) = (Card::There, blocks, changes, now, true);
                    s.writable = s.lent;
                });
            }
        }
    }

    loop {
        link::poll();
        let waits = STATE.with(|s| !matches!(s.wanted, Wanted::Nothing | Wanted::Synced));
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

/// The card, lent to the computer: until [`Lent::stop`] it may write it, and the program has no card.
pub struct Lent {
    watch: Watch,
    over: bool,
}

/// Lends the card to the computer, which sees the camera leave and come back with it (while [`crate::webcam`] runs, the card alone, a few seconds later,
/// and macOS then does not say that it is ejected). [`serve`] goes on being called all the time.
/// On an error the card is left unmounted and free to mount again.
pub fn lend(card: Mounted) -> Result<Lent, CardError> {
    let blocks = usbdisk::take_over(card)?;
    // an eject of the read-only disk is over
    disk::insert();
    STATE.with(|s| s.lent = true);
    println!("apx: live disk: {blocks} blocks lent to the computer");
    if !filming() {
        join();
    }
    Ok(Lent { watch: Watch::new(), over: false })
}

impl Lent {
    pub fn state(&mut self) -> DiskState {
        let given = STATE.with(|s| s.writable && s.card == Card::There);
        match self.watch.link() {
            _ if given && disk::ejected() => DiskState::Ejected,
            Link::Waiting => DiskState::Waiting,
            Link::Up => DiskState::Connected,
            Link::Lost => DiskState::Unplugged,
        }
    }
    /// Blocks of 512 bytes the computer has read, and written, and the card's failures, since [`start`].
    pub fn counts(&self) -> (u32, u32, u32) {
        let c = disk::counts();
        (c.read, c.written, c.errors)
    }
    fn end(&mut self) {
        if core::mem::replace(&mut self.over, true) {
            return;
        }
        while STATE.with(|s| s.writing()) {
            give();
        }
        let safe = sd::sync().is_ok();
        let (read, written, errors) = self.counts();
        let locked = STATE.with(|s| {
            s.lent = false;
            core::mem::replace(&mut s.locks, false)
        });
        // one that has locked it in and not ejected it does not look whether it is still there
        if locked && !disk::ejected() && !filming() {
            join();
        } else {
            STATE.with(|s| if s.card == Card::There { s.take_out() });
            disk::insert();
        }
        Mounted::lent_done();
        println!("apx: live disk: back from the computer, {read} blocks read, {written} written, {errors} errors{}", if safe { "" } else { ", the last writing failed" });
    }
    /// The card is the program's again, mounted (an error if it is gone or no longer holds a volume); the computer has it read-only
    /// after a moment. It loses what it had not written yet: ask to eject first.
    pub fn stop(mut self) -> Result<Mounted, CardError> {
        self.end();
        Mounted::mount()
    }
}
impl Drop for Lent {
    fn drop(&mut self) {
        self.end();
    }
}
