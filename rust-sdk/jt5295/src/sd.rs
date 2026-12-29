//! The memory card, on one data line: the other three are on the printer's motor pins (../../../re/sd-pins.md).
//!
//! Addresses are the stock firmware's, which this follows. Like it, the driver leaves a reading or a writing of several sectors open between calls:
//! a caller that goes on where it stopped pays for no command (measured with the C SDK on a 2 GB card: writes of 260 KB/s with a command for each
//! sector, 1.2 to 1.9 MB/s without). What differs from stock:
//! - While a reading is open the next sector is already asked for, into the caller's buffer if this call wants it, or else into one of two blocks here.
//!   The card starts it a microsecond after the last one; asked for later, each sector takes twice the time (measured).
//! - An open writing is ended after 50 ms without another, since what it wrote is not safe before.
//! - What fails is tried again: twice after ending what is open, then twice after starting the card again, if it is still the same one.
//!
//! Every wait for the card calls [`service::poll`] and [`service::waiting`], some 40 microseconds apart: a program can work meanwhile, in a function given
//! to `service::on_poll`. If that function uses the card, it gets [`Error::Busy`].
//!
//! [`Card`] is the driver, for a program that has only it (the launcher's kernel). The functions are for all others.
//!
//! Written after `sd.c` of matu6968's [appotech-sdk](https://github.com/matu6968/appotech-sdk), and this camera's firmware: MIT licence, ../../LICENSE-appotech-sdk.
use crate::spr::fixed::{clear, read as get, set, write as put};
use crate::{cache, global::Global, service, spr, time, watchdog};
use core::mem::{replace, take};
use core::ptr::{addr_of_mut, copy_nonoverlapping, null_mut};

const CONTROL: u32 = 0x9880;
const EVENT: u32 = 0x9884;
const CLOCK: u32 = 0x9888;
const LONG_REPLY: u32 = 0x988c;
const DMA_ADDRESS: u32 = 0x9890;
const DMA_LENGTH: u32 = 0x9894;
const COMMAND: u32 = 0x9898;
const ARGUMENT: u32 = 0x989c;

// CONTROL, read.
const COMMAND_DONE: u32 = 1 << 17;
const DATA_DONE: u32 = 1 << 15;
const NO_REPLY: u32 = 1 << 19;
const CARD_READY: u32 = 1 << 20;
const TRANSFER_ERROR: u32 = 1 << 16;
const SWITCH_ERROR: u32 = 1 << 11;
/// The card's answer to a sector written, 10 when it took it (0x0205c96c). Means nothing after a reading.
const WRITE_ANSWER: u32 = 3 << 21;
const WRITE_TAKEN: u32 = 2 << 21;

/// On-chip memory where the controller puts long replies (0x0205c620).
const REPLY_AT: usize = 0x2000;
const SECOND: u32 = time::HZ;
const IDLE: u32 = SECOND / 20;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Error {
    /// None, or the one there was failed and must be started again.
    NoCard,
    /// It stopped answering, or a transfer failed after retries; or it must not be written ([`write_protected`]).
    Io,
    /// Out of the card, or not whole sectors.
    Range,
    /// Called by a function that is served while the card works for another call.
    Busy,
}

/// One sector.
pub type Block = [u32; 128];

mod behind;
use behind::Queue;

/// Whole cache lines, which nothing else shares.
#[repr(C, align(16))]
struct Blocks([Block; 2]);
static mut BLOCKS: Blocks = Blocks([[0; 128]; 2]);
fn own(n: u32) -> *mut Block {
    unsafe { (addr_of_mut!(BLOCKS.0) as *mut Block).add((n & 1) as usize) }
}
fn aligned(p: *const u8) -> bool {
    p as usize % cache::LINE == 0
}

#[derive(Clone, Copy, PartialEq, Eq)]
#[repr(u8)]
enum Open {
    Nothing = 0,
    Reading,
    Writing,
    /// The command that ends a writing was sent. The controller gives its reply only when the card has finished programming, which took 207 ms on
    /// the camera (2026-12-24).
    Stopping,
    /// The reply came; the card may still be programming.
    Ending,
}

/// All zero in [`Card::NONE`].
pub struct Card {
    ready: bool,
    high_capacity: bool,
    protected: bool,
    open: Open,
    /// The end of a writing failed, and the caller of that writing does not know yet.
    lost: bool,
    /// The sector that continues what is open.
    next: u32,
    /// Where that sector is already on its way to (`Reading`), or null.
    ahead: *mut Block,
    /// Which own block was used last.
    turn: u32,
    /// The sectors after the last one read and the last one written, plus one; 0: none.
    read_end: u32,
    write_end: u32,
    /// When something was last written, or the end of a writing was asked.
    since: u32,
    /// Sectors transferred, in all.
    passed: u32,
    address: u32,
    sectors: u32,
    identity: [u32; 4],
    /// The last command, and the card's reply to it: for the log when something fails.
    last: (u32, u32),
    /// Called while waiting, and every 8 sectors.
    pub serve: Option<fn()>,
}

impl Card {
    pub const NONE: Card = Card {
        ready: false,
        high_capacity: false,
        protected: false,
        open: Open::Nothing,
        lost: false,
        next: 0,
        ahead: null_mut(),
        turn: 0,
        read_end: 0,
        write_end: 0,
        since: 0,
        passed: 0,
        address: 0,
        sectors: 0,
        identity: [0; 4],
        last: (0, 0),
        serve: None,
    };

    /// 0 when there is no card started.
    pub fn sectors(&self) -> u32 {
        if self.ready { self.sectors } else { 0 }
    }

    fn wait(&self, bits: u32, ticks: u32) -> Result<u32, Error> {
        let start = time::ticks();
        loop {
            for _ in 0..256 {
                let status = get::<CONTROL>();
                if status & bits != 0 {
                    return Ok(status);
                }
            }
            if time::ticks().wrapping_sub(start) > ticks {
                return Err(Error::Io);
            }
            self.served();
        }
    }
    fn served(&self) {
        watchdog::poll();
        if let Some(serve) = self.serve {
            serve();
        }
    }

    /// Clears one of the two `done` bits, which are cleared by writing 1, and leaves the other alone. Stock may clear both: a short transfer that ends
    /// just then is lost.
    fn acknowledge(bit: u32) {
        put::<EVENT>(get::<EVENT>() & !(COMMAND_DONE | DATA_DONE) | bit);
    }

    /// 0x0205c5a8. The kind of reply expected is in the low bits of EVENT, and writing it sends the command.
    fn command(&mut self, command: u32, argument: u32) -> Result<u32, Error> {
        Self::order(command, argument);
        // these two are answered when the card is no longer busy
        let status = self.wait(COMMAND_DONE, if matches!(command, 7 | 12) { 2 * SECOND } else { SECOND / 10 });
        self.replied(command, status)
    }
    fn order(command: u32, argument: u32) {
        put::<COMMAND>(command | 0x40);
        put::<ARGUMENT>(argument);
        Self::acknowledge(COMMAND_DONE);
        put::<LONG_REPLY>(REPLY_AT as u32);
        let among = |commands: u32| Self::among(command, commands);
        put::<EVENT>(if command == 0 {
            2
        } else if among(1 << 2 | 1 << 9) {
            3
        } else if among(1 << 7 | 1 << 12) {
            5
        } else {
            1
        });
    }
    fn among(command: u32, commands: u32) -> bool {
        command < 32 && commands >> command & 1 != 0
    }
    fn replied(&mut self, command: u32, status: Result<u32, Error>) -> Result<u32, Error> {
        let reply = get::<ARGUMENT>();
        self.last = (command, reply);
        Self::acknowledge(COMMAND_DONE);
        if status? & NO_REPLY != 0 && command != 0 {
            return Err(Error::Io);
        }
        // The error bits of the usual reply; these commands have another.
        if command != 41 && !Self::among(command, 1 << 0 | 1 << 2 | 1 << 3 | 1 << 8 | 1 << 9) && reply & 0xfdff_e008 != 0 {
            self.protected |= reply & 1 << 26 != 0;
            return Err(Error::Io);
        }
        Ok(reply)
    }
    fn long_reply() -> [u32; 4] {
        let word = |n| unsafe { (REPLY_AT as *const u32).wrapping_add(n).read_volatile() };
        [word(0), word(1), word(2), word(3)]
    }
    /// How the commands name a sector: old cards count in bytes.
    fn place(&self, sector: u32) -> u32 {
        if self.high_capacity { sector } else { sector << 9 }
    }

    /// 0x0205c7c0: where the next block of data goes. Done before the command that brings it (0x020365d8).
    fn receive(to: *mut Block, bytes: u32) {
        put::<DMA_ADDRESS>(to as u32);
        Self::acknowledge(DATA_DONE);
        put::<DMA_LENGTH>(bytes);
        set::<EVENT>(0x10);
        clear::<CONTROL>(2);
    }
    /// 0x0205c8dc.
    fn transferred(&self) -> Result<u32, Error> {
        let status = self.wait(DATA_DONE, SECOND / 2);
        Self::acknowledge(DATA_DONE);
        status
    }
    /// 0x0205c96c.
    fn received(&self) -> Result<(), Error> {
        if self.transferred()? & TRANSFER_ERROR != 0 { Err(Error::Io) } else { Ok(()) }
    }

    /// 0x0205c84c: until the card has programmed what it got.
    fn programmed(&self) -> Result<(), Error> {
        set::<CONTROL>(2);
        let ready = self.wait(CARD_READY, 2 * SECOND);
        clear::<CONTROL>(2);
        ready.map(|_| ())
    }
    /// The same, then until it is ready for any command (0x020363e0).
    fn settle(&mut self) -> Result<(), Error> {
        self.programmed()?;
        let start = time::ticks();
        while self.command(13, self.address)? & 0x1e00 != 0x800 {
            if time::ticks().wrapping_sub(start) > 2 * SECOND {
                return Err(Error::Io);
            }
            self.served();
        }
        Ok(())
    }

    /// Ends what is open; everything written is then in the card. 0x0203647c.
    fn close(&mut self) -> Result<(), Error> {
        let open = replace(&mut self.open, Open::Nothing);
        if open == Open::Nothing {
            return Ok(());
        }
        let result = self.end(open);
        self.lost |= result.is_err() && open != Open::Reading;
        result
    }
    fn end(&mut self, open: Open) -> Result<(), Error> {
        // The sector on its way arrives first: the reading ends between two.
        if open == Open::Reading && !replace(&mut self.ahead, null_mut()).is_null() {
            self.received()?;
        }
        match open {
            Open::Ending => {}
            Open::Stopping => {
                let status = self.wait(COMMAND_DONE, 2 * SECOND);
                self.replied(12, status)?;
            }
            _ => {
                self.command(12, 0)?;
            }
        }
        put::<DMA_LENGTH>(0);
        self.settle()
    }

    /// Asks for the end of a writing, and waits for nothing: [`Card::ended`].
    fn end_soon(&mut self) {
        Self::order(12, 0);
        (self.open, self.since) = (Open::Stopping, time::ticks());
    }
    /// Whether the card is done with what [`Card::end_soon`] asked; then [`Card::close`] does not wait. Asked again and again; also true when
    /// it has taken too long, for `close` to find out.
    fn ended(&mut self) -> Result<bool, Error> {
        let late = time::ticks().wrapping_sub(self.since) > 2 * SECOND;
        if self.open == Open::Stopping {
            let status = get::<CONTROL>();
            if status & COMMAND_DONE == 0 && !late {
                return Ok(false);
            }
            let reply = self.replied(12, if status & COMMAND_DONE != 0 { Ok(status) } else { Err(Error::Io) });
            put::<DMA_LENGTH>(0);
            set::<CONTROL>(2); // the card shows whether it is done only with this
            self.open = Open::Ending;
            self.lost |= reply.is_err();
            reply?;
        }
        Ok(late || get::<CONTROL>() & CARD_READY != 0)
    }

    /// Ends a writing that has been idle for 50 ms, without waiting for the card's programming: to be called now and then.
    pub fn poll(&mut self) {
        let result = match self.open {
            Open::Nothing | Open::Reading => return,
            Open::Writing => {
                if time::ticks().wrapping_sub(self.since) >= IDLE {
                    self.end_soon();
                }
                return;
            }
            Open::Stopping | Open::Ending => match self.ended() {
                Ok(false) => return,
                Ok(true) => self.close(),
                Err(e) => Err(e),
            },
        };
        if result.is_err() {
            self.off();
        }
    }

    /// After a failure, the card's `failures`th in a row: ready for the same sector again, or [`Error::Io`]. The first two times what is open is
    /// ended and the card waited for, since a card that is started again while it still programs may lose what it took before; then it is
    /// started again, if it is still the same one.
    fn again(&mut self, failures: u32) -> Result<(), Error> {
        if failures <= 2 {
            if self.open == Open::Stopping {
                let _ = self.wait(COMMAND_DONE, 2 * SECOND);
            }
            (self.open, self.ahead) = (Open::Nothing, null_mut());
            put::<DMA_LENGTH>(0);
            Self::acknowledge(DATA_DONE);
            // Either may be refused, for there may be nothing to end; the second takes the note the card made of that.
            let _ = self.command(12, 0);
            let _ = self.programmed();
            let _ = self.command(13, self.address);
            if self.settle().is_ok() {
                return Ok(());
            }
        }
        let card = (self.identity, self.sectors);
        if failures > 4 || self.restart().is_err() || (self.identity, self.sectors) != card {
            self.off();
            return Err(Error::Io);
        }
        Ok(())
    }

    /// 0x0205c39c, the one-bit path: the pins PA0 to PA2 and the controller.
    fn controller_on() {
        clear::<0x8840>(1 << 22);
        set::<0x9280>(1 << 12);
        set::<0x8344>(1 << 16);
        set::<0x8100>(7);
        set::<0x8080>(7);
        clear::<0x80c0>(7);
        // PA2 low; stock leaves its level as it is. When it was no output, another camera's card did not answer (C SDK).
        clear::<0x8000>(4);
        clear::<0x8040>(4);
        set::<0x8040>(2);
        put::<CONTROL>(0);
        put::<CONTROL>(0x42);
        clear::<CONTROL>(0x8000_3000);
        // The slowest there is, 144 MHz / 256 = 562 kHz: the register has 8 bits, and stock's 359 is 103, or 1.4 MHz (measured).
        put::<CLOCK>(255);
        put::<EVENT>(0);
        put::<DMA_LENGTH>(0);
        set::<CONTROL>(1);
    }
    fn off(&mut self) {
        (self.ready, self.open, self.ahead) = (false, Open::Nothing, null_mut());
        clear::<CONTROL>(7);
        put::<EVENT>(COMMAND_DONE | DATA_DONE);
        put::<DMA_LENGTH>(0);
    }
    /// Ends what is open, then the controller off. (Stock, 0x0205c4f0, also stops the controller's clock.)
    pub fn stop(&mut self) {
        if self.ready {
            let _ = self.close();
        }
        self.off();
    }

    pub fn start(&mut self) -> Result<(), Error> {
        self.stop();
        self.lost = false;
        self.restart()
    }
    fn restart(&mut self) -> Result<(), Error> {
        self.off();
        cache::invalidate(own(0) as u32, 1024);
        Self::controller_on();
        let result = self.identify();
        if result.is_err() {
            self.off();
        }
        self.ready = result.is_ok();
        result
    }

    /// 0x0203670c, for memory cards (stock also takes MMC).
    fn identify(&mut self) -> Result<(), Error> {
        (self.read_end, self.write_end, self.protected) = (0, 0, false);
        let start = time::ticks();
        while time::ticks().wrapping_sub(start) < SECOND / 100 {
            self.served();
        }
        self.command(0, 0)?;
        let second = self.command(8, 0x1aa) == Ok(0x1aa);
        if !second {
            self.command(0, 0)?; // an old card did not know the command
        }
        let start = time::ticks();
        let conditions = loop {
            self.command(55, 0)?;
            let reply = self.command(41, if second { 0x40ff_8000 } else { 0x00ff_8000 })?;
            if reply >> 31 != 0 {
                break reply;
            }
            if time::ticks().wrapping_sub(start) > 2 * SECOND {
                return Err(Error::Io);
            }
            self.served();
        };
        self.high_capacity = conditions & 1 << 30 != 0;
        self.command(2, 0)?;
        self.identity = Self::long_reply();
        self.address = self.command(3, 0)? & 0xffff_0000;
        self.command(9, self.address)?;
        // The card's description: bits 127..96, 95..64, 63..32, 31..0.
        let [a, b, c, d] = Self::long_reply();
        self.sectors = if self.high_capacity {
            (((b & 0x3f) << 16 | c >> 16) + 1).checked_shl(10).filter(|n| *n != 0).unwrap_or(u32::MAX)
        } else {
            let shift = (c >> 15 & 7) + 2 + (b >> 16 & 15);
            if a >> 30 != 0 || !(9..=20).contains(&shift) {
                return Err(Error::Io);
            }
            ((b & 0x3ff) << 2 | c >> 30) + 1 << (shift - 9)
        };
        self.protected = d >> 12 & 3 != 0;
        self.command(7, self.address)?;
        self.command(16, 512)?;
        self.settle()?;
        self.speed_up(b >> 30 & 1 != 0)
    }

    /// 0x0205cacc, 0x0205c9e8: 48 MHz if the card agrees, or else 24. Only a card that has the command is asked.
    fn speed_up(&mut self, has_command: bool) -> Result<(), Error> {
        let fast = has_command && self.switch(0x00ff_ff01) && self.switch(0x80ff_ff01);
        if fast {
            set::<CONTROL>(1 << 31);
            set::<CONTROL>(8);
            put::<CLOCK>(crate::clock::hz() / 48_000_000 - 1);
        } else {
            clear::<CONTROL>(8);
            put::<CLOCK>(crate::clock::hz() / 24_000_000 - 1);
        }
        self.settle()
    }
    fn switch(&mut self, argument: u32) -> bool {
        Self::receive(own(0), 64);
        let result = self.command(6, argument).and_then(|_| self.transferred());
        put::<DMA_LENGTH>(0);
        cache::invalidate(own(0) as u32, 64);
        matches!(result, Ok(status) if status & SWITCH_ERROR == 0) && unsafe { (own(0) as *const u32).add(4).read_volatile() } & 15 == 1
    }

    /// Receives one sector and returns where it is: at `to`, or in a block of ours. `then`: where the next one would go. Null: a block of ours.
    /// The cache must hold nothing of `to` and `then` that is not in the RAM. `go_on`: more is likely to follow.
    ///
    /// The card's last sector is always read alone: some cards report an error when a longer reading reaches it (C SDK).
    fn fetch(&mut self, sector: u32, to: *mut Block, then: *mut Block, go_on: bool) -> Result<*const Block, Error> {
        let go_on = go_on && sector < self.sectors - 1;
        let here = if self.open == Open::Reading && self.next == sector && go_on {
            self.ahead // not null: only the last sector is not asked for
        } else {
            self.close()?;
            let here = self.or_own(to);
            Self::receive(here, 512);
            self.command(if go_on { 18 } else { 17 }, self.place(sector))?;
            if go_on {
                self.open = Open::Reading;
            }
            here
        };
        self.ahead = null_mut();
        self.received()?;
        self.next = sector + 1;
        if go_on && self.next < self.sectors - 1 {
            self.ahead = self.or_own(then);
            Self::receive(self.ahead, 512);
        } else {
            put::<DMA_LENGTH>(0);
        }
        cache::invalidate(here as u32, 512);
        self.read_end = sector + 2;
        Ok(here)
    }
    fn or_own(&mut self, place: *mut Block) -> *mut Block {
        if !place.is_null() {
            return place;
        }
        self.turn ^= 1;
        own(self.turn)
    }

    /// 0x0205c814: one sector to the card, from the RAM (not the cache).
    fn transmit(from: *const u8) {
        put::<DMA_ADDRESS>(from as u32);
        Self::acknowledge(DATA_DONE);
        put::<DMA_LENGTH>(512);
        set::<EVENT>(0x30);
    }
    fn taken(status: u32) -> Result<(), Error> {
        put::<DMA_LENGTH>(0);
        if status & (TRANSFER_ERROR | WRITE_ANSWER) == WRITE_TAKEN { Ok(()) } else { Err(Error::Io) }
    }

    /// Sends one sector. 0x02036500: the command, then the data.
    fn send(&mut self, sector: u32, from: *const u8, go_on: bool) -> Result<(), Error> {
        let go_on = go_on && sector < self.sectors - 1;
        if !(self.open == Open::Writing && self.next == sector && go_on) {
            self.close()?;
        }
        let from = if aligned(from) {
            from
        } else {
            // Not before `close`: a sector may have been on its way there.
            unsafe { copy_nonoverlapping(from, own(0) as *mut u8, 512) };
            own(0) as *const u8
        };
        cache::clean(from as u32, 512);
        if self.open != Open::Writing {
            self.command(if go_on { 25 } else { 24 }, self.place(sector))?;
            if go_on {
                self.open = Open::Writing;
            }
        }
        Self::transmit(from);
        let status = self.transferred();
        put::<DMA_LENGTH>(0);
        Self::taken(status?)?;
        (self.next, self.write_end, self.since) = (sector + 1, sector + 2, time::ticks());
        // Stock goes on without this wait, and only does it at the end.
        if go_on { self.programmed() } else { self.settle() }
    }

    /// Does `one` for each sector; again from the one that failed, four times at the most.
    fn each(&mut self, first: u32, count: u32, writing: bool, mut one: impl FnMut(&mut Card, u32) -> Result<(), Error>) -> Result<(), Error> {
        if !self.ready {
            return Err(Error::NoCard);
        }
        if first >= self.sectors || count > self.sectors - first {
            return Err(Error::Range);
        }
        let (mut n, mut failures) = (0, 0);
        while n < count {
            if writing && self.protected {
                return Err(Error::Io);
            }
            if one(self, n).is_ok() {
                (n, failures) = (n + 1, 0);
                self.passed = self.passed.wrapping_add(1);
                if self.passed & 7 == 0 {
                    self.served();
                }
                continue;
            }
            if writing && self.protected {
                continue; // it said so: the card itself is well
            }
            failures += 1;
            self.again(failures)?;
        }
        Ok(())
    }

    /// One sector, in a block of ours. `go_on`: the next one is asked for already, because it will be wanted.
    pub fn read_block(&mut self, sector: u32, go_on: bool) -> Result<&Block, Error> {
        let mut block = own(0) as *const Block;
        self.each(sector, 1, false, |card, _| {
            block = card.fetch(sector, null_mut(), null_mut(), go_on)?;
            Ok(())
        })?;
        Ok(unsafe { &*block })
    }

    /// # Safety
    /// `to` has `count` sectors, all the caller's, in the RAM.
    unsafe fn read_to(&mut self, first: u32, count: u32, to: *mut u8) -> Result<(), Error> {
        let direct = aligned(to);
        let place = |n: u32| to.wrapping_add(n as usize * 512);
        let block = |n: u32| if direct && n < count { place(n) as *mut Block } else { null_mut() };
        let mut dropped = false;
        self.each(first, count, false, |card, n| {
            if direct && !dropped {
                cache::invalidate(to as u32, count as usize * 512);
                dropped = true;
            }
            let there = card.fetch(first + n, block(n), block(n + 1), n + 1 < count || card.read_end == first + n + 1)?;
            if there as *const u8 != place(n) {
                unsafe { copy_nonoverlapping(there as *const u8, place(n), 512) };
            }
            Ok(())
        })
    }

    /// # Safety
    /// `from` has `count` sectors.
    unsafe fn write_from(&mut self, first: u32, count: u32, from: *const u8) -> Result<(), Error> {
        self.each(first, count, true, |card, n| {
            card.send(first + n, from.wrapping_add(n as usize * 512), n + 1 < count || card.write_end == first + n + 1)
        })
    }

    fn sync(&mut self) -> Result<(), Error> {
        if self.ready && self.open != Open::Reading && self.close().is_err() {
            self.off();
        }
        if take(&mut self.lost) {
            return Err(Error::Io);
        }
        if self.ready { Ok(()) } else { Err(Error::NoCard) }
    }
}

static CARD: Global<Card> = Global::new(Card::NONE);
static QUEUE: Global<Queue> = Global::new(Queue::NONE);
static BUSY: Global<bool> = Global::new(false);
/// (sectors, write protected), which may be asked while the card is busy.
static STATE: Global<(u32, bool)> = Global::new((0, false));
/// What the start changes in the clocks and in PA0 to PA2: register, bits. The pins first, as the controller is off when they are put back.
const PINS: [(u32, u32); 8] =
    [(0x8344, 1 << 16), (0x8100, 7), (0x8080, 7), (0x80c0, 7), (0x8000, 4), (0x8040, 6), (0x9280, 1 << 12), (0x8840, 1 << 22)];
static BEFORE: Global<Option<[u32; PINS.len()]>> = Global::new(None);

fn alone<R>(f: impl FnOnce(&mut Card, &mut Queue) -> Result<R, Error>) -> Result<R, Error> {
    if BUSY.get() {
        return Err(Error::Busy);
    }
    BUSY.set(true);
    // Not inside `with`: other functions run while the card is waited for. SAFETY: BUSY keeps them from this value.
    let card = unsafe { &mut *CARD.with(|card| card as *mut Card) };
    let queue = unsafe { &mut *QUEUE.with(|queue| queue as *mut Queue) };
    let result = f(card, queue);
    STATE.set((card.sectors(), card.protected));
    BUSY.set(false);
    result
}
fn serve() {
    service::poll();
    service::waiting();
}
fn poll() {
    let _ = alone(|card, queue| Ok(queue.poll(card)));
}

/// Starts the controller and the card; the number of sectors. Again after a removal.
pub fn start() -> Result<u32, Error> {
    alone(|card, queue| {
        queue.empty(card);
        if BEFORE.get().is_none() {
            BEFORE.set(Some(PINS.map(|(register, bits)| spr::read(register) & bits)));
            service::on_poll(poll);
            service::on_stop_last(stop);
        }
        card.serve = Some(serve);
        card.start().map_err(|_| Error::NoCard)?;
        Ok(card.sectors())
    })
}
/// 0 when there is no card started, or when it failed: then only [`start`] can bring it back.
pub fn sectors() -> u32 {
    STATE.get().0
}
/// The card says it must not be written.
pub fn write_protected() -> bool {
    STATE.get().1
}
/// Whole sectors of 512 bytes, any alignment of `to` (a buffer aligned to 16 bytes is the fast way). After an error it may hold anything.
pub fn read(sector: u32, to: &mut [u8]) -> Result<(), Error> {
    if to.len() % 512 != 0 {
        return Err(Error::Range);
    }
    alone(|card, queue| {
        if queue.count != 0 {
            return queue.read(card, sector, to);
        }
        unsafe { card.read_to(sector, (to.len() / 512) as u32, to.as_mut_ptr()) }
    })
}
/// Safe against a power cut only after [`sync`], or some 50 ms after the last one.
pub fn write(sector: u32, from: &[u8]) -> Result<(), Error> {
    if from.len() % 512 != 0 {
        return Err(Error::Range);
    }
    alone(|card, queue| {
        if queue.on() {
            return queue.write(card, sector, from);
        }
        unsafe { card.write_from(sector, (from.len() / 512) as u32, from.as_ptr()) }
    })
}
/// Returns when the card has programmed everything written.
pub fn sync() -> Result<(), Error> {
    alone(|card, queue| {
        queue.empty(card);
        card.sync()
    })
}
/// For data that must not reach the card after what is written next: with a queue ([`write_behind`]) that is always so and nothing is waited for;
/// without one, [`sync`].
pub fn in_order() -> Result<(), Error> {
    alone(|card, queue| {
        if !queue.on() {
            return card.sync();
        }
        if take(&mut card.lost) {
            return Err(Error::Io);
        }
        if card.ready { Ok(()) } else { Err(Error::NoCard) }
    })
}

/// From now on [`write`] copies the sectors into this buffer and returns; it waits only when the buffer is full. They go to the card, in the order
/// written, during [`service::poll`], which must then be called often: at 10 ms from one call to the next, some 5 sectors a call.
/// A sector that cannot be written is told by the next [`write`], [`in_order`] or [`sync`], and what was queued after it is lost too.
/// `None`: as before. Returns the former buffer, once everything is on the card.
pub fn write_behind(buffer: Option<&'static mut [u8]>) -> Result<Option<&'static mut [u8]>, Error> {
    alone(|card, queue| {
        queue.empty(card);
        Ok(queue.replace(buffer))
    })
}
/// Bytes written that are still to go to the card.
pub fn behind() -> usize {
    QUEUE.with(|queue| queue.count * 512)
}
/// The controller off, the pins as they were.
pub fn stop() {
    let stopped = alone(|card, queue| {
        queue.empty(card);
        Ok(card.stop())
    });
    if let (Ok(()), Some(before)) = (stopped, BEFORE.get()) {
        for ((register, bits), value) in PINS.into_iter().zip(before) {
            spr::update(register, bits, value);
        }
        BEFORE.set(None);
    }
}
