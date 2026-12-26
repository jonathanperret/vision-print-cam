//! The camera application as the flash holds it (tools/flash_image.py), its file as it is: read and put in its place, as the starter does at
//! power-on (../../../flashboot), which this never enters. The registers are those of ../../../jt5295/src/flash.rs. 4 KB are put in their place while
//! the next 4 KB arrive. In the loader's place (../kernel.ld).
use crate::{WORK, api::Error, app::Program};
use jt5295::{cache, spr::fixed, time, watchdog};

/// The file's place in the flash and the most it can take: up to the settings.
const PROGRAM_AT: u32 = 0x0e_3000;
const PROGRAM_MOST: u32 = 0x1f_8000 - PROGRAM_AT;
/// Nothing of a program that goes in the flash is from here on (flash_image.py).
const TOP: u32 = 0x0234_0000;
/// Two halves by turns.
const CHUNKS: u32 = WORK + 0x6000;
const CHUNK: u32 = 4096;

const CONTROL: u32 = 0x9000;
const DMA: u32 = 0x900c;
const START: u32 = 0x9244;
const DONE: u32 = 0x9248;
const DATA: u32 = 0x9250;
const RECEIVE: u32 = 0x80;
const DESELECT: u32 = 0x4000;

#[inline(always)]
fn swap<const REGISTER: u32>(mask: u32, value: u32) -> u32 {
    let before = fixed::read::<REGISTER>();
    fixed::write::<REGISTER>(before & !mask | value & mask);
    before
}
/// The registers that are not the controller's own; what they were.
#[inline(never)]
fn shared(v: &[u32; 7]) -> [u32; 7] {
    [
        swap::<0x8850>(0xf000_0000, v[0]),
        swap::<0x8844>(8, v[1]),
        swap::<0x8840>(1 << 20, v[2]),
        swap::<0x8344>(3 << 20, v[3]),
        swap::<0x8100>(0xd00, v[4]),
        swap::<0x8040>(0xd00, v[5]),
        swap::<0x8000>(0x400, v[6]),
    ]
}
fn set_up(divider: u32) {
    fixed::write::<CONTROL>(0x0111_5005);
    fixed::write::<0x9004>(0);
    fixed::write::<0x9008>(0);
    fixed::write::<DMA>(0);
    fixed::write::<START>(0x03ff_0000);
    fixed::write::<DONE>(0);
    fixed::write::<0x924c>(divider); // 36 MHz / (this + 1)
    fixed::write::<DATA>(0);
    fixed::write::<0x9254>(0);
    fixed::write::<0x9258>(0);
    fixed::write::<0x925c>(0);
    fixed::write::<0x9260>(0xffff);
    fixed::write::<0x9264>(!0);
    fixed::write::<0x9268>(0);
    fixed::write::<0x9270>(0x0fff_ffff);
    fixed::write::<0x926c>(0x0fff_ffff);
    fixed::write::<0x9274>(0);
    fixed::write::<0x9278>(0);
    fixed::write::<0x927c>(0);
}
fn wait(flag: u32, ticks: u32) -> bool {
    time::wait_while(ticks, || fixed::read::<DONE>() & flag == 0)
}

/// Asks for the 4 KB at `at` in the program's file; they arrive by themselves. False if the chip's controller does not answer.
fn ask(at: u32) -> bool {
    let from = PROGRAM_AT + at;
    fixed::clear::<CONTROL>(DESELECT);
    let mut good = true;
    for byte in [3, from >> 16, from >> 8, from] {
        fixed::clear::<CONTROL>(RECEIVE);
        fixed::write::<DATA>(byte & 0xff);
        fixed::write::<START>(1);
        good &= wait(1, 164);
    }
    let to = chunk(at);
    cache::invalidate(to, CHUNK as usize);
    fixed::set::<CONTROL>(2);
    fixed::set::<DMA>(0x85);
    fixed::write::<0x9254>(CHUNK / 4 - 1);
    fixed::write::<0x9258>(to);
    fixed::write::<0x925c>(0x0600_0000);
    fixed::write::<START>(0x2_0000);
    fixed::write::<START>(2);
    good
}
fn arrived(at: u32) -> bool {
    let good = wait(2, time::ms(100));
    fixed::clear::<CONTROL>(2);
    fixed::clear::<DMA>(0xc_00ff);
    fixed::set::<CONTROL>(DESELECT);
    cache::invalidate(chunk(at), CHUNK as usize);
    good
}
fn chunk(at: u32) -> u32 {
    CHUNKS + (at & CHUNK)
}

/// The application in its place, checked; `program` then has its entry. Everything in the RAM but the kernel and its stack is written over.
/// Read at 18 MHz; if that is not whole, once more at 6.
#[inline(never)]
pub fn load(program: &mut Program) -> Result<(), Error> {
    let before = shared(&[0x3000_0000, 0, 0, 1 << 20, 0xd00, 0, 0x400]);
    let mut result = Err(Error::Damaged);
    for divider in [1, 5] {
        set_up(divider);
        result = program.from_chunks(PROGRAM_MOST, TOP, CHUNK, chunk, ask, |at| {
            watchdog::poll();
            time::ticks();
            arrived(at)
        });
        if result.is_ok() {
            break;
        }
    }
    fixed::clear::<CONTROL>(1);
    shared(&before);
    result
}
