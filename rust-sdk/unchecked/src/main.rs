//! Measures on this camera what the hardware reference knows from two other cameras only (its letter O). Results go to the log.
//!
//! The rates of sound at 96 MHz are measured at the start, before USB and the screen (some 15 s, black screen, silent). Then UP and DOWN choose a
//! test and SHUTTER runs it. A watchdog test resets the camera; start this program again, and it says first how long that took.
//! JPEG files stay in RAM: the log gives address and length for `cargo vpc apxd read`. POWER held 2 s ends the program.
//! Pins: only PA7, the blue LED. Nothing is written to the flash or the card. See ../README.md.
#![no_std]
#![no_main]

extern crate alloc;

use alloc::format;
use apx::{
    Board, Key,
    camera::{Camera, Lens, LiveFrame},
    display::{Idx, Palette, Rgb},
    hw::{audio::{microphone::{Mic, Ring}, speaker}, cache, clock, gpio::{Bank, Pin}, time, watchdog},
    jpeg, println, sensor, spr,
};
use embedded_graphics::{mono_font::{MonoTextStyle, ascii::FONT_9X15}, prelude::*, text::Text};

const TESTS: [&str; 14] = [
    "speaker rates", "microphone rates", "watchdog: what it reads", "watchdog: time 4", "watchdog: time 5", "watchdog: time 6",
    "watchdog: time 7", "watchdog: time 3", "JPEG: plain, larger", "JPEG: smaller", "PA7 forced (blue LED)", "sensor controls", "sensor timing", "USB memory, endpoints",
];

// ---- sound

const SAMPLES: usize = 32_768;
#[repr(C, align(32))]
struct Silence([i16; SAMPLES]);
static mut SILENCE: Silence = Silence([0; SAMPLES]);
static mut RING: Ring = Ring::NEW;

/// A register of the codec behind 0x915c.
fn codec(command: u32) -> u32 {
    spr::write(0x915c, command);
    time::wait_while(time::ms(10), || spr::read(0x915c) >> 31 != 0);
    spr::read(0x9160)
}
/// The samples left, just after they changed, and when.
fn step() -> (u32, u32) {
    let before = spr::read(0x9158);
    let end = time::Deadline::after_ms(100);
    while spr::read(0x9158) == before && !end.passed() {}
    (spr::read(0x9158), time::ticks())
}
/// Samples a second with `code` in field 7:4 of the codec's register 0.
fn speaker_rate(code: u32) -> u32 {
    speaker::set_volume(0);
    // SAFETY: the samples are a static nobody writes.
    if let Err(e) = unsafe { speaker::play(&raw const SILENCE.0, 16_000) } {
        println!("speaker: {e:?}");
        return 0;
    }
    codec(0x4000_0000 | codec(0) & 0xff_ff0f | code << 4);
    time::delay_ms(50);
    let (from, start) = step();
    time::delay_ms(400);
    let (to, end) = step();
    speaker::stop();
    (from.wrapping_sub(to) as u64 * time::HZ as u64 / end.wrapping_sub(start).max(1) as u64) as u32
}
fn speaker_rates(clock: &str) {
    for (code, table) in [(0, 48000), (1, 44100), (2, 32000), (4, 24000), (5, 22050), (6, 16000), (8, 12000), (9, 11025), (10, 8000)] {
        println!("speaker: {clock} MHz, code {code}: {} a second (table at 144: {table})", speaker_rate(code));
    }
}
/// Samples a second with `field` in bits 27:16 of 0x9100: the time of two whole blocks of 4096.
fn microphone_rate(field: u32) -> u32 {
    // SAFETY: the ring is a static only this uses, one Mic at a time.
    let Some(mut mic) = (unsafe { Mic::take(&raw mut RING) }) else { return 0 };
    if let Err(e) = mic.start(16_000) {
        println!("microphone: {e:?}");
        return 0;
    }
    spr::update(0x9100, 0x0fff_0000, field << 16);
    let mut sink = [0i16; 256];
    let (mut got, mut first) = (0, None);
    let end = time::Deadline::after_ms(9000);
    while !end.passed() {
        time::delay_ms(1);
        loop {
            let n = mic.read(&mut sink);
            got += n;
            if n == 0 {
                break;
            }
        }
        // the first block was begun at the rate of the start
        match first {
            None if got >= 4096 => first = Some(time::ticks()),
            Some(at) if got >= 3 * 4096 => return (2 * 4096 * time::HZ as u64 / time::ticks().wrapping_sub(at) as u64) as u32,
            _ => {}
        }
    }
    0
}
fn microphone_rates(clock: &str, fields: [(u32, u32); 3]) {
    for (field, said) in fields {
        println!("microphone: {clock} MHz, MIC_CON 27:16 = {field:03x}: {} a second (elsewhere {said})", microphone_rate(field));
    }
}

unsafe extern "C" {
    /// jt5295's clock.rs. USB must be off the bus.
    fn clock_apply_144();
}
/// The library sets its dividers for 144 MHz, so the codec's clock is two thirds of what it should be, as for a program that leaves the clock alone.
fn at_96() {
    if !clock::restore() {
        println!("clock: not at 96 MHz, tests left out");
        return;
    }
    speaker_rates("96");
    microphone_rates("96", [(0x00f, 16_000), (0x007, 32_000), (0x01f, 8_000)]);
    apx::hw::audio::stop();
    // SAFETY: as the library does at the start: USB is not up yet, and every device is put away.
    unsafe { clock_apply_144() };
    println!("clock: back at {} Hz", clock::hz());
}

// ---- watchdog

/// On-chip RAM that a reset, the BootROM and its loader leave alone: "WDOG", time chosen, ticks so far.
const KEPT: *mut [u32; 3] = 0x34d0 as _;
const MAGIC: u32 = u32::from_be_bytes(*b"WDOG");

fn last_watchdog() {
    // SAFETY: on-chip RAM no one else uses while this program runs.
    let [magic, n, ticks] = unsafe { KEPT.read_volatile() };
    if magic == MAGIC {
        println!("watchdog: time {n} reset the camera after {ticks} ticks, {} ms", ticks as u64 * 1000 / time::HZ as u64);
    } else {
        println!("watchdog: nothing kept from an earlier test");
    }
    unsafe { KEPT.write_volatile([0; 3]) };
}
fn watchdog_time(n: u32) {
    println!("watchdog: time {n}, no feeding from now on");
    time::delay_ms(500); // the log goes out
    // the page fault that comes before the reset waits in itself, or else the reset may come seconds later or not at all (docs/hardware/soc/clocks-power.md)
    let slot = core::ptr::without_provenance_mut::<u32>(0x30);
    // SAFETY: the library's vectors are in on-chip RAM; 0 is `l.j` to itself. Put back if no reset comes.
    let before = unsafe { slot.replace(0) };
    watchdog::manual(n);
    let start = time::ticks();
    loop {
        let ticks = time::ticks().wrapping_sub(start);
        // SAFETY: as above.
        unsafe { KEPT.write_volatile([MAGIC, n, ticks]) };
        if ticks > 40 * time::HZ {
            break;
        }
    }
    watchdog::start();
    unsafe { slot.write_volatile(before) };
    unsafe { KEPT.write_volatile([0; 3]) };
    println!("watchdog: time {n} did not reset the camera in 40 s");
}
fn watchdog_reads() {
    let mut seen = [0; 11];
    let writes = [0x5_0000, 0x5_0001, 0x5_0002, 0x5_0003, 0x5_0004, 0x5_0005, 0x5_0006, 0x5_0007, 0x5_001d, 0x5_0005, 0x5500];
    for (value, seen) in writes.into_iter().zip(&mut seen) {
        spr::write(0x880c, value);
        *seen = spr::read(0x880c);
    }
    watchdog::start();
    for (value, seen) in writes.into_iter().zip(seen) {
        println!("watchdog: {value:05x} written, {seen:x} read");
    }
}

// ---- JPEG

const ROOM: usize = 512 * 1024;
#[repr(C, align(32))]
struct Files([u8; 2 * ROOM]);
static mut FILES: Files = Files([0; 2 * ROOM]);
const LINE: usize = 320;
#[repr(C, align(32))]
struct Drawn {
    luma: [u8; LINE * 240],
    chroma: [u8; LINE * 240 / 2],
}
static mut DRAWN: Drawn = Drawn { luma: [0; LINE * 240], chroma: [0; LINE * 240 / 2] };

/// 304 wide, lines 320 apart: a border, a diagonal and colour bars. Were the lines taken 304 apart, all of it would lean. Then its file at `sizes`.
fn encode(sizes: &[(usize, usize)]) {
    // SAFETY: only this function uses them, and it is not entered twice.
    let (picture, files) = unsafe { (&mut *&raw mut DRAWN, &mut *&raw mut FILES) };
    let (w, h) = (304, 240);
    for y in 0..h {
        for x in 0..LINE {
            let line = x < 4 || y < 4 || x >= w - 4 && x < w || y >= h - 4 || x.abs_diff(y) < 3;
            picture.luma[y * LINE + x] = if x >= w { 255 } else if line { 230 } else { 40 + (x / 38 * 16) as u8 };
            // one bar in two coloured, in columns of one chroma sample: 4:2:0 or 4:2:2 shows in the header
            picture.chroma[y / 2 * LINE + x] = if x / 38 % 2 == 0 { 128 } else if x & 1 == 0 { 200 } else { 90 };
        }
    }
    for (room, &size) in files.0.chunks_exact_mut(ROOM).zip(sizes) {
        room[..4].fill(0);
        cache::flush(room.as_ptr() as u32, ROOM);
        let start = time::ticks();
        match jpeg::encode_scaled_into(&picture.luma, &picture.chroma, (w, h), size, 90, room) {
            Ok(n) => println!("jpeg: {w} x {h} to {} x {}: {n} bytes at {:08x}, {} ticks", size.0, size.1, room.as_ptr() as u32, time::ticks().wrapping_sub(start)),
            Err(e) => println!("jpeg: {w} x {h} to {} x {}: {}", size.0, size.1, e.text()),
        }
    }
}

// ---- pins

/// What a pin that floats reads as an input with each force and each pull, that being how the other
/// cameras' firmware uses the forces. PA7 will not
/// do: its LED holds it low against the pull-up. The forces are set only on pins of no known use
/// that follow both pulls, two at most in each bank.
fn forced_inputs() {
    for (bank, name, unused) in [(0, 'A', 0xf030u32), (4, 'B', 0xff9c)] {
        let registers = [0x8040, 0x8080, 0x80c0, 0x8100, 0x8140, 0x81c0, 0x8200, 0x8380];
        let registers = registers.map(|r| r + bank);
        let [dir, up, down, peripheral, second, high, low, used] = registers;
        let mut floating = 0;
        for pin in (0..16).filter(|p| unused >> p & 1 != 0) {
            let mask = 1 << pin;
            let before = registers.map(|r| (r, spr::read(r) & mask));
            let reads = |set: &[u32]| {
                for r in [up, down, high, low] {
                    spr::update(r, mask, if set.contains(&r) { mask } else { 0 });
                }
                time::delay_ms(20);
                spr::read(0x8000 + bank) & mask != 0
            };
            spr::set(dir, mask);
            spr::clear(peripheral, mask);
            spr::clear(second, mask);
            spr::set(used, mask);
            let pulls = [reads(&[up]), reads(&[down]), reads(&[up])];
            spr::set(up, mask);
            let kept = [dir, up, used].map(|r| spr::read(r) & mask != 0);
            let was = before[3].1 != 0;
            println!(
                "pin: P{name}{pin} input, pulled up, down, up: {pulls:?}; \
                 was a peripheral's: {was}; direction, pull-up, in use keep a 1: {kept:?}"
            );
            if pulls == [true, false, true] && floating < 2 {
                floating += 1;
                for (what, set) in [
                    ("force high after a pull-down", [&[down][..], &[high]]),
                    ("force low after a pull-up", [&[up], &[low]]),
                    ("no pull after a pull-down", [&[down], &[]]),
                    ("no pull after a pull-up", [&[up], &[]]),
                    ("force high against a pull-down", [&[down], &[high, down]]),
                    ("force low against a pull-up", [&[up], &[low, up]]),
                ] {
                    reads(set[0]);
                    println!("pin: P{name}{pin} input, {what}: {}", reads(set[1]));
                }
            }
            for (register, was) in before.into_iter().rev() {
                spr::update(register, mask, was);
            }
        }
    }
}
/// The LED with its level register one way, and the force register the other way set and cleared.
fn forced() {
    const LED: Pin = Pin::new(Bank::A, 7);
    const HIGH: u32 = 0x81c0;
    const LOW: u32 = 0x8200;
    const MASK: u32 = 1 << 7;
    let before = [0x8000, 0x8040, 0x8080, 0x80c0, 0x8100, 0x8140, 0x8380].map(|r| (r, spr::read(r) & MASK));
    // Only the force register changes while the LED blinks: no blinking, no forcing.
    for (level, force, times, ms, blinks) in [(false, HIGH, 5, 600, "5 slow blinks"), (true, LOW, 10, 150, "10 fast blinks")] {
        LED.output(false);
        time::delay_ms(2000);
        LED.output(level);
        println!("pin: PA7 level {level}, force register {force:04x} set and cleared: {blinks} if it forces");
        for _ in 0..times {
            spr::set(force, MASK);
            time::delay_ms(ms);
            spr::clear(force, MASK);
            time::delay_ms(ms);
        }
    }
    LED.output(false);
    for (register, was) in before {
        spr::update(register, MASK, was);
    }
}

// ---- sensor

fn register(page: u32, number: u32, value: Option<u32>) -> Option<u8> {
    let done = sensor::reg_write(0x42, 0xfd, page) == sensor::ACK && value.is_none_or(|v| sensor::reg_write(0x42, number, v) == sensor::ACK);
    let read = done.then(|| sensor::reg_read(0x42, number)).flatten();
    sensor::reg_write(0x42, 0xfd, 1); // the camera's own code expects page 1
    read
}
/// Brightness, its mean distance from that, V, U: of one point in 64.
fn look(p: &LiveFrame) -> [i32; 4] {
    let mean = |v: &mut dyn Iterator<Item = i32>| {
        let (sum, n) = v.fold((0, 0), |(s, n), x| (s + x, n + 1));
        sum / n.max(1)
    };
    let points = || p.luma().iter().step_by(67).map(|&v| v as i32);
    let light = mean(&mut points());
    let spread = mean(&mut points().map(|v| (v - light).abs()));
    let colour = |o: usize| mean(&mut p.chroma().chunks_exact(2).step_by(17).map(|c| c[o] as i32));
    [light, spread, colour(0), colour(1)]
}
/// The pictures of `ms`: how many, and the last one's look.
fn watch(board: &mut Board, camera: &mut Camera, ms: u32) -> (u32, [i32; 4]) {
    let (end, mut n, mut last) = (time::Deadline::after_ms(ms), 0, [0; 4]);
    while !end.passed() {
        apx::service();
        if let Some(p) = camera.poll() {
            n += 1;
            last = look(&p);
            board.display.present_live(&p);
        }
    }
    (n, last)
}
fn sensor_controls(board: &mut Board, camera: &mut Camera) {
    camera.set_fixed_exposure(Some(300));
    let white = camera.set_automatic_white_balance(false);
    println!("sensor: exposure 300 lines, white balance fixed: {white}. Brightness, spread, V, U of a scene that must not change");
    watch(board, camera, 1500);
    // contrast is tried with the automatic exposure on as well: elsewhere it does nothing without
    for (name, number, values, automatic) in [
        ("gain", 0x04, [0x40, 0x80, 0xc0, 0xf0], false),
        ("contrast", 0x12, [0x00, 0x40, 0x70, 0xa0], false),
        ("contrast, automatic exposure", 0x12, [0x00, 0x40, 0x70, 0xa0], true),
        ("brightness", 0x18, [0x20, 0x40, 0x60, 0x80], false),
    ] {
        camera.set_fixed_exposure(if automatic { None } else { Some(300) });
        watch(board, camera, if automatic { 2500 } else { 700 });
        let was = register(1, number, None);
        println!("sensor: {name}: page 1, {number:02x} is {was:02x?}: {:?}", watch(board, camera, 700).1);
        for value in values {
            let kept = register(1, number, Some(value));
            println!("sensor: {name} {value:02x}, reads {kept:02x?}: {:?}", watch(board, camera, 700).1);
        }
        if let Some(was) = was {
            register(1, number, Some(was as u32));
        }
        println!("sensor: {name} as it was: {:?}", watch(board, camera, 700).1);
    }
    for on in [true, false] {
        camera.set_automatic_white_balance(on);
        println!("sensor: automatic white balance {on}: {:?}", watch(board, camera, 2500).1);
    }
    camera.set_automatic_white_balance(true);
    camera.set_fixed_exposure(None);
}
fn sensor_timing(board: &mut Board, camera: &mut Camera) {
    let rate = |b: &mut Board, c: &mut Camera, what: &str| println!("sensor: {what}: {} pictures in 2 s", watch(b, c, 2000).0);
    rate(board, camera, "as started");
    let was = [0x05, 0x06].map(|n| register(0, n, None).unwrap_or(0) as u32);
    for (high, low) in [(0, 0x40), (1, 0), (2, 0)] {
        let kept = [register(0, 0x05, Some(high)), register(0, 0x06, Some(low))];
        rate(board, camera, &format!("{} lines more in each picture, reads {kept:02x?}", high << 8 | low));
    }
    register(0, 0x05, Some(was[0]));
    register(0, 0x06, Some(was[1]));
    rate(board, camera, &format!("with the {was:02x?} there was"));
    for number in [0x08, 0x13, 0x20, 0x29] {
        let Some(was) = register(0, number, None) else { continue };
        let was = was as u32;
        register(0, number, Some(was));
        rate(board, camera, &format!("page 0, {number:02x} written with the {was:02x} it holds"));
        let kept = register(0, number, Some(was ^ 1));
        rate(board, camera, &format!("page 0, {number:02x} written with {:02x}, reads {kept:02x?}", was ^ 1));
        register(0, number, Some(was));
        rate(board, camera, "put back");
        println!("sensor: started again: {:?}", camera.start(Lens::Front));
        rate(board, camera, "after that");
    }
}

// ---- USB

/// Nothing serves the link meanwhile, and INDEX goes back to what the driver left there.
fn usb() {
    let register = |n: u32| 0xa000 + 4 * n;
    let index = spr::read(register(0x0e));
    let mut seen = [[0; 4]; 8];
    for n in 1..8 {
        spr::write(register(0x0e), n);
        for (at, offset) in [(0, 0x10), (1, 0x14)] {
            let was = [spr::read(register(offset)), spr::read(register(offset + 1))];
            spr::write(register(offset), 0x23);
            spr::write(register(offset + 1), 1);
            seen[n as usize][at] = spr::read(register(offset)) & 0xff | (spr::read(register(offset + 1)) & 0xff) << 8;
            spr::write(register(offset), was[0]);
            spr::write(register(offset + 1), was[1]);
        }
        // the manual's FIFOSIZE: 2 to the power of each half
        seen[n as usize][2] = spr::read(register(0x1f)) & 0xff;
        seen[n as usize][3] = spr::read(register(0x0e)) & 0xff;
    }
    spr::write(register(0x0e), index);
    for (n, [send, receive, size, chosen]) in seen.into_iter().enumerate().skip(1) {
        println!("usb: endpoint {n}: 123 written, {send:x} read to the computer, {receive:x} from it; FIFOSIZE {size:02x}; INDEX {chosen}");
    }

    let word = |at: u32| core::ptr::without_provenance_mut::<u32>(at as usize);
    // SAFETY: the packet RAM where no endpoint of the debug link has a buffer; above it, reads only.
    unsafe {
        for at in (0x8f00..0x9000).step_by(4) {
            word(at).write_volatile(0xa5a5_0000 | at);
        }
        for at in [0x8f00, 0x8ffc, 0x9000, 0x9004, 0x9800, 0x9f00, 0x9ffc] {
            println!("usb: {at:04x} reads {:08x}", word(at).read_volatile());
        }
    }
    // SAFETY: a static nobody writes, and the packet RAM as above (0x8e00).
    let from = unsafe { &raw const SILENCE.0 } as *const u32;
    let copy = |spread: usize| unsafe {
        let start = time::ticks();
        for round in 0..4096usize {
            let from = from.add(round * 128 % spread);
            for i in 0..128 {
                word(0x8e00 + 4 * i as u32).write_volatile(from.add(i).read());
            }
        }
        // ns for 512 bytes
        time::ticks().wrapping_sub(start) as u64 * 1_000_000_000 / time::HZ as u64 / 4096
    };
    println!("usb: 512 bytes to its memory: {} ns from the cache, {} ns from RAM", copy(128), copy(SAMPLES / 2));
}

fn show(board: &mut Board, chosen: usize, state: &str) {
    board.frame.clear(Idx(0));
    for (i, name) in TESTS.iter().enumerate() {
        let ink = MonoTextStyle::new(&FONT_9X15, Idx(1 + (i == chosen) as u8));
        let _ = Text::new(name, Point::new(12, 14 + 15 * i as i32), ink).draw(&mut board.frame);
    }
    let _ = Text::new(state, Point::new(12, 234), MonoTextStyle::new(&FONT_9X15, Idx(2))).draw(&mut board.frame);
    board.display.wait_idle();
    board.display.present(&board.frame);
    board.display.wait_idle();
}

#[unsafe(no_mangle)]
pub extern "C" fn main() -> i32 {
    last_watchdog();
    at_96();
    let mut board = Board::init();
    let mut palette = Palette::black();
    palette.set(1, Rgb { r: 160, g: 160, b: 160 });
    palette.set(2, Rgb { r: 255, g: 220, b: 60 });
    board.display.set_palette(&palette);
    let mut camera = Camera::take().expect("one camera");
    let mut chosen = 0;
    show(&mut board, chosen, "SHUTTER: run");
    println!("unchecked: ready");
    while !board.quit_asked() {
        apx::service();
        let Some(event) = board.keys.next_event() else { continue };
        if !event.pressed {
            continue;
        }
        match event.key {
            Key::Down => chosen = (chosen + 1) % TESTS.len(),
            Key::Up => chosen = (chosen + TESTS.len() - 1) % TESTS.len(),
            Key::Shutter => {
                show(&mut board, chosen, "runs...");
                println!("test: {}", TESTS[chosen]);
                match chosen {
                    0 => speaker_rates("144"),
                    1 => microphone_rates("144", [(0x017, 16_000), (0x00b, 32_000), (0x05f, 8_000)]),
                    2 => watchdog_reads(),
                    3..=6 => watchdog_time(chosen as u32 + 1),
                    7 => watchdog_time(3),
                    8 => {
                        encode(&[(304, 240), (608, 480)]);
                    }
                    9 => encode(&[(152, 120)]),
                    10 => {
                        forced_inputs();
                        forced();
                    }
                    11 | 12 => {
                        match camera.start(Lens::Front) {
                            Ok(()) => {
                                watch(&mut board, &mut camera, 2000);
                                if chosen == 11 { sensor_controls(&mut board, &mut camera) } else { sensor_timing(&mut board, &mut camera) }
                            }
                            Err(e) => println!("sensor: no picture: {e:?}"),
                        }
                        camera.pause();
                    }
                    _ => usb(),
                }
                println!("done: {}", TESTS[chosen]);
            }
            _ => continue,
        }
        show(&mut board, chosen, "SHUTTER: run");
    }
    apx::exit()
}
