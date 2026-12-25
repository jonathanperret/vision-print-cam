//! The only code here that can change the flash, grown from ../../flashtest/src/spi.rs. What a program may change is data ([`Allowed`]),
//! checked in [`change`], the one function that sends write enable, as is the chip's identity. No chip erase, no block erase, no write of
//! the status registers: those commands are not in [`Command`].
//!
//! Reading the flash's contents is jt5295's driver, [`read`] here being only the check of this file's own way to it; the register sequence
//! is its own (stock 0x02029e74, 0x0202a094, 0x0202a2ac).
use core::ops::Range;
use jt5295::{spr, time};

/// The two chips this camera has been seen with.
pub const CHIPS: [u32; 2] = [0x5e_4015, 0x85_6015];
const SECTOR: u32 = 4096;

/// What a program may change.
pub struct Allowed {
    /// Whole sectors that may be erased and programmed.
    pub sectors: &'static [Range<u32>],
    /// Places outside them that may be programmed, without an erase, with exactly these bytes.
    pub words: &'static [(u32, [u8; 4])],
}

impl Allowed {
    fn sector(&self, address: u32) -> bool {
        self.sectors.iter().any(|r| r.contains(&address))
    }
}

#[derive(Clone, Copy)]
enum Command {
    Program = 0x02,
    Read = 0x03,
    Status1 = 0x05,
    WriteEnable = 0x06,
    Erase = 0x20,
    Status2 = 0x35,
    Id = 0x9f,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Error {
    /// Not a place this program may change.
    Place,
    Chip(u32),
    /// The controller did not finish a byte.
    Controller,
    /// The chip did not take "write enable".
    NotEnabled,
    /// Still busy after the longest time allowed.
    Busy,
}

pub enum Change<'a> {
    /// At most to the end of the 256-byte page.
    Program(u32, &'a [u8]),
    /// The 4 KB sector that begins here.
    Erase(u32),
}

const CONTROL: u32 = 0x9000;
const DMA: u32 = 0x900c;
const START: u32 = 0x9244;
const DONE: u32 = 0x9248;
const DATA: u32 = 0x9250;
const RECEIVE: u32 = 0x80;
const DESELECT: u32 = 0x4000;
const SHARED: [(u32, u32); 7] =
    [(0x8850, 0xf000_0000), (0x8844, 8), (0x8840, 1 << 20), (0x8344, 3 << 20), (0x8100, 0xd00), (0x8040, 0xd00), (0x8000, 0x400)];

/// Runs `f` with the controller set up, and puts the shared registers back.
fn with_controller<T>(f: impl FnOnce() -> Result<T, Error>) -> Result<T, Error> {
    let saved = SHARED.map(|(register, _)| spr::read(register));
    for ((register, mask), value) in SHARED.into_iter().zip([0x3000_0000, 0, 0, 1 << 20, 0xd00, 0, 0x400]) {
        spr::update(register, mask, value);
    }
    spr::write(CONTROL, 0x0111_5005);
    for register in [0x9004, 0x9008, DMA] {
        spr::write(register, 0);
    }
    spr::write(START, 0x03ff_0000);
    spr::write(DONE, 0);
    spr::write(0x924c, 36_000_000 / 6_000_000 - 1);
    for register in [DATA, 0x9254, 0x9258, 0x925c] {
        spr::write(register, 0);
    }
    spr::write(0x9260, 0xffff);
    spr::write(0x9264, !0);
    spr::write(0x9268, 0);
    spr::write(0x9270, 0x0fff_ffff);
    spr::write(0x926c, 0x0fff_ffff);
    for register in [0x9274, 0x9278, 0x927c] {
        spr::write(register, 0);
    }
    let result = f();
    spr::set(CONTROL, DESELECT);
    spr::clear(CONTROL, 1);
    for ((register, mask), value) in SHARED.into_iter().zip(saved) {
        spr::update(register, mask, value);
    }
    result
}

fn byte(out: u8, receive: bool) -> Result<u8, Error> {
    if receive {
        spr::set(CONTROL, RECEIVE);
    } else {
        spr::clear(CONTROL, RECEIVE);
    }
    spr::write(DATA, out as u32);
    spr::write(START, 1);
    if !time::wait_while(164, || spr::read(DONE) & 1 == 0) {
        return Err(Error::Controller);
    }
    Ok(spr::read(DATA) as u8)
}

/// One command from chip select to chip select.
fn command(what: Command, address: Option<u32>, out: &[u8], into: &mut [u8]) -> Result<(), Error> {
    spr::clear(CONTROL, DESELECT);
    let result = (|| {
        byte(what as u8, false)?;
        if let Some(address) = address {
            for shift in [16, 8, 0] {
                byte((address >> shift) as u8, false)?;
            }
        }
        for &b in out {
            byte(b, false)?;
        }
        for b in into {
            *b = byte(0xff, true)?;
        }
        Ok(())
    })();
    spr::set(CONTROL, DESELECT);
    result
}

fn answer<const N: usize>(what: Command) -> Result<[u8; N], Error> {
    let mut into = [0; N];
    command(what, None, &[], &mut into)?;
    Ok(into)
}

/// Status registers 1 and 2.
pub fn status() -> Result<(u8, u8), Error> {
    with_controller(|| Ok((answer::<1>(Command::Status1)?[0], answer::<1>(Command::Status2)?[0])))
}

/// Reads by the same way of sending an address as the writes, so that it can be held against jt5295's own reading before the first one.
pub fn read(address: u32, into: &mut [u8]) -> Result<(), Error> {
    with_controller(|| command(Command::Read, Some(address), &[], into))
}

/// Makes one change, and waits for the chip to finish it.
pub fn change(allowed: &Allowed, what: Change) -> Result<(), Error> {
    let (command_, address, data, longest) = match what {
        Change::Program(address, data) => {
            let in_page = !data.is_empty() && data.len() <= 256 - (address as usize & 255);
            let in_sector = in_page && allowed.sector(address) && allowed.sector(address + data.len() as u32 - 1);
            let word = allowed.words.iter().any(|(at, bytes)| *at == address && bytes[..] == *data);
            if !(in_sector || in_page && word) {
                return Err(Error::Place);
            }
            (Command::Program, address, data, time::ms(50))
        }
        Change::Erase(address) => {
            if address % SECTOR != 0 || !allowed.sector(address) {
                return Err(Error::Place);
            }
            (Command::Erase, address, &[][..], time::ms(2000))
        }
    };
    with_controller(|| {
        let [a, b, c] = answer::<3>(Command::Id)?;
        let chip = u32::from_be_bytes([0, a, b, c]);
        if !CHIPS.contains(&chip) {
            return Err(Error::Chip(chip));
        }
        command(Command::WriteEnable, None, &[], &mut [])?;
        if answer::<1>(Command::Status1)?[0] & 2 == 0 {
            return Err(Error::NotEnabled);
        }
        command(command_, Some(address), data, &mut [])?;
        let start = time::ticks();
        while answer::<1>(Command::Status1)?[0] & 1 != 0 {
            if time::ticks().wrapping_sub(start) > longest {
                return Err(Error::Busy);
            }
            jt5295::watchdog::poll();
        }
        Ok(())
    })
}
