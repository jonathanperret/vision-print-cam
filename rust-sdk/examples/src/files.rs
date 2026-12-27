//! Files on the memory card: SHUTTER adds a line to `/NOTES/LOG.TXT`, reads the file back, and lists the card in the log (`cargo vpc apxd`).
//! POWER held two seconds ends the program. Features of `apx`: `card`.
#![no_std]
#![no_main]
extern crate alloc;
use alloc::string::String;
use apx::{
    Board, Key,
    card::{Card, CardError, Mode},
    println,
};
use core::fmt::Write;

fn add_line(number: u32) -> Result<(), CardError> {
    // Mounted for this only: the card can be taken out at any other time. It is unmounted when `card` goes.
    let card = Card::mount()?;
    match card.create_dir("/NOTES") {
        Ok(()) | Err(CardError::Exists) => {}
        Err(e) => return Err(e),
    }
    let mut file = card.open_with("/NOTES/LOG.TXT", Mode::Append)?;
    if writeln!(file, "line {number}, {} KB free", card.free_bytes()? >> 10).is_err() {
        println!("files: not written");
    }
    file.close()?; // says whether the last of it reached the card

    let text = card.read("/NOTES/LOG.TXT")?;
    println!("files: the last line is \"{}\"", String::from_utf8_lossy(&text).lines().last().unwrap_or(""));
    for entry in card.read_dir("/")? {
        let entry = entry?;
        println!("files: /{}{} {} bytes", entry.name, if entry.is_dir { "/" } else { "" }, entry.size);
    }
    card.unmount()
}

#[unsafe(no_mangle)]
pub extern "C" fn main() -> i32 {
    let mut board = Board::init();
    let mut number = 0;
    while !board.quit_asked() {
        apx::service();
        while let Some(event) = board.keys.next_event() {
            if event.key == Key::Shutter && event.pressed {
                number += 1;
                match add_line(number) {
                    Ok(()) => println!("files: line {number} added"),
                    Err(CardError::NoCard) => println!("files: there is no card"),
                    Err(e) => println!("files: {e:?}"),
                }
            }
        }
    }
    apx::exit()
}
