//! The CPU at 192 MHz in place of 144: the same loop is timed before and after, and SHUTTER plays a note, of the same pitch as ever.
//! POWER held two seconds ends the program, and the library sets the clock back. Features of `apx`: none (`sound` for the note).
#![no_std]
#![no_main]
use apx::{
    Board, Key, cpu, println,
    sound::{self, Tone, Wave},
    time,
};
use core::hint::black_box;

/// Ticks of 1/32768 s for a loop that is all in the instruction cache: only the CPU's clock counts. A program that waits for the RAM gains less.
fn turns() -> u32 {
    let start = time::ticks();
    for i in 0..1_000_000u32 {
        black_box(i);
    }
    time::ticks() - start
}

#[unsafe(no_mangle)]
pub extern "C" fn main() -> i32 {
    let before = turns();
    // Before Board::init: each device sets itself up for the clock it finds.
    let changed = cpu::faster();
    let after = turns();

    let mut board = Board::init();
    println!("faster: {changed}, {} MHz, {} % of the speed", cpu::hz() / 1_000_000, before * 100 / after);

    while !board.quit_asked() {
        apx::service();
        while let Some(event) = board.keys.next_event() {
            if event.pressed && event.key == Key::Shutter {
                sound::play(0, Tone::new(Wave::Triangle, 440, 500));
            }
        }
    }
    apx::exit()
}
