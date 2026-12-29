//! A USB disk: mass storage, Bulk-Only, with the SCSI commands computers send. What is behind it is a [`Medium`]; [`CARD`] is the memory card.
use super::{Function, Setup, debug};
use crate::{global::Global, sd};

pub const BLOCK: usize = 512;
/// Blocks read or written at once, at the most.
pub const BLOCKS: usize = 16;

/// Why a command failed, as SCSI has it: the sense key, the additional code, its qualifier.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Sense(pub u8, pub u8, pub u8);
impl Sense {
    const NONE: Sense = Sense(0, 0, 0);
    pub const NO_MEDIUM: Sense = Sense(2, 0x3a, 0);
    pub const READ_ERROR: Sense = Sense(3, 0x11, 0);
    pub const WRITE_ERROR: Sense = Sense(3, 0x0c, 0);
    pub const NO_SUCH_COMMAND: Sense = Sense(5, 0x20, 0);
    pub const OUT_OF_RANGE: Sense = Sense(5, 0x21, 0);
    pub const BAD_FIELD: Sense = Sense(5, 0x24, 0);
    /// The medium may have changed: the computer reads everything afresh.
    pub const CHANGED: Sense = Sense(6, 0x28, 0);
    pub const WRITE_PROTECTED: Sense = Sense(7, 0x27, 0);
}

pub enum Answer {
    Done,
    /// Ask again: the same call until it is done or fails; nothing else on USB waits for it. The computer may also give the command up.
    NotYet,
    Failed(Sense),
}

/// Called from [`super::poll`]. The card's driver may be used here only if the program does not use the card itself meanwhile.
pub trait Medium: Sync {
    /// 0: none there.
    fn blocks(&self) -> u32;
    fn writable(&self) -> bool {
        false
    }
    /// The computer asks whether the medium is there (it is): the place to say [`Sense::CHANGED`], once.
    fn ready(&self) -> Result<(), Sense> {
        Ok(())
    }
    /// The computer asked, and heard that there is none.
    fn missed(&self) {}
    /// A command is over, all its blocks included.
    fn command_over(&self) {}
    /// Whole blocks, inside the medium.
    fn read(&self, block: u32, to: &mut [u8]) -> Answer;
    /// Done: the blocks have been taken, and may still be on their way; if they fail, the next call says so.
    fn write(&self, _block: u32, _from: &[u8]) -> Answer {
        Answer::Failed(Sense::WRITE_PROTECTED)
    }
    /// Done once what was written is safe.
    fn sync(&self) -> Answer {
        Answer::Done
    }
    /// The computer wants the medium kept in (true) or lets it go.
    fn keep_in(&self, _on: bool) -> Result<(), Sense> {
        Ok(())
    }
}

/// The memory card, started by the program ([`sd::start`]) and not used by it meanwhile. USB waits for it: nothing else moves on USB while the card works.
pub struct Card;
pub static CARD: Card = Card;
impl Medium for Card {
    fn blocks(&self) -> u32 {
        sd::sectors()
    }
    fn writable(&self) -> bool {
        !sd::write_protected()
    }
    fn read(&self, block: u32, to: &mut [u8]) -> Answer {
        match sd::read(block, to) {
            Ok(()) => Answer::Done,
            Err(sd::Error::Busy) => Answer::NotYet,
            Err(_) => Answer::Failed(Sense::READ_ERROR),
        }
    }
    fn write(&self, block: u32, from: &[u8]) -> Answer {
        sd::write(block, from).map_or(Answer::Failed(Sense::WRITE_ERROR), |()| Answer::Done)
    }
    fn sync(&self) -> Answer {
        sd::sync().map_or(Answer::Failed(Sense::WRITE_ERROR), |()| Answer::Done)
    }
}

/// Blocks the computer has read and written, and the medium's failures.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Counts {
    pub read: u32,
    pub written: u32,
    pub errors: u32,
}

#[derive(Clone, Copy, PartialEq)]
enum Stage {
    Command,
    /// Blocks from the medium wanted into the buffer.
    Fetch { block: u32, left: u32 },
    /// The buffer goes to the computer; then the rest of the blocks, if any.
    Give { sent: usize, length: usize, block: u32, left: u32 },
    /// Data from the computer into the buffer, and on to the medium.
    Take { got: usize, block: u32, left: u32 },
    /// What was written has to be safe before the computer hears that the command is over; an eject then takes effect.
    Sync { eject: bool },
    /// The rest of the data of a command that failed, which the computer sends all the same.
    Drain { left: u32 },
    /// The data wanted will not come: stalled, once what was sent has gone out.
    Refuse,
    Status,
    /// Not a command: both ways stalled until the computer resets the interface.
    Broken,
}
struct State {
    medium: Option<&'static dyn Medium>,
    stage: Stage,
    tag: u32,
    /// Bytes the computer wants to move, less those moved.
    residue: u32,
    failed: bool,
    write: bool,
    sense: Sense,
    ejected: bool,
    counts: Counts,
}
static STATE: Global<State> = Global::new(State {
    medium: None,
    stage: Stage::Command,
    tag: 0,
    residue: 0,
    failed: false,
    write: false,
    sense: Sense::NONE,
    ejected: false,
    counts: Counts { read: 0, written: 0, errors: 0 },
});
#[repr(align(16))]
struct Buffer([u8; BLOCKS * BLOCK]);
static BUFFER: Global<Buffer> = Global::new(Buffer([0; BLOCKS * BLOCK]));

/// The camera becomes a disk, 1908:3318, until [`super::start`] or another function.
pub fn start(medium: &'static dyn Medium) {
    prepare(medium);
    super::become_function(&DISK)
}
pub(super) fn prepare(medium: &'static dyn Medium) {
    STATE.with(|s| (s.medium, s.ejected, s.counts, s.sense) = (Some(medium), false, Counts::default(), Sense::NONE));
}
/// The computer ejected the disk: all it wrote is safe, and for it there is no medium any more.
pub fn ejected() -> bool {
    STATE.with(|s| s.ejected)
}
/// The medium is there again after an eject.
pub fn insert() {
    STATE.with(|s| s.ejected = false)
}
pub fn counts() -> Counts {
    STATE.with(|s| s.counts)
}

pub struct Disk;
pub static DISK: Disk = Disk;

pub(super) const fn configuration(packet: u16) -> [u8; 32] {
    let [low, high] = packet.to_le_bytes();
    [
        9, 2, 32, 0, 1, 1, 0, 0x80, 50, //
        9, 4, 0, 0, 2, 8, 6, 0x50, 0, //
        7, 5, 0x01, 2, low, high, 0, //
        7, 5, 0x81, 2, low, high, 0,
    ]
}
static CONFIGURATIONS: [[u8; 32]; 2] = [configuration(64), configuration(512)];

impl Function for Disk {
    fn device(&self) -> &[u8; 18] {
        &[18, 1, 0, 2, 0, 0, 0, 64, 0x08, 0x19, 0x18, 0x33, 0, 1, 1, 2, 0, 1]
    }
    fn configuration(&self, high_speed: bool) -> &[u8] {
        &CONFIGURATIONS[high_speed as usize]
    }
    fn string(&self, index: u8) -> Option<&str> {
        match index {
            1 => Some("AppoTech SDK"),
            2 => Some("JT5295 SDK Mass Storage"),
            _ => None,
        }
    }
    fn configured(&self, _on: bool) {
        STATE.with(|s| s.stage = Stage::Command)
    }
    fn interface(&self, _interface: u8, _alternate: u8) {
        self.configured(true)
    }
    fn unstalled(&self, endpoint: u8) {
        if STATE.with(|s| s.stage == Stage::Broken) {
            super::stall(endpoint, true)
        }
    }
    fn request_in(&self, setup: &Setup, reply: &mut [u8]) -> Option<usize> {
        // the highest unit number
        (setup.kind == 0xa1 && setup.request == 0xfe).then(|| {
            reply[0] = 0;
            1
        })
    }
    fn request_out(&self, setup: &Setup, _data: &[u8]) -> bool {
        // reset; the computer then clears the stalls itself
        let reset = setup.kind == 0x21 && setup.request == 0xff;
        if reset {
            super::flush(0x81);
            STATE.with(|s| (s.stage, s.sense) = (Stage::Command, Sense::NONE));
        }
        reset
    }
    fn poll(&self) {
        // as long as it goes on: a command, its data and its status in one call if the controller keeps up
        while STATE.with(|s| s.stage != Stage::Broken) && step() {}
    }
}

fn set(stage: Stage) -> bool {
    STATE.with(|s| s.stage = stage);
    true
}
/// The command fails; what the computer still sends or wants is dealt with first.
fn fail(sense: Sense) -> bool {
    let (left, write) = STATE.with(|s| {
        (s.failed, s.sense) = (true, sense);
        (s.residue, s.write)
    });
    set(match (left, write) {
        (0, _) => Stage::Status,
        (left, true) => Stage::Drain { left },
        _ => Stage::Refuse,
    })
}
/// A failure of the medium itself.
fn broke(sense: Sense) -> bool {
    STATE.with(|s| s.counts.errors += 1);
    fail(sense)
}

/// One step; false if the computer or the medium has to come first.
fn step() -> bool {
    match STATE.with(|s| s.stage) {
        Stage::Broken => false,
        Stage::Command => {
            let Some(count) = BUFFER.with(|b| super::receive(0x01, &mut b.0)) else { return false };
            let wrapper: [u8; 31] = BUFFER.with(|b| core::array::from_fn(|i| b.0[i]));
            if count != 31 || wrapper[..4] != *b"USBC" {
                super::stall(0x81, true);
                super::stall(0x01, true);
                set(Stage::Broken);
                return false;
            }
            let word = |at: usize| u32::from_le_bytes([wrapper[at], wrapper[at + 1], wrapper[at + 2], wrapper[at + 3]]);
            let length = word(8);
            STATE.with(|s| {
                (s.tag, s.residue, s.failed, s.write) = (word(4), length, false, wrapper[12] & 0x80 == 0);
            });
            command(&wrapper[15..])
        }
        Stage::Fetch { block, left } => {
            let Some(medium) = medium() else { return fail(Sense::NO_MEDIUM) };
            let count = left.min(BLOCKS as u32);
            match BUFFER.with(|b| medium.read(block, &mut b.0[..count as usize * BLOCK])) {
                Answer::NotYet => false,
                Answer::Failed(sense) => broke(sense),
                Answer::Done => {
                    STATE.with(|s| s.counts.read = s.counts.read.wrapping_add(count));
                    set(Stage::Give { sent: 0, length: count as usize * BLOCK, block: block + count, left: left - count })
                }
            }
        }
        Stage::Give { mut sent, length, block, left } => {
            let packet = super::packet_size(0x81);
            while sent < length {
                let end = length.min(sent + packet);
                if !super::can_send(0x81) || !BUFFER.with(|b| super::send(0x81, &b.0[sent..end])) {
                    set(Stage::Give { sent, length, block, left });
                    return false;
                }
                sent = end;
            }
            STATE.with(|s| s.residue -= length as u32);
            set(if left != 0 { Stage::Fetch { block, left } } else { Stage::Status })
        }
        Stage::Take { mut got, block, left } => {
            let count = left.min(BLOCKS as u32);
            let length = count as usize * BLOCK;
            while got < length {
                let Some(n) = BUFFER.with(|b| super::receive(0x01, &mut b.0[got..length])) else {
                    set(Stage::Take { got, block, left });
                    return false;
                };
                got += n;
            }
            let answer = medium().map(|m| BUFFER.with(|b| m.write(block, &b.0[..length])));
            if matches!(answer, Some(Answer::NotYet)) {
                set(Stage::Take { got, block, left });
                return false;
            }
            STATE.with(|s| s.residue -= length as u32);
            match answer {
                None => return fail(Sense::NO_MEDIUM),
                Some(Answer::Failed(sense)) => return broke(sense),
                _ => {}
            }
            STATE.with(|s| s.counts.written = s.counts.written.wrapping_add(count));
            if left != count {
                return set(Stage::Take { got: 0, block: block + count, left: left - count });
            }
            // the computer counts on it once it has the status
            set(Stage::Sync { eject: false })
        }
        Stage::Sync { eject } => match medium().map_or(Answer::Done, |m| m.sync()) {
            Answer::NotYet => false,
            Answer::Failed(sense) => broke(sense),
            Answer::Done => {
                STATE.with(|s| s.ejected |= eject);
                done(Ok(()))
            }
        },
        Stage::Drain { left } => {
            let Some(n) = BUFFER.with(|b| super::receive(0x01, &mut b.0)) else { return false };
            let left = left.saturating_sub(n as u32);
            set(if left == 0 || n < super::packet_size(0x01) { Stage::Status } else { Stage::Drain { left } })
        }
        Stage::Refuse => {
            // the stall drops what has not gone out
            if !super::all_sent(0x81) {
                return false;
            }
            super::stall(0x81, true);
            set(Stage::Status)
        }
        Stage::Status => {
            // no room while the stall lasts: the computer ends it, then asks for the status
            if !super::can_send(0x81) {
                return false;
            }
            let (tag, residue, failed) = STATE.with(|s| (s.tag, s.residue, s.failed));
            let mut status = [0; 13];
            status[..4].copy_from_slice(b"USBS");
            status[4..8].copy_from_slice(&tag.to_le_bytes());
            status[8..12].copy_from_slice(&residue.to_le_bytes());
            status[12] = failed as u8;
            if !super::send(0x81, &status) {
                return false;
            }
            if let Some(m) = STATE.with(|s| s.medium) {
                m.command_over()
            }
            set(Stage::Command)
        }
    }
}

/// What the computer may use: none after an eject.
fn medium() -> Option<&'static dyn Medium> {
    STATE.with(|s| if s.ejected { None } else { s.medium }).filter(|m| m.blocks() != 0)
}

/// Answers with up to a packet of data, cut to what the computer wants.
fn reply(data: &[u8]) -> bool {
    let wanted = STATE.with(|s| s.residue) as usize;
    let length = data.len().min(wanted);
    if length == 0 {
        return set(Stage::Status);
    }
    BUFFER.with(|b| b.0[..length].copy_from_slice(&data[..length]));
    set(Stage::Give { sent: 0, length, block: 0, left: 0 })
}
fn done(result: Result<(), Sense>) -> bool {
    match result {
        // data was announced that this command does not have
        Ok(()) if STATE.with(|s| s.residue) != 0 => fail(Sense::BAD_FIELD),
        Ok(()) => set(Stage::Status),
        Err(sense) => fail(sense),
    }
}

fn command(c: &[u8]) -> bool {
    let (wanted, write) = STATE.with(|s| (s.residue, s.write));
    let before = STATE.with(|s| core::mem::replace(&mut s.sense, Sense::NONE));
    // only the data of WRITE is of use to us
    if write && wanted != 0 && c[0] != 0x2a {
        return fail(Sense::NO_SUCH_COMMAND);
    }
    let medium = medium();
    let writable = medium.is_some_and(|m| m.writable());
    let size = medium.map_or(0, |m| m.blocks());
    match c[0] {
        // TEST UNIT READY
        0x00 => done(match medium {
            Some(m) => m.ready(),
            None => {
                if let Some(m) = STATE.with(|s| s.medium) {
                    m.missed()
                }
                Err(Sense::NO_MEDIUM)
            }
        }),
        // REQUEST SENSE
        0x03 => {
            let Sense(key, code, qualifier) = before;
            let mut d = [0; 18];
            (d[0], d[2], d[7], d[12], d[13]) = (0xf0, key, 10, code, qualifier);
            reply(&d[..18.min(c[4] as usize)])
        }
        // INQUIRY; no pages of vital product data
        0x12 if c[1] & 1 != 0 => fail(Sense::BAD_FIELD),
        0x12 => reply(b"\x00\x80\x02\x02\x1f\x00\x00\x00AppoTechCamera card     1.00"),
        // MODE SENSE (6), (10): only the header, with the write protection
        0x1a => reply(&[3, 0, if writable { 0 } else { 0x80 }, 0]),
        0x5a => reply(&[0, 6, 0, if writable { 0 } else { 0x80 }, 0, 0, 0, 0]),
        // START STOP UNIT: an eject
        0x1b => {
            if c[4] & 3 != 2 {
                return done(Ok(()));
            }
            set(Stage::Sync { eject: true })
        }
        // PREVENT ALLOW MEDIUM REMOVAL
        0x1e => done(medium.map_or(Ok(()), |m| m.keep_in(c[4] & 1 != 0))),
        // READ FORMAT CAPACITIES, READ CAPACITY (10)
        0x23 | 0x25 if size == 0 => fail(Sense::NO_MEDIUM),
        0x23 => {
            let b = size.to_be_bytes();
            reply(&[0, 0, 0, 8, b[0], b[1], b[2], b[3], 2, 0, 2, 0])
        }
        0x25 => {
            let b = (size - 1).to_be_bytes();
            reply(&[b[0], b[1], b[2], b[3], 0, 0, 2, 0])
        }
        // READ (10), WRITE (10), VERIFY (10)
        0x28 | 0x2a | 0x2f => {
            let block = u32::from_be_bytes([c[2], c[3], c[4], c[5]]);
            let count = u16::from_be_bytes([c[7], c[8]]) as u32;
            let bytes = if c[0] == 0x2f { 0 } else { count * BLOCK as u32 };
            if size == 0 {
                fail(Sense::NO_MEDIUM)
            } else if c[0] == 0x2a && !writable {
                fail(Sense::WRITE_PROTECTED)
            } else if block.checked_add(count).is_none_or(|end| end > size) {
                fail(Sense::OUT_OF_RANGE)
            } else if bytes != wanted || bytes != 0 && write != (c[0] == 0x2a) {
                fail(Sense::BAD_FIELD)
            } else if bytes == 0 {
                set(Stage::Status)
            } else if write {
                set(Stage::Take { got: 0, block, left: count })
            } else {
                set(Stage::Fetch { block, left: count })
            }
        }
        // SYNCHRONIZE CACHE (10)
        0x35 => set(Stage::Sync { eject: false }),
        // the stock firmware's way to the loader
        0xda => {
            debug::leave(debug::Leave::Loader);
            done(Ok(()))
        }
        _ => fail(Sense::NO_SUCH_COMMAND),
    }
}
