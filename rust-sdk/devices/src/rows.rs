//! Prints lines made one by one (`Printer::print_rows`) in ways a program should not, for the emulator:
//!
//!   SHUTTER  54 lines, each made in 0.35 s: longer in all than any other job may last
//!   PRINT    600 lines, for a head that warms up, then gets too hot
//!   BACK     a line that never ends: the watchdog's business
#![no_std]
#![no_main]

use apx::{
    Board, Key,
    printer::{MAX_ROWS, Printer},
    println,
    time::Instant,
};

/// Every grey; `tools/check_rows.py` makes the same.
fn grey(line: u32, dot: usize) -> u8 {
    (line as usize * 5 + dot * 3) as u8
}

#[unsafe(no_mangle)]
pub extern "C" fn main() -> i32 {
    let mut printer = Printer::init();
    let mut board = Board::init();
    if let Ok(p) = &mut printer {
        let none = p.print_rows(0, 80, &mut |_, _| panic!("no line was asked"));
        let many = p.print_rows(MAX_ROWS + 1, 80, &mut |_, _| panic!("too many lines were asked"));
        println!("rows: {none:?}, {many:?}");
    }
    while !board.quit_asked() {
        apx::service();
        let Some(event) = board.keys.next_event().filter(|e| e.pressed) else { continue };
        let (lines, ms) = match event.key {
            Key::Shutter => (54, 350),
            Key::Print => (600, 0),
            Key::Back => (20, u32::MAX),
            _ => continue,
        };
        let Ok(printer) = &mut printer else { continue };
        let mut heated = 0;
        let result = printer.print_rows(lines, 80, &mut |line, row| {
            for (dot, v) in row.iter_mut().enumerate() {
                *v = grey(line, dot);
                heated += 32u32.saturating_sub((*v as u32).div_ceil(8));
            }
            let from = Instant::now();
            while from.ms_since() < ms && (line == 5 || ms != u32::MAX) {}
        });
        println!("rows: {result:?}; made to heat {heated}");
    }
    apx::exit()
}
