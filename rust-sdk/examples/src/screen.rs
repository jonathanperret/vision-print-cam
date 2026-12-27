//! Text, shapes and colours on the screen, with a ball that moves. POWER held two seconds ends the program.
//! Features of `apx`: none.
#![no_std]
#![no_main]
use apx::{
    Board,
    display::{Idx, Palette, Rgb},
};
use embedded_graphics::{
    mono_font::{MonoTextStyle, ascii::FONT_10X20},
    prelude::*,
    primitives::{Circle, PrimitiveStyle, Rectangle},
    text::Text,
};

// A pixel is a number, and the palette says which colour each number is.
const NIGHT: Idx = Idx(0);
const WHITE: Idx = Idx(1);
const ORANGE: Idx = Idx(2);
/// The first of 64 colours that go from blue to pink.
const SKY: u8 = 64;

#[unsafe(no_mangle)]
pub extern "C" fn main() -> i32 {
    let mut board = Board::init();
    let mut palette = Palette::black();
    palette.set(NIGHT.0, Rgb::new(10, 15, 40));
    palette.set(WHITE.0, Rgb::new(255, 255, 255));
    palette.set(ORANGE.0, Rgb::new(255, 140, 0));
    palette.gradient(SKY, SKY + 63, &[Rgb::new(30, 60, 200), Rgb::new(255, 120, 180)]);
    board.display.set_palette(&palette);

    let (mut x, mut step) = (0, 3);
    while !board.quit_asked() {
        apx::service(); // the keys, the screen, the sound and USB: at every turn
        let frame = &mut board.frame;
        let Ok(()) = frame.clear(NIGHT);
        let Ok(_) = Text::new("Hello, camera!", Point::new(90, 40), MonoTextStyle::new(&FONT_10X20, WHITE)).draw(frame);
        for i in 0..64 {
            let Ok(()) = frame.fill_solid(&Rectangle::new(Point::new(i * 5, 70), Size::new(5, 60)), Idx(SKY + i as u8));
        }
        let Ok(()) = Circle::new(Point::new(x, 160), 50).into_styled(PrimitiveStyle::with_fill(ORANGE)).draw(frame);
        board.display.present(&board.frame); // waits for the picture before
        x += step;
        if !(0..=270).contains(&x) {
            step = -step;
        }
    }
    apx::exit()
}
