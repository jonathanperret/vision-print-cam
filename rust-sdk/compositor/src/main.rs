//! What the compositor (`0xc800`), the rotation engine (`0x8980`) and the block at `0xd000` can do, tried on the camera: `re/compositor.md`.
//!
//! What a program can check by itself comes first and goes to the log: times, errors, the rotation engine's result compared with the CPU's, what
//! the block at `0xd000` writes. Then pages of small windows, each sent with a setting of its own, for a person to look at: DOWN and UP go
//! through them, SHUTTER sends the page again, BACK and PRINT do the measuring again. POWER held 2 s ends the program. Nothing but the screen, the keys and the USB link is used.
#![no_std]
#![no_main]
#![feature(asm_experimental_arch)]

extern crate alloc;

mod chip;
mod nv;

use alloc::{format, string::String, vec::Vec};
use apx::{
    Board, Key,
    display::{Idx, Palette, Rgb},
    hw::{cache, service, time},
    println,
};
use chip::{Job, Overlay, PLAIN, Turn};
use embedded_graphics::{
    mono_font::{MonoFont, MonoTextStyle, ascii::{FONT_5X8, FONT_9X15}},
    prelude::*,
    text::{Alignment, Text},
};
use nv::{Nv, bytes};

const BG: Idx = Idx(0);
const INK: Idx = Idx(1);
const TITLE: Idx = Idx(2);
const LANDSCAPE: u8 = 0xa0;
const PANEL: u8 = 0;
const PAGES: usize = 7;
const FULL: usize = PAGES - 1;

struct Lab {
    board: Board,
    square: Nv,
    wide: Nv,
    cell: Nv,
    half: Nv,
    small: Nv,
    screen: Nv,
    quarter: Nv,
    /// An overlay of 72 x 56, as it is, and through the block at 0xd000 with its option off and on (bytes, length).
    overlay: &'static mut [u8],
    packed: [(&'static mut [u8], u32); 2],
    big: &'static mut [u8],
    full: usize,
}

/// `n` sent as it is to a window of its size.
fn plain(n: &Nv, x: u32, y: u32) -> Job {
    let s = (n.w, n.h);
    Job {
        madctl: LANDSCAPE,
        window: (x, y, n.w, n.h),
        luma: n.luma(),
        chroma: n.chroma(),
        pitch: n.pitch,
        picture: s,
        before: s,
        after: s,
        parts: PLAIN,
        overlays: [None; 2],
        options: 0,
        extra: None,
    }
}
fn scaled(n: &Nv, x: u32, y: u32, w: u32, h: u32) -> Job {
    Job { window: (x, y, w, h), after: (w, h), ..plain(n, x, y) }
}
/// The three guesses at what the sizes must be when the order swaps width and height.
fn turned(n: &Nv, order: u32, guess: usize, x: u32, y: u32) -> Job {
    let (s, t) = ((n.w, n.h), (n.h, n.w));
    let (picture, before, after) = [(s, s, s), (t, t, t), (s, t, t)][guess];
    Job { window: (x, y, n.h, n.w), picture, before, after, parts: PLAIN | order << 8, ..plain(n, x, y) }
}

/// A palette word: RGB565, and in byte 2 what looks like how opaque it is, 0 to 31.
fn entry(r: u32, g: u32, b: u32, opaque: u32) -> u32 {
    opaque << 16 | (r >> 3) << 11 | (g >> 2) << 5 | b >> 3
}
const LEVELS: [u32; 9] = [0, 4, 8, 12, 16, 20, 24, 28, 31];
fn palettes() {
    let mut p = [0u32; 256];
    for (i, &l) in LEVELS.iter().enumerate() {
        p[1 + i] = entry(255, 0, 0, l);
    }
    p[20] = entry(255, 0, 0, 31);
    p[21] = entry(0, 255, 0, 31);
    p[22] = entry(0, 0, 255, 31);
    p[23] = entry(255, 255, 255, 31);
    for i in 0..128 {
        p[128 + i] = entry(2 * i as u32, 255 - 2 * i as u32, 128, 31);
    }
    chip::palette(0, &p);
    // the other palette: light blue in place of red, black in place of white
    for (i, &l) in LEVELS.iter().enumerate() {
        p[1 + i] = entry(0, 255, 255, l);
    }
    p[20] = entry(0, 255, 255, 31);
    p[23] = entry(0, 0, 0, 31);
    chip::palette(1, &p);
}
/// Nine bars from clear to opaque; a band of index 0, clear; red, green, blue and white.
fn draw_overlay(o: &mut [u8], w: usize, h: usize) {
    for y in 0..h {
        for x in 0..w {
            o[y * w + x] = if y < h * 3 / 7 {
                1 + (x * 9 / w) as u8
            } else if y < h * 4 / 7 {
                0
            } else {
                20 + (x * 4 / w) as u8
            };
        }
    }
}

impl Lab {
    fn text(&mut self, s: &str, x: u32, y: u32, font: &MonoFont, c: Idx) {
        let _ = Text::with_alignment(s, Point::new(x as i32, y as i32), MonoTextStyle::new(font, c), Alignment::Left).draw(&mut self.board.frame);
    }
    fn show(&mut self) {
        self.board.display.present(&self.board.frame);
        self.board.display.wait_idle();
    }
    /// Sends the page's text, then each window over it; `jobs`: a name, shown under its window and in the log.
    fn page(&mut self, title: &str, jobs: &[(String, Job)]) {
        let _ = self.board.frame.clear(BG);
        self.text(title, 4, 11, &FONT_9X15, TITLE);
        for (name, j) in jobs {
            self.text(name, j.window.0, j.window.1 + j.window.3 + 7, &FONT_5X8, INK);
        }
        self.show();
        println!("page: {title}");
        for (name, j) in jobs {
            chip::run(name, j);
        }
    }
    fn overlay_on(&self, n: &Nv, x: u32, y: u32) -> Job {
        let o = Overlay { size: (72, 56), place: (0, 0), data: self.overlay.as_ptr() as u32, length: 72 * 56 };
        Job { parts: PLAIN | 2, overlays: [Some(o), None], ..plain(n, x, y) }
    }

    fn draw(&mut self, page: usize) {
        let grid = |i: usize| (4 + 80 * (i as u32 % 4), 20 + 72 * (i as u32 / 4));
        let mut jobs: Vec<(String, Job)> = Vec::new();
        let title = match page {
            0 => {
                for order in 0..8 {
                    let (x, y) = (4 + 80 * (order % 4), 24 + 100 * (order / 4));
                    jobs.push((format!("order {order}"), Job { parts: PLAIN | order << 8, ..plain(&self.square, x, y) }));
                }
                "1 orders, square"
            }
            1 => {
                for guess in 0..3 {
                    for order in 1..7 {
                        let j = turned(&self.wide, order, guess, 4 + 52 * (order - 1), 16 + 75 * guess as u32);
                        jobs.push((format!("{}{order}", ["a", "b", "c"][guess]), j));
                    }
                }
                "2 orders, turned"
            }
            2 => {
                jobs.push(("1:1".into(), plain(&self.small, 4, 20)));
                jobs.push(("x2".into(), scaled(&self.small, 60, 20, 80, 64)));
                jobs.push(("x3".into(), scaled(&self.small, 160, 20, 120, 96)));
                jobs.push(("x1.5".into(), scaled(&self.small, 4, 100, 60, 48)));
                jobs.push(("1/2".into(), scaled(&self.quarter, 90, 130, 80, 60)));
                jobs.push(("1/3".into(), scaled(&self.quarter, 180, 130, 52, 40)));
                jobs.push(("1/4".into(), scaled(&self.quarter, 240, 130, 40, 30)));
                jobs.push(("wide only x2".into(), scaled(&self.small, 4, 186, 80, 32)));
                jobs.push(("high only x2".into(), scaled(&self.small, 240, 174, 40, 56)));
                "3 scaler"
            }
            3 => {
                let base = |i| {
                    let (x, y) = grid(i);
                    self.overlay_on(&self.cell, x, y)
                };
                let o = base(0).overlays[0].unwrap();
                jobs.push(("plain".into(), base(0)));
                jobs.push(("option 20".into(), Job { options: 0x20, ..base(1) }));
                jobs.push(("option 0f".into(), Job { options: 0x0f, ..base(2) }));
                jobs.push(("option 08".into(), Job { options: 0x08, ..base(3) }));
                jobs.push(("no picture".into(), Job { parts: base(4).parts & !1, ..base(4) }));
                jobs.push(("order 3".into(), Job { parts: base(5).parts | 3 << 8, ..base(5) }));
                let (x, y) = grid(6);
                jobs.push(("picture x2".into(), Job { parts: PLAIN | 2, overlays: base(6).overlays, ..scaled(&self.half, x, y, 72, 56) }));
                jobs.push(("at -8,-4".into(), Job { overlays: [Some(Overlay { place: (-8, -4), ..o }), None], ..base(7) }));
                for i in 0..2 {
                    let (data, length) = (self.packed[i].0.as_ptr() as u32, self.packed[i].1.max(8));
                    jobs.push((format!("packed {i}"), Job { overlays: [Some(Overlay { data, length, ..o }), None], ..base(8 + i) }));
                }
                jobs.push(("overlay 1".into(), Job { parts: PLAIN | 4, overlays: [None, Some(o)], ..base(10) }));
                let second = Overlay { place: (20, 12), ..o };
                jobs.push(("both".into(), Job { parts: PLAIN | 6, overlays: [Some(o), Some(second)], ..base(11) }));
                "4 overlays"
            }
            4 => {
                let tries: [(&str, u32, Option<(u32, u32)>); 12] = [
                    ("as usual", 0, None),
                    ("bit 11", 1 << 11, None),
                    ("bit 12", 1 << 12, None),
                    ("bit 19", 1 << 19, None),
                    ("bit 21", 1 << 21, None),
                    ("bits 21 22", 3 << 21, None),
                    ("bits 21 27", 1 << 21 | 1 << 27, None),
                    ("bit 4", 1 << 4, Some((0xc860, 0x0008_0008))),
                    ("c804=0", 0, Some((0xc804, 0))),
                    ("c808=1", 0, Some((0xc808, 1))),
                    ("c81c=0", 0, Some((0xc81c, 0))),
                    ("bits 5 6", 3 << 5, None),
                ];
                for (i, (name, bits, extra)) in tries.into_iter().enumerate() {
                    let (x, y) = grid(i);
                    let j = plain(&self.cell, x, y);
                    jobs.push((name.into(), Job { parts: j.parts | bits, extra, ..j }));
                }
                "5 unknown bits"
            }
            5 => {
                println!("page: 6 overlay alone, whole screen");
                let o = Overlay { size: (320, 240), place: (0, 0), data: self.big.as_ptr() as u32, length: 320 * 240 };
                chip::run("overlay alone 320x240", &Job { parts: PLAIN & !1 | 2, overlays: [Some(o), None], ..plain(&self.screen, 0, 0) });
                return;
            }
            _ => {
                let (guess, order) = (self.full / 6, self.full as u32 % 6 + 1);
                println!("page: 7 whole screen, panel order, sizes {} order {order}", ["a", "b", "c"][guess]);
                chip::run("whole", &Job { madctl: PANEL, ..turned(&self.screen, order, guess, 0, 0) });
                return;
            }
        };
        self.page(title, &jobs);
    }

    /// Times of whole pictures, each setting eight times.
    fn times(&mut self) {
        println!("times of whole pictures");
        let mut list: Vec<(String, Job)> = Vec::new();
        list.push(("landscape 320x240".into(), plain(&self.screen, 0, 0)));
        list.push(("scaled 160x120 to 320x240".into(), scaled(&self.quarter, 0, 0, 320, 240)));
        for guess in 0..3 {
            for order in 1..7 {
                list.push((format!("panel order, sizes {guess} order {order}"), Job { madctl: PANEL, ..turned(&self.screen, order, guess, 0, 0) }));
            }
        }
        let o = Overlay { size: (320, 240), place: (0, 0), data: self.big.as_ptr() as u32, length: 320 * 240 };
        let with = Job { parts: PLAIN | 2, overlays: [Some(o), None], ..plain(&self.screen, 0, 0) };
        list.push(("picture and overlay".into(), with));
        list.push(("overlay alone".into(), Job { parts: with.parts & !1, ..with }));
        for (name, j) in &list {
            if chip::run(name, j).is_none() {
                continue;
            }
            chip::run(name, j);
        }
    }

    /// The rotation engine, checked against the CPU.
    fn turns(&mut self) {
        const W: usize = 320;
        const H: usize = 240;
        const TO: usize = 256;
        println!("rotation engine, {W}x{H}");
        let (sy, svu, dy, dvu) = (bytes(W * H), bytes(W * H / 2), bytes(TO * W), bytes(TO * W / 2));
        let mut seed = 1u32;
        for b in sy.iter_mut().chain(svu.iter_mut()) {
            seed = seed.wrapping_mul(1_103_515_245).wrapping_add(12345);
            *b = (seed >> 16) as u8;
        }
        cache::clean_slice(sy);
        cache::clean_slice(svu);
        chip::turn_open();
        for other_way in [false, true] {
            for during in [false, true] {
                dy.fill(0);
                dvu.fill(0);
                cache::flush(dy.as_ptr() as u32, dy.len());
                cache::flush(dvu.as_ptr() as u32, dvu.len());
                let t = Turn {
                    other_way,
                    w: W as u32,
                    h: H as u32,
                    from: (sy.as_ptr() as u32, svu.as_ptr() as u32, W as u32),
                    to: (dy.as_ptr() as u32, dvu.as_ptr() as u32, TO as u32),
                };
                let whole = plain(&self.screen, 0, 0);
                if during {
                    chip::start(&whole);
                }
                let from = time::ticks();
                chip::turn_start(&t);
                let (mut turned, mut sent) = (None, (!during).then_some(0));
                while (turned.is_none() || sent.is_none()) && time::ticks().wrapping_sub(from) < 3277 {
                    if turned.is_none() && chip::turn_done() {
                        turned = Some(time::ticks().wrapping_sub(from));
                    }
                    if sent.is_none() && chip::done() {
                        sent = Some(time::ticks().wrapping_sub(from));
                    }
                }
                chip::turn_wait();
                if during {
                    chip::finish(&whole);
                    if sent.is_none() {
                        chip::restart();
                    }
                }
                cache::invalidate_slice(dy);
                cache::invalidate_slice(dvu);
                // right: the first line of the source becomes the last column; left: the first column, from the bottom
                let (mut right, mut left) = ([0u32; 2], [0u32; 2]);
                for y in 0..H {
                    for x in 0..W {
                        let v = sy[y * W + x];
                        right[0] += (dy[x * TO + H - 1 - y] != v) as u32;
                        left[0] += (dy[(W - 1 - x) * TO + y] != v) as u32;
                    }
                    service::main();
                }
                for y in 0..H / 2 {
                    for x in 0..W / 2 {
                        let v = &svu[y * W + 2 * x..][..2];
                        right[1] += (&dvu[x * TO + H - 2 - 2 * y..][..2] != v) as u32;
                        left[1] += (&dvu[(W / 2 - 1 - x) * TO + 2 * y..][..2] != v) as u32;
                    }
                }
                println!(
                    "turn bit {} {}: {turned:?} ticks, picture sent {sent:?}; pixels wrong if to the right {right:?}, if to the left {left:?}",
                    other_way as u32,
                    if during { "while a picture is sent" } else { "alone" }
                );
                service::main();
            }
        }
    }

    /// What the block at 0xd000 makes of simple data.
    fn packs(&mut self) {
        println!("block at 0xd000");
        let source = bytes(1024);
        let to = bytes(4096);
        let shapes: [(&str, fn(usize) -> u8); 5] =
            [("all f9", |_| 0xf9), ("0 1 2 3", |i| i as u8), ("words", |i| (i / 4) as u8), ("runs of 20", |i| (i / 20) as u8), ("half and half", |i| if i < 512 { 7 } else { i as u8 })];
        for (name, f) in shapes {
            for (i, b) in source.iter_mut().enumerate() {
                *b = f(i);
            }
            for (option, backwards) in [(false, false), (true, false), (true, true)] {
                to.fill(0xee);
                println!("{name}:");
                if let Some(n) = chip::pack(source, to, option, backwards) {
                    let mut line = String::new();
                    for b in &to[..(n as usize).min(96)] {
                        line += &format!("{b:02x}");
                    }
                    println!("  {line}");
                }
                service::main();
            }
        }
        for option in [false, true] {
            let n = chip::pack(self.overlay, self.packed[option as usize].0, option, false);
            self.packed[option as usize].1 = n.unwrap_or(0);
        }
    }
}

#[unsafe(no_mangle)]
pub extern "C" fn main() -> i32 {
    let mut board = Board::init();
    let mut p = Palette::black();
    p.set(BG.0, Rgb::new(40, 40, 40));
    p.set(INK.0, Rgb::new(255, 255, 255));
    p.set(TITLE.0, Rgb::new(255, 220, 60));
    board.display.set_palette(&p);
    let mut lab = Lab {
        board,
        square: Nv::figure(72, 72),
        wide: Nv::figure(64, 44),
        cell: Nv::figure(72, 56),
        half: Nv::figure(36, 28),
        small: Nv::figure(40, 32),
        screen: Nv::words(320, 240),
        quarter: Nv::words(160, 120),
        overlay: bytes(72 * 56),
        packed: [(bytes(16384), 0), (bytes(16384), 0)],
        big: bytes(320 * 240),
        full: 0,
    };
    for n in [&lab.square, &lab.wide, &lab.cell, &lab.half, &lab.small, &lab.screen, &lab.quarter] {
        n.clean();
    }
    draw_overlay(lab.overlay, 72, 56);
    cache::clean_slice(lab.overlay);
    for (i, b) in lab.big.iter_mut().enumerate() {
        let (x, y) = (i % 320, i / 320);
        *b = if x < 40 && y < 40 { 20 } else if y / 8 % 2 == 0 { 128 + (x * 128 / 320) as u8 } else { 128 + (y * 128 / 240) as u8 };
    }
    cache::clean_slice(lab.big);
    let _ = lab.board.frame.clear(BG);
    lab.text("measuring...", 100, 120, &FONT_9X15, INK);
    lab.show();
    palettes();
    chip::filter(true);
    lab.packs();
    lab.turns();
    lab.times();
    println!("compositor: ready");
    let mut page = 0;
    lab.draw(page);
    loop {
        apx::service();
        while let Some(e) = lab.board.keys.next_event() {
            if !e.pressed {
                continue;
            }
            match e.key {
                Key::Down => page = (page + 1) % PAGES,
                Key::Up => page = (page + PAGES - 1) % PAGES,
                Key::M if page == FULL => lab.full = (lab.full + 1) % 18,
                Key::Shutter => {}
                // the log holds 4 KB: one part at a time, for a computer that reads it (`tools/apxd.py follow`)
                Key::Back => {
                    lab.packs();
                    lab.turns();
                }
                Key::Print => lab.times(),
                _ => continue,
            }
            lab.draw(page);
        }
        if lab.board.quit_asked() {
            apx::exit();
        }
    }
}
