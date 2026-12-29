//! The 2 MiB SPI flash, **read only**: the two commands below are all this file can send. The register sequence is the stock firmware's
//! (set-up 0x02029e74 at 6 MHz, bytes 0x0202a094 and 0x0202a0e8, blocks 0x0202a1f4, chip select 0x0202a2ac).
//!
//! [`Flash::read`] waits for what it reads; [`Flash::ask`] does not. At 6 MHz as the stock firmware, or at 18 ([`Flash::fast`]).
//!
//! Written after `spi.c` of matu6968's [appotech-sdk](https://github.com/matu6968/appotech-sdk), and this camera's firmware: MIT licence, ../../LICENSE-appotech-sdk.
use crate::{cache, global::Global, service, spr, time};

/// Bytes in the flash.
pub const SIZE: u32 = 0x20_0000;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Error {
    /// A [`Flash`] is already open.
    InUse,
    /// The range does not fit in the flash.
    OutOfRange,
    Timeout,
    /// No chip answers.
    Hardware,
}

#[derive(Clone, Copy)]
enum Command {
    Read = 0x03,
    Id = 0x9f,
}

const CONTROL: u32 = 0x9000;
const DMA: u32 = 0x900c;
const START: u32 = 0x9244;
const DONE: u32 = 0x9248;
const DATA: u32 = 0x9250;
/// The clock is a quarter of the CPU's / (this + 1): 36 MHz / (this + 1) at 144 MHz.
const DIVIDER: u32 = 0x924c;
/// 6 MHz
const SLOW: u32 = 6_000_000;
/// 18 MHz: every byte right on a camera with chip 0x5e4015; with 0 nearly every one was wrong (docs/hardware/soc/spi-flash.md).
const FAST: u32 = 18_000_000;
/// For this rate or the next below.
const fn divider_at(cpu: u32, hz: u32) -> u32 {
    (cpu / 4).div_ceil(hz) - 1
}
const _: () = assert!(divider_at(crate::clock::CPU_HZ, SLOW) == 5 && divider_at(crate::clock::CPU_HZ, FAST) == 1);
fn divider(hz: u32) -> u32 {
    divider_at(crate::clock::hz(), hz)
}
const RECEIVE: u32 = 0x80;
const DESELECT: u32 = 0x4000;
/// The most in one command, so that the rest of the program is served in between: 5.5 ms.
const PIECE: usize = 4096;

/// What the set-up changes of registers that are not the controller's own: the clock, its clock gate, the route, and the pins PA8, PA10, PA11.
const SHARED: [(u32, u32); 7] =
    [(0x8850, 0xf000_0000), (0x8844, 8), (0x8840, 1 << 20), (0x8344, 3 << 20), (0x8100, 0xd00), (0x8040, 0xd00), (0x8000, 0x400)];
/// Those as they were, while the flash is open.
static SAVED: Global<Option<[u32; SHARED.len()]>> = Global::new(None);

fn set_up() {
    SAVED.set(Some(SHARED.map(|(register, _)| spr::read(register))));
    for ((register, mask), value) in SHARED.into_iter().zip([0x3000_0000, 0, 0, 1 << 20, 0xd00, 0, 0x400]) {
        spr::update(register, mask, value);
    }
    spr::write(CONTROL, 0x0111_5005);
    for register in [0x9004, 0x9008, DMA] {
        spr::write(register, 0);
    }
    spr::write(START, 0x03ff_0000);
    spr::write(DONE, 0);
    spr::write(DIVIDER, divider(SLOW));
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
}
fn stop() {
    if let Some(saved) = SAVED.get() {
        end_block();
        spr::set(CONTROL, DESELECT);
        spr::clear(CONTROL, 1);
        for ((register, mask), value) in SHARED.into_iter().zip(saved) {
            spr::update(register, mask, value);
        }
        SAVED.set(None);
    }
}

fn wait(flag: u32, ticks: u32) -> Result<(), Error> {
    time::wait_while(ticks, || spr::read(DONE) & flag == 0).then_some(()).ok_or(Error::Timeout)
}
fn send(byte: u8) -> Result<(), Error> {
    spr::clear(CONTROL, RECEIVE);
    spr::write(DATA, byte as u32);
    spr::write(START, 1);
    wait(1, 164)
}
fn receive() -> Result<u8, Error> {
    spr::set(CONTROL, RECEIVE);
    spr::write(DATA, 0xff);
    spr::write(START, 1);
    wait(1, 164)?;
    Ok(spr::read(DATA) as u8)
}
/// Whole cache lines, by DMA: they arrive by themselves, and [`DONE`] says when.
fn start_block(to: u32, length: usize) {
    cache::invalidate(to, length);
    spr::set(CONTROL, 2);
    spr::set(DMA, 0x85);
    spr::write(0x9254, length as u32 / 4 - 1);
    spr::write(0x9258, to);
    spr::write(0x925c, 0x0600_0000);
    spr::write(START, 0x2_0000);
    spr::write(START, 2);
}
fn receive_block(to: &mut [u8]) -> Result<(), Error> {
    start_block(to.as_mut_ptr() as u32, to.len());
    let done = wait(2, time::ms(100));
    end_block();
    cache::invalidate_slice(to);
    done
}
fn end_block() {
    spr::clear(CONTROL, 2);
    spr::clear(DMA, 0xc_00ff);
}
/// One command from chip select to chip select.
fn command(what: Command, then: impl FnOnce() -> Result<(), Error>) -> Result<(), Error> {
    spr::clear(CONTROL, DESELECT);
    let result = send(what as u8).and_then(|()| then());
    spr::set(CONTROL, DESELECT);
    result
}
fn send_address(address: u32) -> Result<(), Error> {
    [16, 8, 0].into_iter().try_for_each(|shift| send((address >> shift) as u8))
}
fn read_piece(address: u32, to: &mut [u8]) -> Result<(), Error> {
    command(Command::Read, || {
        send_address(address)?;
        // the ends of a buffer that are not whole cache lines, byte by byte
        let first = to.as_ptr().align_offset(cache::LINE).min(to.len());
        let (head, rest) = to.split_at_mut(first);
        let (lines, tail) = rest.split_at_mut(rest.len() / cache::LINE * cache::LINE);
        for byte in head {
            *byte = receive()?;
        }
        if !lines.is_empty() {
            receive_block(lines)?;
        }
        for byte in tail {
            *byte = receive()?;
        }
        Ok(())
    })
}

/// The flash, open for reading. Dropping it puts the shared registers back.
pub struct Flash {
    jedec: u32,
}
impl Flash {
    /// Any chip is accepted, as by the stock firmware: this model of camera is not always fitted with the same one.
    pub fn open() -> Result<Flash, Error> {
        if SAVED.get().is_some() {
            return Err(Error::InUse);
        }
        set_up();
        service::on_stop(stop);
        let mut flash = Flash { jedec: 0 };
        command(Command::Id, || {
            for _ in 0..3 {
                flash.jedec = flash.jedec << 8 | receive()? as u32;
            }
            Ok(())
        })?;
        if matches!(flash.jedec, 0 | 0xff_ffff) { Err(Error::Hardware) } else { Ok(flash) }
    }
    /// Fills `to` from `address` on.
    pub fn read(&mut self, address: u32, to: &mut [u8]) -> Result<(), Error> {
        if address > SIZE || to.len() > (SIZE - address) as usize {
            return Err(Error::OutOfRange);
        }
        let mut at = address;
        for piece in to.chunks_mut(PIECE) {
            read_piece(at, piece)?;
            at += piece.len() as u32;
            service::poll();
        }
        Ok(())
    }
    /// Three times as fast, or as the stock firmware again.
    pub fn fast(&mut self, on: bool) {
        spr::write(DIVIDER, divider(if on { FAST } else { SLOW }));
    }
    /// Asks for the bytes from `address` on, whole cache lines, which arrive by themselves: 1.8 ms for 4 KB when [`fast`](Self::fast). Nothing else
    /// may be asked of the flash before [`arrived`](Self::arrived) has said so.
    ///
    /// # Safety
    /// `to..to + length` is memory that nobody uses until then.
    pub unsafe fn ask(&mut self, address: u32, to: *mut u8, length: usize) -> Result<(), Error> {
        let whole = |n: usize| n % cache::LINE == 0;
        if address > SIZE || length > (SIZE - address) as usize || length == 0 || !whole(length) || !whole(to as usize) {
            return Err(Error::OutOfRange);
        }
        spr::clear(CONTROL, DESELECT);
        send(Command::Read as u8).and_then(|()| send_address(address)).inspect_err(|_| spr::set(CONTROL, DESELECT))?;
        start_block(to as u32, length);
        Ok(())
    }
    /// Whether what was asked for is there. Once it is, it may be read.
    ///
    /// # Safety
    /// `to` and `length` are those of [`ask`](Self::ask).
    pub unsafe fn arrived(&mut self, to: *mut u8, length: usize) -> bool {
        if spr::read(DONE) & 2 == 0 {
            return false;
        }
        end_block();
        spr::set(CONTROL, DESELECT);
        cache::invalidate(to as u32, length);
        true
    }
    /// The chip's JEDEC number (`0x5e4015` on this project's camera, `0x856015` on another of the same model).
    pub fn jedec(&self) -> u32 {
        self.jedec
    }
}
impl Drop for Flash {
    fn drop(&mut self) {
        stop();
    }
}
