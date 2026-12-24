//! Does the alarm of the power chip's clock turn the camera on? Nobody has tried. The sequence is the one of this camera's stock
//! firmware (0x02036228), which carries it but only ever switches the alarm off:
//!
//! 1. bytes 4..8 of the chip's memory = "RTCA" (command 0x53),
//! 2. the time of the alarm, seconds since 2000, high byte first (command 0x51, 0x0202ac64),
//! 3. the alarm's pending bit cleared (SPR 0x88e4 bit 1),
//! 4. chip register 0x58 bits 0x21 set (0x0202ab7c).
//!
//! Switching it off: "RTC\0" and the two bits of 0x58 cleared. The clock's count is never written. Stock also enables the alarm's
//! interrupt (SPR 0x88e0 bit 10); it is set here only if the CPU takes no interrupts at all.
//!
//! M: alarm in 20 s with the camera left on, to see the pending bit (88e0 bit 1, as the stock interrupt handler 0x0202aa48 reads it).
//! SHUTTER: alarm in 60 s and power off (refused while a computer is connected). DOWN: alarm off. POWER: alarm off and power off.
#![no_std]
#![feature(asm_experimental_arch)]

extern crate alloc;

use alloc::{format, string::String};
use apx::{
    Board, Key,
    display::{Idx, Palette, Rgb},
    println, spr, sys,
    time::Instant,
};
use core::arch::asm;
use embedded_graphics::{
    mono_font::{MonoTextStyle, ascii::FONT_9X15},
    prelude::*,
    text::Text,
};

const CONTROL: u32 = 0x88e0;
const ACK: u32 = 0x88e4;
const DATA: u32 = 0x88ec;
const BUSY: u32 = 8;
const CLAIM: u32 = 0x100;
const ALARM_PENDING: u32 = 2;
const ALARM_INTERRUPT: u32 = 0x400;
/// The bits of chip register 0x58 that the stock firmware sets with the alarm; its other bits are left as they are.
const ALARM_BITS: u8 = 0x21;

/// The CPU's status register: 0x18 on this chip. With 0x11, the standard OpenRISC number, this program froze on the camera at its first screen, and with 0x18 it runs (2026-12-24), although 0x11 read 0 there without harm the day before (re/interrupts.md).
const STATUS: u32 = 0x18;

const READ_COUNT: u8 = 0xe0;
const READ_MEMORY: u8 = 0x52;
const WRITE_MEMORY: u8 = 0x53;
const SET_ALARM: u8 = 0x51;

fn write_spr(number: u32, value: u32) {
    unsafe { asm!("l.mtspr {},{},0", in(reg) number, in(reg) value, options(nostack)) };
}

fn exchange(value: u8) -> Option<u8> {
    let from = Instant::now();
    write_spr(DATA, value as u32);
    while spr::read(CONTROL) & BUSY != 0 {
        if from.ticks_since() > 164 {
            return None;
        }
    }
    Some(spr::read(DATA) as u8)
}

/// Sends `first`, then exchanges `bytes` in place, with the bus claimed.
fn command(first: &[u8], bytes: &mut [u8]) -> Option<()> {
    if spr::read(CONTROL) & CLAIM != 0 {
        return None;
    }
    write_spr(CONTROL, spr::read(CONTROL) | CLAIM);
    let mut run = || {
        for &b in first {
            exchange(b)?;
        }
        for b in bytes.iter_mut() {
            *b = exchange(*b)?;
        }
        Some(())
    };
    let r = run();
    write_spr(CONTROL, spr::read(CONTROL) & !CLAIM);
    r
}

fn count() -> Option<u32> {
    let mut b = [0; 4];
    command(&[READ_COUNT], &mut b)?;
    Some(u32::from_be_bytes(b))
}

fn memory() -> Option<[u8; 16]> {
    let mut b = [0; 16];
    command(&[READ_MEMORY, 0], &mut b)?;
    Some(b)
}

fn power_register(address: u32) -> Option<u8> {
    let mut v = 0;
    (unsafe { sys::apx_power_read(address, &mut v) } == 0).then_some(v)
}

fn marker(last: u8) -> Option<()> {
    let mut b = [b'R', b'T', b'C', last];
    command(&[WRITE_MEMORY, 4], &mut b)
}

/// The alarm `after` seconds from now. Refused unless the clock runs as the stock firmware left it ("RTC" in the chip's memory).
fn arm(after: u32) -> Result<(u32, u32), &'static str> {
    if memory().ok_or("chip does not answer")?[4..7] != *b"RTC" {
        return Err("no clock: start stock once");
    }
    let now = count().ok_or("no count")?;
    let at = now.wrapping_add(after);
    marker(b'A').ok_or("marker not written")?;
    let mut b = at.to_be_bytes();
    command(&[SET_ALARM], &mut b).ok_or("alarm not written")?;
    write_spr(ACK, spr::read(ACK) | ALARM_PENDING);
    // SR bit 1 and 2: the CPU's timer and external interrupts. With both off, the chip's interrupt line goes nowhere.
    if spr::read(STATUS) & 6 == 0 {
        write_spr(CONTROL, spr::read(CONTROL) | ALARM_INTERRUPT);
    }
    if unsafe { sys::apx_power_update(0x58, ALARM_BITS, ALARM_BITS) } != 0 {
        return Err("register 58 not written");
    }
    println!("waketimer: armed, count {now}, alarm {at}");
    Ok((now, at))
}

fn disarm() {
    let ok = memory().is_some_and(|m| m[4..7] == *b"RTC") && marker(0).is_some();
    let bits = unsafe { sys::apx_power_update(0x58, ALARM_BITS, 0) };
    write_spr(CONTROL, spr::read(CONTROL) & !ALARM_INTERRUPT);
    write_spr(ACK, spr::read(ACK) | ALARM_PENDING);
    println!("waketimer: disarmed (marker {ok}, register 58 {bits})");
}

fn hex(value: Option<u8>) -> String {
    value.map_or("--".into(), |v| format!("{v:02x}"))
}

fn bytes(b: &[u8]) -> String {
    b.iter().map(|v| format!("{v:02x} ")).collect()
}

#[unsafe(no_mangle)]
pub extern "C" fn main() -> ! {
    let mut board = Board::init();
    let mut palette = Palette::black();
    palette.set(1, Rgb::new(255, 255, 255));
    board.display.set_palette(&palette);
    let style = MonoTextStyle::new(&FONT_9X15, Idx(1));
    let mut message = String::from("ready");
    // The alarm being watched with the camera on: (count when armed, count of the alarm).
    let mut watch: Option<(u32, u32)> = None;
    let mut seen: Option<u32> = None;
    let mut drawn = Instant::now();
    let mut logged = false;
    // One line before each first read of the power chip, sent out at once: the last one seen names what froze.
    let step = |name: &str| {
        println!("waketimer: reading {name}");
        let from = Instant::now();
        while from.ms_since() < 150 {
            apx::service();
        }
    };
    step("count");
    println!("= {:?}", count());
    step("memory");
    println!("= {:02x?}", memory());
    step("clock::now");
    println!("= {:?}", apx::clock::now());
    for r in [0x40, 0x42, 0x44, 0x54, 0x58] {
        step(&format!("register {r:02x}"));
        println!("= {}", hex(power_register(r)));
    }
    step("computer_connected");
    println!("= {}", apx::computer_connected());
    step("nothing more: main loop");
    loop {
        apx::service();
        while let Some(event) = board.keys.next_event() {
            if !event.pressed {
                continue;
            }
            match event.key {
                Key::M => match arm(20) {
                    Ok(w) => {
                        watch = Some(w);
                        seen = None;
                        message = "waiting 20 s, camera on".into();
                    }
                    Err(e) => message = e.into(),
                },
                Key::Shutter => {
                    if apx::computer_connected() {
                        message = "unplug the computer first".into();
                    } else {
                        match arm(60) {
                            Ok(_) => apx::power_off(),
                            Err(e) => message = e.into(),
                        }
                    }
                }
                Key::Down => {
                    disarm();
                    watch = None;
                    message = "alarm off".into();
                }
                Key::Power => {
                    disarm();
                    apx::power_off();
                }
                _ => {}
            }
        }
        if drawn.ms_since() < 250 {
            continue;
        }
        drawn = Instant::now();
        if let Some((_, at)) = watch {
            if seen.is_none() && spr::read(CONTROL) & ALARM_PENDING != 0 {
                seen = count();
                message = format!("PENDING at alarm{:+} s", seen.unwrap_or(0) as i64 - at as i64);
                println!("waketimer: {message}, 88e0 {:08x}", spr::read(CONTROL));
                disarm();
                watch = None;
            } else if count().is_some_and(|c| c > at + 5) {
                message = "no pending bit by +5 s".into();
                println!("waketimer: {message}, 88e0 {:08x}", spr::read(CONTROL));
                disarm();
                watch = None;
            }
        }
        let m = memory();
        let date = apx::clock::now().map_or("not set".into(), |t| {
            format!("{:04}-{:02}-{:02} {:02}:{:02}:{:02}", t.year, t.month, t.day, t.hour, t.minute, t.second)
        });
        let lines = [
            format!("count {}", count().map_or(-1, |c| c as i64)),
            date,
            format!("mem 0 {}", m.map_or("--".into(), |m| bytes(&m[..8]))),
            format!("mem 8 {}", m.map_or("--".into(), |m| bytes(&m[8..]))),
            format!(
                "PM 40={} 42={} 44={} 54={} 58={}",
                hex(power_register(0x40)),
                hex(power_register(0x42)),
                hex(power_register(0x44)),
                hex(power_register(0x54)),
                hex(power_register(0x58))
            ),
            format!("88e0={:08x} SR={:04x}", spr::read(CONTROL), spr::read(STATUS)),
            if apx::computer_connected() { "computer connected".into() } else { "no computer".into() },
            message.clone(),
            "M: test, camera on (20 s)".into(),
            "SHUTTER: alarm 60 s + off".into(),
            "DOWN: alarm off".into(),
            "POWER: alarm off + off".into(),
        ];
        if !logged {
            logged = true;
            for line in &lines[..6] {
                println!("waketimer: {line}");
            }
        }
        board.frame.pixels_mut().fill(0);
        for (i, line) in lines.iter().enumerate() {
            let _ = Text::new(line, Point::new(8, 18 + 19 * i as i32), style).draw(&mut board.frame);
        }
        board.display.present(&board.frame);
    }
}
