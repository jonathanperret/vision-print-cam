//! The screen in both orders, a part of it, and the tearing effect. Every step shows about a second.
#![no_std]
#![no_main]
extern crate alloc;
use alloc::boxed::Box;
use jt5295::{
    console, end,
    lcd::{self, Order, State},
    println, service, time,
};

#[panic_handler]
fn panic(info: &core::panic::PanicInfo) -> ! {
    println!("PANIC: {info}");
    console::flush();
    loop {}
}

const PITCH: usize = 320;
#[repr(C, align(32))]
struct Planes {
    luma: [u8; PITCH * 320],
    chroma: [u8; PITCH * 160],
}
static PLANES: jt5295::global::Global<Planes> = jt5295::global::Global::new(Planes { luma: [0; PITCH * 320], chroma: [128; PITCH * 160] });

/// Eight bars across, darker downwards, and a white square in the first corner.
fn draw(width: usize, height: usize) {
    const BARS: [[u8; 3]; 8] = [[255, 128, 128], [225, 0, 148], [179, 171, 0], [149, 43, 21], [105, 212, 234], [76, 84, 255], [29, 255, 107], [0, 128, 128]];
    PLANES.with(|p| {
        for y in 0..height {
            for x in 0..width {
                let corner = x < 24 && y < 24;
                let [l, u, v] = if corner { [255, 128, 128] } else { BARS[x * 8 / width] };
                p.luma[y * PITCH + x] = if corner { l } else { (l as usize * (height - y / 2) / height) as u8 };
                if (x | y) & 1 == 0 {
                    p.chroma[y / 2 * PITCH + x..][..2].copy_from_slice(&[v, u]);
                }
            }
        }
    });
}
fn send(x: u32, y: u32, width: u32, height: u32) {
    let (luma, chroma) = PLANES.with(|p| (p.luma.as_ptr(), p.chroma.as_ptr()));
    // SAFETY: the planes are written by `draw` only, after `wait`.
    let taken = unsafe { lcd::send(x, y, width, height, luma, chroma, PITCH as u32) };
    assert!(taken);
    assert!(!unsafe { lcd::send(x, y, width, height, luma, chroma, PITCH as u32) }, "taken while busy");
    wait();
    println!("lcd: {width} x {height} at {x}, {y} in {:?}: {} ticks", lcd::order(), lcd::last_transfer_ticks());
}
fn wait() {
    while lcd::state() == State::Busy {
        service::poll();
    }
    assert!(lcd::state() == State::Ready);
}

#[unsafe(no_mangle)]
pub extern "C" fn main() -> i32 {
    console::init();
    let from = time::ticks();
    println!("lcd: started {} in {} ticks", lcd::start(), time::ticks() - from);
    draw(320, 240);
    send(0, 0, 320, 240);
    time::delay_ms(1000);
    send(100, 60, 64, 32);
    time::delay_ms(1000);
    assert!(lcd::set_order(Order::Panel));
    draw(240, 320);
    println!("lcd: tearing effect {}", lcd::set_te_sync(true));
    for _ in 0..4 {
        send(0, 0, 240, 320);
    }
    println!("lcd: {:?}", lcd::te_info());
    time::delay_ms(1000);
    lcd::backlight(false);
    println!("lcd: again {}", lcd::start());
    let bad = Box::new([0u8; 8]);
    assert!(!unsafe { lcd::send(0, 0, 320, 240, bad.as_ptr(), bad.as_ptr().wrapping_add(1), 320) });
    draw(320, 240);
    assert!(lcd::set_order(Order::Landscape));
    send(0, 0, 320, 240);
    println!("lcd: {} pictures, {} timeouts; done", lcd::transfers(), lcd::timeouts());
    console::flush();
    time::delay_ms(500);
    end::to_loader();
    0
}
