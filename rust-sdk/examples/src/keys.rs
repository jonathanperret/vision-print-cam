//! The keys, in the two ways there are to read them: presses and releases one at a time, and all those held together.
//! The screen shows both; POWER held two seconds ends the program. Features of `apx`: none (`card`: this camera's own calibration).
#![no_std]
#![no_main]
extern crate alloc;
use alloc::{format, string::String};
use apx::{
    Board, Key,
    display::{Idx, Palette, Rgb},
    multikeys::{self, HeldKeys},
    println,
};
use embedded_graphics::{
    mono_font::{MonoTextStyle, ascii::FONT_10X20},
    prelude::*,
    text::Text,
};

const KEYS: [Key; 7] = [Key::Up, Key::Down, Key::Back, Key::M, Key::Shutter, Key::Print, Key::Power];

#[unsafe(no_mangle)]
pub extern "C" fn main() -> i32 {
    let mut board = Board::init();
    let mut palette = Palette::black();
    palette.set(1, Rgb::new(255, 255, 255));
    board.display.set_palette(&palette);
    // The seven keys share one wire: which are down is worked out from its voltage, a little different on each camera.
    let mut held = HeldKeys::new(&multikeys::calibration());
    let mut last = String::from("press a key");
    let mut before = held.keys();

    while !board.quit_asked() {
        apx::service();
        // One at a time: for menus, and for all that happens once for each press. Two keys held together may pass for a third one here.
        while let Some(event) = board.keys.next_event() {
            last = format!("{} {}", event.key.name(), if event.pressed { "pressed" } else { "released" });
            println!("keys: {last}");
        }
        // All those down now: for games.
        let now = held.read();
        let mut together = String::from("held:");
        for key in KEYS.into_iter().filter(|key| now.held(*key)) {
            together += " ";
            together += key.name();
        }
        if now != before {
            before = now;
            println!("keys: {together}");
        }

        let Ok(()) = board.frame.clear(Idx(0));
        let style = MonoTextStyle::new(&FONT_10X20, Idx(1));
        let Ok(_) = Text::new(&last, Point::new(20, 80), style).draw(&mut board.frame);
        let Ok(_) = Text::new(&together, Point::new(20, 140), style).draw(&mut board.frame);
        board.display.present(&board.frame);
    }
    apx::exit()
}
