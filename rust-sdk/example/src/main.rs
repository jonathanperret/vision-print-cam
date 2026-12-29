//! A small program on the chip's own library, `jt5295`, without `apx`: a picture drawn by the embedded-graphics crate, the log, the keys, the
//! heap, and a panic. SHUTTER panics on purpose; POWER held 2 s ends the program: back to the camera application if it started it, or off.
#![no_std]
#![no_main]

extern crate alloc;

#[path = "../../apx/src/exit.rs"]
mod exit;

use alloc::{format, string::String, vec::Vec};
use embedded_graphics::{
    mono_font::{MonoTextStyle, ascii::FONT_7X13_BOLD, ascii::FONT_10X20},
    pixelcolor::Rgb888,
    prelude::*,
    primitives::{Circle, Line, PrimitiveStyle, Rectangle, RoundedRectangle, Triangle},
    text::Text,
};
use jt5295::{
    console, end,
    global::Global,
    keys::{self, Key},
    lcd::{self, Order, State},
    println, service, time, usb,
};

const W: usize = 320;
const H: usize = 240;

/// What the screen is fed with: NV21, the brightness of every pixel, then V and U of every four.
#[repr(C, align(32))]
struct Planes {
    luma: [u8; W * H],
    chroma: [u8; W * H / 2],
}
static PLANES: Global<Planes> = Global::new(Planes { luma: [0; W * H], chroma: [0; W * H / 2] });

struct Screen<'a>(&'a mut Planes);

impl Screen<'_> {
    fn pixel(&mut self, x: usize, y: usize, color: Rgb888) {
        if x >= W || y >= H {
            return;
        }
        let (r, g, b) = (color.r() as i32, color.g() as i32, color.b() as i32);
        let at = y / 2 * W + (x & !1);
        self.0.luma[y * W + x] = ((77 * r + 150 * g + 29 * b) >> 8) as u8;
        self.0.chroma[at] = (((128 * r - 107 * g - 21 * b) >> 8) + 128) as u8;
        self.0.chroma[at + 1] = (((-43 * r - 85 * g + 128 * b) >> 8) + 128) as u8;
    }
}
impl OriginDimensions for Screen<'_> {
    fn size(&self) -> Size {
        Size::new(W as u32, H as u32)
    }
}
impl DrawTarget for Screen<'_> {
    type Color = Rgb888;
    type Error = core::convert::Infallible;
    fn draw_iter<I: IntoIterator<Item = Pixel<Rgb888>>>(&mut self, pixels: I) -> Result<(), Self::Error> {
        for Pixel(p, color) in pixels {
            if p.x >= 0 && p.y >= 0 {
                self.pixel(p.x as usize, p.y as usize, color);
            }
        }
        Ok(())
    }
}

const WHITE: Rgb888 = Rgb888::new(255, 255, 255);

fn draw(screen: &mut Screen, note: &str) -> Result<(), core::convert::Infallible> {
    screen.clear(Rgb888::new(0, 0, 32))?;
    const BARS: [(u8, u8, u8); 8] =
        [(255, 255, 255), (255, 255, 0), (0, 255, 255), (0, 255, 0), (255, 0, 255), (255, 0, 0), (0, 0, 255), (0, 0, 0)];
    for (i, (r, g, b)) in BARS.into_iter().enumerate() {
        screen.fill_solid(&Rectangle::new(Point::new(i as i32 * 40, 0), Size::new(40, 48)), Rgb888::new(r, g, b))?;
    }
    Text::new("HELLO FROM RUST", Point::new(10, 76), MonoTextStyle::new(&FONT_10X20, Rgb888::new(255, 160, 0))).draw(screen)?;
    Text::new("no C anywhere, on a JT5295", Point::new(10, 98), MonoTextStyle::new(&FONT_10X20, WHITE)).draw(screen)?;
    Text::new(note, Point::new(10, 120), MonoTextStyle::new(&FONT_10X20, Rgb888::new(160, 255, 160))).draw(screen)?;
    // rings around the middle
    for y in 0..96i32 {
        for x in 0..W as i32 {
            let d = (((x - 160) * (x - 160) + (y - 48) * (y - 48)) as u32 / 48) as u8;
            screen.pixel(x as usize, 144 + y as usize, Rgb888::new(d.wrapping_mul(3) / 2, 0, 64u8.saturating_sub(d)));
        }
    }
    RoundedRectangle::with_equal_corners(Rectangle::new(Point::new(4, 162), Size::new(312, 76)), Size::new(10, 10))
        .into_styled(PrimitiveStyle::with_stroke(WHITE, 2))
        .draw(screen)?;
    Circle::new(Point::new(16, 168), 64).into_styled(PrimitiveStyle::with_fill(Rgb888::new(222, 80, 20))).draw(screen)?;
    Circle::new(Point::new(32, 184), 32).into_styled(PrimitiveStyle::with_fill(Rgb888::new(0, 0, 32))).draw(screen)?;
    Triangle::new(Point::new(100, 230), Point::new(140, 170), Point::new(180, 230))
        .into_styled(PrimitiveStyle::with_stroke(Rgb888::new(0, 255, 128), 3))
        .draw(screen)?;
    for i in 0..8 {
        Line::new(Point::new(196, 230), Point::new(196 + i * 16, 170))
            .into_styled(PrimitiveStyle::with_stroke(Rgb888::new(255 - (i * 30) as u8, (i * 36) as u8, 255), 1))
            .draw(screen)?;
    }
    Text::new("embedded-graphics 0.8", Point::new(86, 156), MonoTextStyle::new(&FONT_7X13_BOLD, Rgb888::new(255, 255, 0))).draw(screen)?;
    Ok(())
}

/// Sends the planes to the screen and waits until they are there.
fn show() -> bool {
    let (luma, chroma) = PLANES.with(|p| (p.luma.as_ptr(), p.chroma.as_ptr()));
    // SAFETY: static planes, and nothing writes them before the wait is over.
    let sent = unsafe { lcd::send(0, 0, W as u32, H as u32, luma, chroma, W as u32) };
    let wait = time::Deadline::after_ms(500);
    while lcd::state() == State::Busy && !wait.passed() {
        service::poll();
    }
    sent && lcd::state() == State::Ready
}

/// What only a working compiler and library get right.
#[inline(never)]
fn checks() -> String {
    let big = core::hint::black_box(0x1234_5678_9abc_def0u64);
    assert_eq!((big / 1_000_000_007, big % 1_000_000_007), (1_311_768_458, 281_411_114));
    assert_eq!(core::hint::black_box(10.0f64) / 4.0, 2.5);
    let mut primes: Vec<u32> = (2..60u32).filter(|n| (2..*n).all(|d| n % d != 0)).collect();
    primes.sort_by(|a, b| b.cmp(a));
    let note = format!("{} primes, top {}, pi {:.2}", primes.len(), primes[0], 355.0f32 / 113.0);
    assert_eq!(note, "17 primes, top 59, pi 3.14");
    note
}

#[panic_handler]
fn panic(info: &core::panic::PanicInfo) -> ! {
    println!("RUST PANIC: {info}");
    // a red bar over the picture
    PLANES.with(|p| {
        p.luma[..W * 24].fill(76);
        p.chroma[..W * 12].as_chunks_mut::<2>().0.fill([255, 85]);
    });
    if lcd::state() == State::Ready {
        show();
    }
    loop {
        service::main(); // the log stays readable over USB
    }
}

#[unsafe(no_mangle)]
pub extern "C" fn main() -> i32 {
    console::init();
    println!("HELLO-RUST: main");
    usb::start();
    keys::start();
    let ready = lcd::start() && lcd::set_order(Order::Landscape);
    println!("HELLO-RUST: display {}", if ready { "ready" } else { "NOT ready" });
    let note = checks();
    println!("HELLO-RUST: checks passed; {note}");
    let Ok(()) = PLANES.with(|p| draw(&mut Screen(p), &note));
    println!("HELLO-RUST: picture {}", if show() { "sent" } else { "NOT sent" });
    println!("HELLO-RUST: idle; SHUTTER panics on purpose, POWER held ends");

    let samples = [0u16; 4];
    let mut power = None; // since when POWER is held
    loop {
        service::main();
        while let Some(event) = keys::next_event() {
            match event.key {
                // An index the compiler cannot see through: the bounds check must fire.
                Key::Shutter if event.pressed => println!("unreachable {}", samples[core::hint::black_box(4)]),
                Key::Power => power = event.pressed.then_some(event.ticks),
                _ => {}
            }
        }
        if power.is_some_and(|since| time::ticks().wrapping_sub(since) >= time::ms(2000)) {
            println!("HELLO-RUST: end{}", if exit::possible() { ", back to the camera application" } else { "" });
            exit::to_camera_app();
            lcd::backlight(false);
            keys::wait_for_release();
            end::power_off();
            power = None; // it could not
        }
    }
}
