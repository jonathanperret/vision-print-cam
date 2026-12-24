//! The speaker and the microphone: single blocks, a stream, a stream that runs dry, the microphone at both rates with the speaker on, then
//! `apx`'s synthesiser and video player, whose files are compiled in here. `check.py` reads the emulator's `--wav` of it.
#![no_std]
extern crate alloc;
use alloc::{boxed::Box, vec::Vec};
use jt5295::{
    audio::{
        self,
        microphone::{Mic, Ring},
        speaker::{self, Error},
    },
    clock, console, end, spr,
};
pub(crate) use jt5295::println;

#[path = "../../../../apx/src/global.rs"]
#[allow(dead_code)]
mod global;
#[path = "../../../../apx/src/avi/play.rs"]
#[allow(dead_code)]
mod play;
#[path = "../../../../apx/src/sound.rs"]
#[allow(dead_code, unused_imports)]
mod sound;
mod stubs;
#[path = "../../../../apx/src/voice.rs"]
#[allow(dead_code)]
mod voice;
pub(crate) use stubs::*;

#[panic_handler]
fn panic(info: &core::panic::PanicInfo) -> ! {
    println!("PANIC: {info}");
    console::flush();
    loop {}
}

const BLOCK: usize = 512;
#[repr(C, align(32))]
struct Blocks([[i16; BLOCK]; 2]);
static mut BLOCKS: Blocks = Blocks([[0; BLOCK]; 2]);

/// Block `n` of the two, with a ramp that goes on from `from`: 1 to 1000, again and again.
fn ramp(n: usize, from: &mut i16) -> *const [i16] {
    let b = unsafe { &mut (*&raw mut BLOCKS).0[n] };
    for s in b.iter_mut() {
        *from = *from % 1000 + 1;
        *s = *from;
    }
    b
}

fn blocks_of(rate: u32) {
    let mut v = 0;
    let from = time::ticks();
    unsafe { speaker::play(ramp(0, &mut v), rate) }.unwrap();
    assert_eq!(unsafe { speaker::play(ramp(1, &mut v), rate) }, Err(Error::Busy));
    while speaker::busy() {
        jt5295::service::poll();
    }
    println!("one block at {rate}: {} ticks, {} played", time::ticks() - from, speaker::played());
    time::delay_ms(20);
}

fn stream() {
    let mut v = 0;
    unsafe { speaker::play(ramp(0, &mut v), 16_000) }.unwrap();
    let mut full = 0;
    for n in 1..63 {
        let block = ramp(n % 2, &mut v);
        while !speaker::ready() {
            jt5295::service::poll();
        }
        unsafe { speaker::queue(block) }.unwrap();
        full += (unsafe { speaker::queue(block) } == Err(Error::Busy)) as u32;
        // the block before must have been played before it is filled again
        while !speaker::ready() {
            jt5295::service::poll();
        }
    }
    while speaker::playing() {
        jt5295::service::poll();
    }
    println!("stream: {} played, {full} refused", speaker::played());
    assert_eq!(unsafe { speaker::queue(ramp(0, &mut v)) }, Err(Error::Dry));
    let amplifier = spr::read(0x8874);
    unsafe { speaker::play(ramp(0, &mut v), 16_000) }.unwrap();
    println!("went on after running dry, amplifier {amplifier:x}");
    time::delay_ms(10);
    speaker::stop();
    assert!(!speaker::busy());
    time::delay_ms(20);
}

fn record(mic: &mut Mic, rate: u32) {
    mic.start(rate).unwrap();
    sound::hold(0, sound::Wave::Triangle, 440, 200);
    let mut heard: Vec<i16> = Vec::new();
    let mut part = [0i16; 700];
    let from = time::ticks();
    while time::ticks() - from < 5 * time::HZ / 2 {
        service();
        let n = mic.read(&mut part);
        if heard.len() < 40_000 {
            heard.extend_from_slice(&part[..n]);
        }
    }
    sound::release(0, 20);
    let measured = mic.rate();
    mic.finish();
    // the emulator's microphone hears a triangle wave of 500 Hz, 8000 high
    let period = rate as usize / 500;
    let broken = heard.windows(period + 1).filter(|w| w[0].abs_diff(w[period]) > 1).count();
    println!("microphone at {rate}: {measured} measured, {} lost, {} kept, {broken} breaks, highest {:?}", mic.lost(), heard.len(), heard.iter().max());
}

fn film() {
    let film = film_file(20_000);
    let card = Card(film);
    let mut player = play::Player::open(&card, "x").unwrap();
    println!("film: {:?}", player.info());
    let (mut jpeg, mut picture) = (Jpeg, Picture);
    let mut paused = 0;
    let from = time::ticks();
    loop {
        service();
        if paused == 0 && player.ms() > 500 {
            paused = 1;
            player.pause(true);
            let at = player.ms();
            time::delay_ms(200);
            assert_eq!(player.ms(), at);
            println!("film: paused at {at} ms");
            player.pause(false);
        }
        if player.poll(&mut jpeg, &mut picture, Rect).unwrap() == play::PlayState::Ended {
            break;
        }
    }
    println!("film: {} ms with 200 of pause, {} bad", (time::ticks() - from) * 125 / 4096, player.bad());
}

#[unsafe(no_mangle)]
pub extern "C" fn main() -> i32 {
    console::init();
    println!("audio: {:?}", clock::pll());
    const SHARED: [u32; 6] = [0x8840, 0x8848, 0x884c, 0x886c, 0x8870, 0x8874];
    let before = SHARED.map(spr::read);
    audio::start().unwrap();
    println!("shared {before:x?}\n    on {:x?}", SHARED.map(spr::read));
    for rate in [8_000, 16_000, 32_000] {
        blocks_of(rate);
    }
    stream();

    assert!(sound::init());
    sound::hold(0, sound::Wave::Square, 440, 200);
    let from = time::ticks();
    while time::ticks() - from < time::HZ {
        service();
    }
    sound::release(0, 20);
    while sound::busy(0) {
        service();
    }
    println!("synthesiser: {:?} blocks, dry", sound::stats());
    let ring = Box::into_raw(Box::new(Ring::NEW));
    let mut mic = unsafe { Mic::take(ring) }.unwrap();
    record(&mut mic, 16_000);
    record(&mut mic, 32_000);
    println!("synthesiser: {:?} blocks, dry", sound::stats());
    film();
    sound::halt();

    println!("audio: done");
    console::flush();
    let on = SHARED.map(spr::read);
    audio::stop();
    println!("    on {on:x?}\n   off {:x?}", SHARED.map(spr::read));
    console::flush();
    end::to_loader();
    0
}
