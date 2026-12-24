//! The camera as a webcam with test pictures, two in turn for each size, and a tone of 1 kHz for its microphone. Over when the computer goes;
//! then the debug link is back.
#![no_std]
use jt5295::{console, end, println, service, time, usb::video};

#[panic_handler]
fn panic(info: &core::panic::PanicInfo) -> ! {
    println!("PANIC: {info}");
    console::flush();
    loop {}
}

static PICTURES: [[&[u8]; 2]; 2] = [
    [include_bytes!("640x480-1.jpg"), include_bytes!("640x480-2.jpg")],
    [include_bytes!("320x240-1.jpg"), include_bytes!("320x240-2.jpg")],
];
/// A turn of the tone: 32 samples at 32 kHz.
static TONE: [i16; 32] = [
    0, 390, 765, 1111, 1414, 1663, 1848, 1962, 2000, 1962, 1848, 1663, 1414, 1111, 765, 390, 0, -390, -765, -1111, -1414, -1663, -1848, -1962, -2000,
    -1962, -1848, -1663, -1414, -1111, -765, -390,
];

#[unsafe(no_mangle)]
pub extern "C" fn main() -> i32 {
    console::init();
    video::start();
    let (mut turns, mut last, mut picture, mut before) = (0u32, time::ticks(), time::ticks(), (false, false));
    let mut gone = None;
    loop {
        service::poll();
        service::waiting();
        let now = (video::watching(), video::listening());
        if now != before {
            println!("webcam: watched {}, heard {}; {:?} every {} us; frames {:?}", now.0, now.1, video::size(), video::interval_us(), video::frames());
            before = now;
        }
        // the microphone: a turn every millisecond
        while time::ticks().wrapping_sub(last) >= 33 {
            last = last.wrapping_add(if turns % 4 == 3 { 32 } else { 33 }); // 32.75 ticks
            turns += 1;
            video::write_audio(&TONE);
        }
        if !video::busy() && time::ticks().wrapping_sub(picture) >= video::interval_us() * 4 / 122 {
            picture = time::ticks();
            let of_size = &PICTURES[(video::size().0 == 320) as usize];
            // SAFETY: they never change.
            unsafe { video::send_frame(of_size[video::frames().0 as usize % 2]) };
        }
        if jt5295::usb::connected() {
            gone = None;
        } else if video::frames().0 > 0 && time::ticks().wrapping_sub(*gone.get_or_insert(time::ticks())) > time::HZ {
            break;
        }
    }
    println!("webcam: over, frames {:?}", video::frames());
    video::stop();
    time::delay_ms(1500);
    println!("webcam: done");
    console::flush();
    end::to_loader();
    0
}
