//! PRINT prints a small page: a line of text and the greys the paper can show, 2.5 mm of it. POWER held two seconds ends the program.
//! Features of `apx`: `printer`.
#![no_std]
#![no_main]
use apx::{
    Board, Key, println,
    printer::{DOTS, Page, Printer},
};
use embedded_graphics::{
    mono_font::{MonoTextStyle, ascii::FONT_9X15_BOLD},
    pixelcolor::Gray8,
    prelude::*,
    primitives::Rectangle,
    text::Text,
};

/// Eight lines are a millimetre.
const LINES: usize = 20;

/// The page is drawn on as the screen is. It is as wide as the paper, 384 dots, from black (0) to white (255).
fn compose(page: &mut Page) {
    page.reset(LINES);
    let Ok(_) = Text::new("Hello, paper!", Point::new(4, 14), MonoTextStyle::new(&FONT_9X15_BOLD, Gray8::BLACK)).draw(page);
    for i in 0..16 {
        let place = Rectangle::new(Point::new(DOTS as i32 - 16 * 14 + 14 * i, 0), Size::new(14, LINES as u32));
        let Ok(()) = page.fill_solid(&place, Gray8::new(17 * i as u8));
    }
}

#[unsafe(no_mangle)]
pub extern "C" fn main() -> i32 {
    // Before the rest: it makes sure that the print head is off.
    let mut printer = Printer::init();
    let mut board = Board::init();
    let mut page = Page::take(LINES).expect("one page");
    println!("print: printer {:?}", printer.as_ref().map(|_| "ready"));

    while !board.quit_asked() {
        apx::service();
        while let Some(event) = board.keys.next_event() {
            if event.key == Key::Print && event.pressed
                && let Ok(printer) = &mut printer
            {
                compose(&mut page);
                // Comes back when the paper has stopped. The errors are what one expects: no paper, too hot..
                println!("print: {:?}", printer.print(&page));
            }
        }
    }
    apx::exit()
}
