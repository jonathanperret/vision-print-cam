//! The memory card, read only, on one data line: the other three are on the printer's motor pins (../../../re/sd-pins.md).
//!
//! Addresses are the stock firmware's, which this follows. What it does differently comes from appotech-sdk/src/sd.c, which has run on this
//! camera; those places say so. Stock reads sector after sector with one command and asks for each when it needs it; here the next one is
//! asked for before the last is looked at, into the other of two buffers, so that the card does not wait.
use crate::api::Error;
use crate::fat::{Block, Disk};
use crate::spr::{Timer, clear, feed_watchdog, read, set, write};
use core::ptr::{addr_of, addr_of_mut};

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
const RECEIVE_ERROR: u32 = 1 << 16;
const SWITCH_ERROR: u32 = 1 << 11;

/// On-chip memory where the controller puts long replies (0x0205c620).
const REPLY_AT: usize = 0x2000;
const SECOND: u32 = 32768;

/// Where the card's data arrives. Whole cache lines, which nothing else shares.
#[repr(C, align(16))]
struct Buffers([Block; 2]);
static mut BUFFERS: Buffers = Buffers([[0; 128]; 2]);

fn buffer(n: u32) -> *mut Block {
    unsafe { (addr_of_mut!(BUFFERS.0) as *mut Block).add((n & 1) as usize) }
}
/// Forgets what the data cache holds of a buffer.
fn drop_cached(n: u32) {
    write::<0x181c>(31); // lines, less one
    write::<0x1814>(buffer(n) as u32);
}

pub struct Card {
    ready: bool,
    high_capacity: bool,
    address: u32,
    pub sectors: u32,
    identity: [u32; 4],
    /// Called while waiting, until the menu is overwritten.
    pub idle: Option<extern "C" fn()>,
}

impl Card {
    pub const NONE: Card = Card { ready: false, high_capacity: false, address: 0, sectors: 0, identity: [0; 4], idle: None };

    fn wait(&self, bits: u32, ticks: u32) -> Result<u32, Error> {
        let mut time = Timer::start();
        loop {
            for _ in 0..256 {
                let status = read::<CONTROL>();
                if status & bits != 0 {
                    return Ok(status);
                }
            }
            if time.ticks() > ticks {
                return Err(Error::Read);
            }
            self.serve();
        }
    }
    fn serve(&self) {
        feed_watchdog();
        if let Some(idle) = self.idle {
            idle();
        }
    }

    /// Clears one of the two `done` bits, which are cleared by writing 1, and leaves the other alone (sd.c).
    fn acknowledge(bit: u32) {
        write::<EVENT>(read::<EVENT>() & !(COMMAND_DONE | DATA_DONE) | bit);
    }

    /// 0x0205c5a8. The kind of reply expected is in the low bits of EVENT, and writing it sends the command.
    fn command(&self, command: u32, argument: u32) -> Result<u32, Error> {
        write::<COMMAND>(command | 0x40);
        write::<ARGUMENT>(argument);
        Self::acknowledge(COMMAND_DONE);
        write::<LONG_REPLY>(REPLY_AT as u32);
        write::<EVENT>(match command {
            0 => 2,
            2 | 9 => 3,
            7 | 12 => 5,
            _ => 1,
        });
        let status = self.wait(COMMAND_DONE, SECOND / 10);
        let reply = read::<ARGUMENT>();
        Self::acknowledge(COMMAND_DONE);
        if status? & NO_REPLY != 0 && command != 0 {
            return Err(Error::Read);
        }
        // The error bits of the usual reply; these commands have another (sd.c).
        if !matches!(command, 0 | 2 | 3 | 8 | 9 | 41) && reply & 0xfdff_e008 != 0 {
            return Err(Error::Read);
        }
        Ok(reply)
    }
    fn long_reply() -> [u32; 4] {
        let word = |n| unsafe { (REPLY_AT as *const u32).wrapping_add(n).read_volatile() };
        [word(0), word(1), word(2), word(3)]
    }

    /// 0x0205c7c0: the next block of data goes to buffer `n`. Done before the command that brings it (0x020365d8).
    fn receive(n: u32, bytes: u32) {
        write::<DMA_ADDRESS>(buffer(n) as u32);
        Self::acknowledge(DATA_DONE);
        write::<DMA_LENGTH>(bytes);
        set::<EVENT>(0x10);
        clear::<CONTROL>(2);
    }
    /// 0x0205c8dc, 0x0205c96c.
    fn received(&self, n: u32) -> Result<u32, Error> {
        let status = self.wait(DATA_DONE, SECOND / 2);
        Self::acknowledge(DATA_DONE);
        drop_cached(n);
        status
    }

    /// 0x0205c84c, 0x020363e0: until the card is ready for another command after the one that stops it.
    fn settle(&self) -> Result<(), Error> {
        set::<CONTROL>(2);
        let ready = self.wait(CARD_READY, 2 * SECOND);
        clear::<CONTROL>(2);
        ready?;
        let mut time = Timer::start();
        while self.command(13, self.address)? & 0x1e00 != 0x800 {
            if time.ticks() > 2 * SECOND {
                return Err(Error::Read);
            }
            self.serve();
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
        clear::<0x8000>(4); // PA2 low: sd.c only, stock leaves the level as it is
        clear::<0x8040>(4);
        set::<0x8040>(2);
        write::<CONTROL>(0);
        write::<CONTROL>(0x42);
        clear::<CONTROL>(0x8000_3000);
        write::<CLOCK>(239); // 144 MHz / 240 = 600 kHz
        write::<EVENT>(0);
        write::<DMA_LENGTH>(0);
        set::<CONTROL>(1);
    }
    /// As sd.c leaves it for the next program. (Stock, 0x0205c4f0, also stops the controller's clock.)
    pub fn off(&mut self) {
        self.ready = false;
        clear::<CONTROL>(7);
        write::<EVENT>(COMMAND_DONE | DATA_DONE);
        write::<DMA_LENGTH>(0);
    }

    pub fn start(&mut self) -> Result<(), Error> {
        self.off();
        drop_cached(0);
        drop_cached(1);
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
        let mut time = Timer::start();
        while time.ticks() < SECOND / 100 {
            self.serve();
        }
        self.command(0, 0)?;
        let second = self.command(8, 0x1aa) == Ok(0x1aa);
        if !second {
            self.command(0, 0)?; // an old card did not know the command
        }
        let mut time = Timer::start();
        let conditions = loop {
            self.command(55, 0)?;
            let reply = self.command(41, if second { 0x40ff_8000 } else { 0x00ff_8000 })?;
            if reply >> 31 != 0 {
                break reply;
            }
            if time.ticks() > 2 * SECOND {
                return Err(Error::Read);
            }
            self.serve();
        };
        self.high_capacity = conditions & 1 << 30 != 0;
        self.command(2, 0)?;
        self.identity = Self::long_reply();
        self.address = self.command(3, 0)? & 0xffff_0000;
        self.command(9, self.address)?;
        // The card's description: bits 127..96, 95..64, 63..32, 31..0.
        let [a, b, c, _] = Self::long_reply();
        self.sectors = if self.high_capacity {
            (((b & 0x3f) << 16 | c >> 16) + 1).checked_shl(10).filter(|n| *n != 0).unwrap_or(u32::MAX)
        } else {
            let shift = (c >> 15 & 7) + 2 + (b >> 16 & 15);
            if a >> 30 != 0 || !(9..=20).contains(&shift) {
                return Err(Error::Read);
            }
            ((b & 0x3ff) << 2 | c >> 30) + 1 << (shift - 9)
        };
        self.command(7, self.address)?;
        self.command(16, 512)?;
        self.settle()?;
        self.speed_up(b >> 30 & 1 != 0)
    }

    /// 0x0205cacc, 0x0205c9e8: 48 MHz if the card agrees, or else 24. Only a card that has the command is asked (sd.c).
    fn speed_up(&self, has_command: bool) -> Result<(), Error> {
        let fast = has_command && self.switch(0x00ff_ff01) && self.switch(0x80ff_ff01);
        if fast {
            set::<CONTROL>(1 << 31);
            set::<CONTROL>(8);
            write::<CLOCK>(2);
        } else {
            clear::<CONTROL>(8);
            write::<CLOCK>(5);
        }
        self.settle()
    }
    fn switch(&self, argument: u32) -> bool {
        Self::receive(0, 64);
        let result = self.command(6, argument).and_then(|_| self.received(0));
        write::<DMA_LENGTH>(0);
        matches!(result, Ok(status) if status & SWITCH_ERROR == 0) && unsafe { (*addr_of!(BUFFERS)).0[0][4] } & 15 == 1
    }

    /// Reads sectors that follow each other, counting in `done` those given to `sink`. A card's last sector is always read alone: some
    /// cards report an error when a longer reading reaches it (sd.c).
    fn run(&self, first: u32, count: u32, done: &mut u32, sink: &mut dyn FnMut(&Block)) -> Result<(), Error> {
        let count = count.min((self.sectors - 1 - first).max(1));
        let many = count > 1;
        Self::receive(0, 512);
        self.command(if many { 18 } else { 17 }, if self.high_capacity { first } else { first << 9 })?;
        for n in 0..count {
            if self.received(n)? & RECEIVE_ERROR != 0 {
                return Err(Error::Read);
            }
            if n + 1 < count {
                Self::receive(n + 1, 512);
            }
            sink(unsafe { &*buffer(n) });
            *done += 1;
            if n & 7 == 7 {
                self.serve();
            }
        }
        write::<DMA_LENGTH>(0);
        if many {
            self.command(12, 0)?;
            self.settle()?;
        }
        Ok(())
    }
}

impl Disk for Card {
    fn sectors(&self) -> u32 {
        self.sectors
    }

    /// What fails is tried twice more from where it stopped, after starting the card again, if it is still the same card.
    fn read(&mut self, first: u32, count: u32, sink: &mut dyn FnMut(&Block)) -> Result<(), Error> {
        if !self.ready {
            return Err(Error::Read);
        }
        if first >= self.sectors || count > self.sectors - first {
            return Err(Error::Damaged);
        }
        let (mut done, mut failures) = (0, 0);
        while done < count {
            let before = done;
            if self.run(first + done, count - done, &mut done, sink).is_ok() {
                continue;
            }
            failures = if done > before { 1 } else { failures + 1 };
            let card = (self.identity, self.sectors);
            if failures > 2 || self.start().is_err() || (self.identity, self.sectors) != card {
                self.off();
                return Err(Error::Read);
            }
        }
        Ok(())
    }
}
