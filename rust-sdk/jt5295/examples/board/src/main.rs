//! The drivers of the board's small devices, and the files of `apx` over them: power chip, clock, flash, battery, keys, print head.
//! It logs what it finds, then the keys until POWER. PRINT feeds the paper; SHUTTER prints 24 lines of grey, with the keys read meanwhile.
#![no_std]
#![no_main]
#![feature(asm_experimental_arch)]
#![allow(dead_code)]
extern crate alloc;
use alloc::vec;
use jt5295::{adc, console, end, gpio, keys as hw_keys, pm, println, service, time as hw_time};

#[path = "../../../../apx/src/battery.rs"]
mod battery;
#[path = "../../../../apx/src/clock.rs"]
mod clock;
#[path = "../../../../apx/src/flash.rs"]
mod flash;
#[path = "../../../../apx/src/keys.rs"]
mod keys;
#[path = "../../../../apx/src/ladder.rs"]
mod ladder;
#[path = "../../../../apx/src/multikeys.rs"]
mod multikeys;
#[path = "../../../../apx/src/printhead.rs"]
mod printhead;
mod time {
    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    pub struct Instant(u32);
    impl Instant {
        pub fn now() -> Self {
            Instant(jt5295::time::ticks())
        }
        pub fn ticks_since(self) -> u32 {
            jt5295::time::ticks().wrapping_sub(self.0)
        }
        pub fn ms_since(self) -> u32 {
            self.ticks_since() * 125 / 4096
        }
    }
}
use keys::{Key, Keys};
use ladder::{Calibration, Decoder, KeySet, Rules, Wiring};

#[panic_handler]
fn panic(info: &core::panic::PanicInfo) -> ! {
    println!("PANIC: {info}");
    console::flush();
    loop {}
}

fn checksum(sum: u32, bytes: &[u8]) -> u32 {
    bytes.iter().fold(sum, |s, &b| s.rotate_left(5) ^ b as u32)
}

fn flash_check() {
    let mut flash = flash::Flash::open().expect("flash");
    println!("flash: chip {:06x}, open twice: {:?}", flash.jedec(), flash::Flash::open().err());
    assert!(flash.read(flash::SIZE - 8, &mut [0; 16]) == Err(flash::FlashError::OutOfRange));
    let start = hw_time::ticks();
    let mut whole = vec![0; flash::SIZE as usize / 2];
    let mut sum = 0;
    for half in 0..2 {
        flash.read(half * whole.len() as u32, &mut whole).unwrap();
        sum = checksum(sum, &whole);
    }
    println!("flash: checksum {sum:08x} in {} ms", (hw_time::ticks() - start) * 125 / 4096);
    // every alignment of buffer and address, against the second half read above; nothing outside the buffer changes
    let base = flash::SIZE / 2;
    for at in [0, 1, 5, 16, 31] {
        for length in [0, 1, 3, 15, 16, 17, 33, 64, 300, 5000] {
            let mut out = vec![0xee; at + length + 40];
            let from = 0x3_0000 + 7 * at;
            flash.read(base + from as u32, &mut out[at..at + length]).unwrap();
            assert!(out[at..at + length] == whole[from..from + length], "flash {at} {length}");
            assert!(out[..at].iter().chain(&out[at + length..]).all(|&b| b == 0xee), "flash around {at} {length}");
        }
    }
    drop(flash);
    assert!(flash::Flash::open().is_ok());
}

fn battery_check() {
    use jt5295::battery::level;
    assert!([(3500, None), (3601, None), (3985, None), (3985, Some(4)), (4015, Some(4)), (3960, Some(5)), (3953, Some(5)), (3700, Some(5))].map(|(mv, l)| level(mv, l))
        == [0, 1, 5, 4, 5, 5, 4, 2]);
    println!("battery: started {}", battery::start());
    let start = hw_time::ticks();
    while battery::read().is_none() && hw_time::ticks() - start < 2 * hw_time::HZ {
        service::poll();
    }
    println!("battery: {:?} after {} ms", battery::read(), (hw_time::ticks() - start) * 125 / 4096);
}

fn print(lines: usize, feed: u32) {
    let page: vec::Vec<u8> = (0..printhead::DOTS * lines).map(|i| (i / lines * 255 / 383) as u8).collect();
    let mut calls = 0;
    let mut hook = |_, _| {
        calls += 1;
        true
    };
    let result = printhead::job_with((lines > 0).then_some(&page), feed, &mut hook);
    println!("print: {result:?}, hook {calls}");
}

#[unsafe(no_mangle)]
pub extern "C" fn main() -> i32 {
    console::init();
    println!("board: power chip 40={:x?} 54={:x?} 58={:x?}, supplies {:?}", pm::read(0x40), pm::read(0x54), pm::read(0x58), pm::enable_supplies());
    println!("clock: {:?}", clock::now());
    let day = clock::DateTime { year: 2024, month: 2, day: 29, hour: 23, minute: 59, second: 58 };
    if cfg!(feature = "set-clock") {
        println!("clock: set {}, now {:?}", clock::set_time(day), clock::now());
    }
    flash_check();

    let start = hw_time::ticks();
    let sum: u32 = (0..1000).map(|_| adc::read(3).unwrap() as u32).sum();
    println!("adc: ladder {} on average, 1000 readings in {} us", sum / 1000, (hw_time::ticks() - start) * 15625 / 512);
    println!("adc: 1 {:?}, 9 {:?}, 11 {:?}, 3 {:?}", adc::read(1), adc::read(9), adc::read(11), adc::read(3));
    battery_check();

    printhead::strobe_low();
    printhead::cold_setup();
    println!("printer: pins {:#x}, PA9 high: {}", printhead::check(), gpio::Pin::new(gpio::Bank::A, 9).is_high());

    hw_keys::start();
    let mut keys = Keys::new();
    let decoder = || Decoder::new(&Calibration::this_camera(Wiring::OwnResistors), KeySet::CLEAR_FOUR, 2, Rules::DEFAULT);
    let mut several = multikeys::MultiKeys::new(decoder());
    println!("keys: ready");
    loop {
        service::poll();
        if let Some(set) = several.poll(&keys) {
            println!("several: {:07b}", set.0);
        }
        while let Some(e) = keys.next_event() {
            println!("key: {} {} at {} ms, ladder {}", e.key.name(), if e.pressed { "down" } else { "up" }, e.ticks * 125 / 4096, keys.ladder());
            match e.key {
                Key::Print if e.pressed => print(0, 10),
                Key::Shutter if e.pressed => print(24, 5),
                // half a second of the ladder read without pause, with other channels between
                Key::M if e.pressed => {
                    let mut reader = multikeys::Reader::new();
                    let (start, mut n, mut low, mut high) = (hw_time::ticks(), 0, 1023, 0);
                    while hw_time::ticks() - start < hw_time::HZ / 2 {
                        service::poll();
                        if let Some(v) = reader.poll() {
                            (n, low, high) = (n + 1, v.min(low), v.max(high));
                        }
                    }
                    reader.stop();
                    println!("reader: {n} readings, {low} to {high}");
                }
                Key::Power if e.pressed => {
                    println!("released: {}, {:?}", hw_keys::wait_for_release(), keys.info());
                    println!("board: done");
                    console::flush();
                    end::to_loader();
                }
                _ => {}
            }
        }
    }
}
