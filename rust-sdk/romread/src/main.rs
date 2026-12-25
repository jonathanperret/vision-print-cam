//! Reads the first 2 KiB of the BootROM in five ways: by loads with the data cache on and off, and through each of the chip's three memory copy
//! channels. The first KiB reads as zeros by loads, although the rest of the ROM calls into it; the second is known (dumps/bootrom.bin)
//! and tells whether a way works. It only reads: nothing is called there, nothing is written but this program's own memory.
//!
//! The answers are in the log; the bytes, for `apxd.py read`, at the address it gives.
#![no_std]
#![no_main]
#![feature(asm_experimental_arch)]

use apx::{
    Board, Key,
    display::{Idx, Palette, Rgb},
    println,
};
use embedded_graphics::{
    mono_font::{MonoTextStyle, ascii::FONT_9X15},
    prelude::*,
    text::Text,
};
use jt5295::{cache, spr, time};

const ROM: u32 = 0x0010_0000;
const SIZE: usize = 0x800;
const HIDDEN: usize = 0x400;
/// What a buffer holds before: a copy that writes nothing leaves it.
const FILL: u8 = 0xa5;

#[repr(C, align(16))]
struct Bytes([u8; SIZE]);
const WAYS: [&str; 5] = ["loads, cache on", "loads, cache off", "copy channel 0", "copy channel 1", "copy channel 2"];
static mut READ: [Bytes; WAYS.len()] = [const { Bytes([0; SIZE]) }; WAYS.len()];
static mut SOURCE: Bytes = Bytes([0; SIZE]);

core::arch::global_asm!(
    ".nodelay",
    ".section .text.copy_uncached, \"ax\"",
    ".global copy_uncached",
    ".type copy_uncached, @function",
    // r3 from, r4 to, r5 words. The data cache written back and dropped, 4 KB at a time, then off; the copy; on again. No use of the stack.
    "copy_uncached:",
    "l.movhi r6, 0x0200",
    "l.movhi r7, 0x0240",
    "l.addi r8, r0, 255",
    "1: l.mtspr r0, r8, 0x181c",
    "l.mtspr r0, r6, 0x180c",
    "l.mtspr r0, r8, 0x181c",
    "l.mtspr r0, r6, 0x1814",
    "l.addi r6, r6, 4096",
    "l.sfne r6, r7",
    "l.bf 1b",
    "l.nop",
    "l.ori r7, r0, 0x1800",
    "l.mfspr r8, r7, 0",
    "l.andi r6, r8, 0xfffe",
    "l.mtspr r7, r6, 0",
    "l.nop",
    "2: l.lwz r6, 0(r3)",
    "l.sw 0(r4), r6",
    "l.addi r3, r3, 4",
    "l.addi r4, r4, 4",
    "l.addi r5, r5, -1",
    "l.sfnei r5, 0",
    "l.bf 2b",
    "l.nop",
    "l.mtspr r7, r8, 0",
    "l.jr r9",
    "l.nop",
);
unsafe extern "C" {
    fn copy_uncached(from: u32, to: *mut u8, words: usize);
}

/// One of the channels at 0x8900, 0x8910 and 0x8920, as the stock firmware's copies use them (0x02027834, 0x020278f4): control 8 then 1, source,
/// destination, length less one, done at bit 1. False if it is not done after 10 ms.
fn copy_channel(channel: u32, from: u32, to: &mut Bytes) -> bool {
    let control = 0x8900 + 0x10 * channel;
    let address = to.0.as_ptr() as u32;
    cache::flush(address, SIZE);
    spr::write(control, 8);
    spr::write(control, 1);
    spr::write(control + 4, from);
    spr::write(control + 8, address);
    spr::write(control + 12, SIZE as u32 - 1);
    let done = time::wait_while(time::ms(10), || spr::read(control) & 2 == 0);
    spr::set(control, 8);
    cache::invalidate(address, SIZE);
    done
}

fn crc(bytes: &[u8]) -> u32 {
    !bytes.iter().fold(!0u32, |c, &b| (0..8).fold(c ^ b as u32, |c, _| if c & 1 != 0 { c >> 1 ^ 0xedb8_8320 } else { c >> 1 }))
}

#[unsafe(no_mangle)]
pub extern "C" fn main() -> ! {
    let mut board = Board::init();
    // SAFETY: one core, no interrupts, and these two are only used here.
    let (read, source) = unsafe { (&mut *&raw mut READ, &mut *&raw mut SOURCE) };
    for (i, b) in source.0.iter_mut().enumerate() {
        *b = (i * 7 + i / 256) as u8;
    }
    cache::flush(source.0.as_ptr() as u32, SIZE);
    // each channel first between two places in RAM
    let mut works = [true; WAYS.len()];
    for way in 2..WAYS.len() {
        read[way].0.fill(FILL);
        let done = copy_channel(way as u32 - 2, source.0.as_ptr() as u32, &mut read[way]);
        works[way] = done && read[way].0 == source.0;
        println!("romread: {}, RAM to RAM: {}", WAYS[way], if works[way] { "right" } else { "wrong" });
    }
    for way in 0..WAYS.len() {
        read[way].0.fill(FILL);
        let done = match way {
            0 => {
                for (i, word) in read[0].0.chunks_exact_mut(4).enumerate() {
                    word.copy_from_slice(&unsafe { ((ROM + 4 * i as u32) as *const u32).read_volatile() }.to_ne_bytes());
                }
                true
            }
            1 => {
                unsafe { copy_uncached(ROM, read[1].0.as_mut_ptr(), SIZE / 4) };
                true
            }
            _ => copy_channel(way as u32 - 2, ROM, &mut read[way]),
        };
        let (hidden, known) = read[way].0.split_at(HIDDEN);
        println!(
            "romread: {}: {}, first KiB {} bytes not 0, {} still {FILL:02x}, crc {:08x}; second KiB crc {:08x}",
            WAYS[way],
            if done { "done" } else { "NOT DONE" },
            hidden.iter().filter(|&&b| b != 0).count(),
            hidden.iter().filter(|&&b| b == FILL).count(),
            crc(hidden),
            crc(known),
        );
    }
    for bytes in read.iter() {
        cache::clean(bytes.0.as_ptr() as u32, SIZE);
    }
    println!("romread: the bytes: {} times {SIZE:#x} at {:#010x}", WAYS.len(), read.as_ptr() as u32);
    println!("romread: finished");

    let mut palette = Palette::black();
    palette.set(1, Rgb::new(255, 255, 255));
    board.display.set_palette(&palette);
    let style = MonoTextStyle::new(&FONT_9X15, Idx(1));
    let _ = Text::new("ROM reader: finished.", Point::new(20, 100), style).draw(&mut board.frame);
    let _ = Text::new("Hold POWER 3 s to leave.", Point::new(20, 130), style).draw(&mut board.frame);
    let mut last = time::ticks();
    board.display.present(&board.frame);
    loop {
        apx::service();
        while board.keys.next_event().is_some() {}
        if board.quit_asked() {
            apx::exit();
        }
        if time::ticks().wrapping_sub(last) > time::ms(100) && board.keys.held(Key::Power) {
            last = time::ticks();
            board.display.present(&board.frame);
        }
    }
}
