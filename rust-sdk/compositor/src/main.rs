//! What the compositor (`0xc800`), the rotation engine (`0x8980`) and the run-length encoder at `0xd000` can do, tried on the camera: `re/compositor.md`.
//!
//! What a program can check by itself comes first and goes to the log: times, errors, the rotation engine's result compared with the CPU's, what
//! the run-length encoder at `0xd000` writes. Then pages of small windows, each sent with a setting of its own, for a person to look at: DOWN and UP go
//! through them, SHUTTER sends the page again, BACK and PRINT do the measuring again, M measures what sending costs the CPU. POWER held 1 s ends the program. Nothing but the screen, the keys and the USB link is used.
#![no_std]
#![no_main]
#![feature(asm_experimental_arch)]

extern crate alloc;

mod chip;
mod nv;
mod view;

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
use nv::{Nv, PERCENT, bytes};

const BG: Idx = Idx(0);
const INK: Idx = Idx(1);
const TITLE: Idx = Idx(2);
const LANDSCAPE: u8 = 0xa0;
const PANEL: u8 = 0;
const PAGES: usize = 12;

struct Lab {
    board: Board,
    square: Nv,
    wide: Nv,
    cell: Nv,
    half: Nv,
    small: Nv,
    screen: Nv,
    quarter: Nv,
    /// An overlay of 72 x 56, as it is, and through the run-length encoder at 0xd000 with its option off and on (bytes, length).
    overlay: &'static mut [u8],
    packed: [(&'static mut [u8], u32); 2],
    big: &'static mut [u8],
    marked: &'static mut [u8],
    /// The big overlay and the whole picture turned by the rotation engine: 240 bytes a line, as wide as it is sent, since an overlay has no line length; 256 for the picture.
    turned: [&'static mut [u8]; 3],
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
        ratio: None,
    }
}
/// An attempt to make `n` larger or smaller, which does not: 0xc820 is the size read from memory, and it comes out as it is (seen on the camera).
fn scaled(n: &Nv, x: u32, y: u32, w: u32, h: u32) -> Job {
    Job { window: (x, y, w, h), picture: (w, h), after: (w, h), ..plain(n, x, y) }
}
/// `j` read in `order`, from the corner the stock firmware starts that order from (0x0203dd14): the last line for 1 and 5, the last pixel of
/// the line for 2 and 4, both for 3. It knows no 6 and 7 there: 6 from the first pixel, 7 from the last.
fn ordered(n: &Nv, order: u32, j: Job) -> Job {
    let (last_line, last_pixel) = (matches!(order, 1 | 3 | 5 | 7) as u32, matches!(order, 2 | 3 | 4 | 7) as u32);
    Job {
        luma: j.luma + last_line * (n.h - 1) * n.pitch + last_pixel * (n.w - 1),
        chroma: j.chroma + last_line * (n.h / 2 - 1) * n.pitch + last_pixel * (n.w - 1),
        parts: j.parts | order << 8,
        ..j
    }
}
/// The three guesses at what the sizes must be when the order swaps width and height.
fn turned(n: &Nv, order: u32, guess: usize, x: u32, y: u32) -> Job {
    let (s, t) = ((n.w, n.h), (n.h, n.w));
    let (picture, before, after) = [(s, s, s), (t, t, t), (s, t, t)][guess];
    ordered(n, order, Job { window: (x, y, n.h, n.w), picture, before, after, ..plain(n, x, y) })
}

/// A palette word: RGB565, and in byte 2 what looks like how opaque it is, 0 to 31.
fn entry(r: u32, g: u32, b: u32, opaque: u32) -> u32 {
    let [r, g, b] = [r, g, b].map(|v| v * PERCENT / 100);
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
    for i in 0..127 {
        p[128 + i] = entry(2 * i as u32, 255 - 2 * i as u32, 128, 31);
    }
    p[255] = entry(255, 255, 0, 31);
    chip::palette(0, &p);
    // the other palette: light blue in place of red, black in place of white
    for (i, &l) in LEVELS.iter().enumerate() {
        p[1 + i] = entry(0, 255, 255, l);
    }
    p[20] = entry(0, 255, 255, 31);
    p[23] = entry(0, 0, 0, 31);
    chip::palette(1, &p);
}
fn dim(r: u32, g: u32, b: u32) -> Rgb {
    let [r, g, b] = [r, g, b].map(|v| (v * PERCENT / 100) as u8);
    Rgb::new(r, g, b)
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

/// 512 bytes of work on memory that is not in the cache, or as much time in the CPU alone.
#[inline(never)]
fn work(kind: &str, a: &mut [u8], b: &mut [u8], n: usize) {
    let at = n * 512 % a.len();
    let (from, to) = (a[at..at + 512].as_mut_ptr().cast::<u32>(), b[at..at + 512].as_mut_ptr().cast::<u32>());
    // SAFETY: 128 words in each, aligned (the buffers are at multiples of 64)
    unsafe {
        match kind.as_bytes()[0] {
            b'r' => (0..128).for_each(|i| _ = from.add(i).read_volatile()),
            b'w' => (0..128).for_each(|i| to.add(i).write_volatile(n as u32)),
            b'c' => (0..128).for_each(|i| to.add(i).write_volatile(from.add(i).read_volatile())),
            _ => _ = core::hint::black_box((0..64u32).fold(n as u32, |v, i| v.wrapping_mul(i | 1))),
        }
    }
}
fn spr_ack() {
    apx::spr::write(0x89a8, 1);
}
fn palettes_again() {
    chip::palette(0, core::hint::black_box(&[0u32; 256]));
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
                    jobs.push((format!("order {order}"), ordered(&self.square, order, plain(&self.square, x, y))));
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
                jobs.push(("order 3".into(), ordered(&self.cell, 3, base(5))));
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
                    ("no bit 7", 1 << 7, None), // the scaler: the one bit that is on as usual
                ];
                for (i, (name, bits, extra)) in tries.into_iter().enumerate() {
                    let (x, y) = grid(i);
                    let j = plain(&self.cell, x, y);
                    jobs.push((name.into(), Job { parts: j.parts ^ bits, extra, ..j }));
                }
                "5 unknown bits"
            }
            _ => {
                let o = Overlay { size: (320, 240), place: (0, 0), data: self.big.as_ptr() as u32, length: 320 * 240 };
                let whole = plain(&self.screen, 0, 0);
                let alone = Job { parts: PLAIN & !1 | 2, overlays: [Some(o), None], ..whole };
                let panel = |guess| Job { madctl: PANEL, ..turned(&self.screen, 4, guess, 0, 0) };
                let upright = (240, 320);
                let engine = Job {
                    madctl: PANEL, window: (0, 0, 240, 320), picture: upright, before: upright, after: upright,
                    luma: self.turned[1].as_ptr() as u32, chroma: self.turned[2].as_ptr() as u32, pitch: 256, ..whole
                };
                let turned_overlay = Overlay { size: (240, 320), data: self.turned[0].as_ptr() as u32, length: 240 * 320, ..o };
                let (name, j) = match page {
                    5 => ("6 overlay alone", alone),
                    6 => ("7 order 4, sizes a", panel(0)),
                    7 => ("8 order 4, sizes b", panel(1)),
                    8 => ("9 order 4, sizes c", panel(2)),
                    9 => ("10 rotation engine", engine),
                    10 => ("11 overlay, engine", Job { parts: PLAIN & !1 | 2, overlays: [Some(turned_overlay), None], ..engine }),
                    _ => ("12 overlay, order 4", Job { parts: PLAIN & !1 | 2 | 4 << 8, overlays: [Some(o), None], ..panel(1) }),
                };
                self.page(name, &[]);
                time::delay_ms(1200);
                chip::run(name, &j);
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

    /// Enlarging does not end as the stock firmware's routine would set it: which setting does?
    fn enlarge(&mut self) {
        println!("enlarging");
        let q = scaled(&self.quarter, 0, 0, 320, 240);
        let (small, large) = ((160, 120), (320, 240));
        let tries: [(&str, Job); 13] = [
            ("c820 small", Job { picture: small, ..q }),
            ("as it should be", q),
            ("ratio inverted", Job { ratio: Some((2 << 16, 2 << 16)), ..q }),
            ("c928 c92c swapped", Job { before: large, after: small, ratio: Some((1 << 15, 1 << 15)), ..q }),
            ("ratio 1", Job { ratio: Some((1 << 16, 1 << 16)), ..q }),
            ("ratio of size - 1", Job { ratio: Some(((159 << 16) / 319, (119 << 16) / 239)), ..q }),
            ("bus half as fast", Job { extra: Some((0x887c, 21 << 2)), ..q }),
            ("bus a quarter as fast", Job { extra: Some((0x887c, 43 << 2)), ..q }),
            ("bit 11", Job { parts: q.parts | 1 << 11, ..q }),
            ("bit 12", Job { parts: q.parts | 1 << 12, ..q }),
            ("to 164x120", scaled(&self.quarter, 0, 0, 164, 120)),
            ("to 160x124", scaled(&self.quarter, 0, 0, 160, 124)),
            ("to 176x132", scaled(&self.quarter, 0, 0, 176, 132)),
        ];
        for (name, j) in &tries {
            chip::run(name, j);
        }
        for (w, h) in [(160, 120), (240, 180), (300, 200), (80, 60), (40, 30), (20, 16)] {
            chip::run(&format!("320x240 to {w}x{h}"), &scaled(&self.screen, 0, 0, w, h));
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
        for bytes_only in [false, true] {
            for during in [false, true] {
                dy.fill(0);
                dvu.fill(0);
                cache::flush(dy.as_ptr() as u32, dy.len());
                cache::flush(dvu.as_ptr() as u32, dvu.len());
                let t = Turn {
                    bytes_only,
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
                // to the left: the last column of the source becomes the first line; the wrong bytes, with the first and last places they are at
                let (mut wrong, mut places) = ([0u32; 2], [(0, 0); 2]);
                // of the wrong ones: those that were ff, those in the last byte of a word, and what they became, all or-ed and and-ed
                let mut how = (0u32, 0u32, 0u8, 0xffu8);
                for y in 0..H {
                    for x in 0..W {
                        if dy[(W - 1 - x) * TO + y] != sy[y * W + x] {
                            if wrong[0] == 0 {
                                places[0] = (x, y);
                            }
                            places[1] = (x, y);
                            wrong[0] += 1;
                            let found = dy[(W - 1 - x) * TO + y];
                            how = (how.0 + (sy[y * W + x] == 0xff) as u32, how.1 + (y % 4 == 3) as u32, how.2 | found, how.3 & found);
                        }
                    }
                    service::main();
                }
                for y in 0..H / 2 {
                    for x in 0..W / 2 {
                        wrong[1] += (dvu[(W / 2 - 1 - x) * TO + 2 * y..][..2] != svu[y * W + 2 * x..][..2]) as u32;
                    }
                }
                let untouched = dvu.iter().all(|&b| b == 0);
                println!(
                    "turn bit {} {}: {turned:?} ticks, picture sent {sent:?}; wrong {wrong:?} from {:?} to {:?}, colour untouched {untouched}, {how:x?}",
                    bytes_only as u32,
                    if during { "while a picture is sent" } else { "alone" },
                    places[0],
                    places[1],
                );
                service::main();
            }
        }
    }

    /// What sending costs the CPU: how much work on the memory it does meanwhile, against the same time with nothing sent. And the steps an 8-bit
    /// picture needs in place of the conversion to NV21.
    fn costs(&mut self) {
        println!("costs");
        let whole = plain(&self.screen, 0, 0);
        let up = (240, 320);
        let engine = Job {
            madctl: PANEL, window: (0, 0, 240, 320), picture: up, before: up, after: up,
            luma: self.turned[1].as_ptr() as u32, chroma: self.turned[2].as_ptr() as u32, pitch: 256, ..whole
        };
        let o = Overlay { size: up, place: (0, 0), data: self.turned[0].as_ptr() as u32, length: 240 * 320 };
        let alone = Job { parts: PLAIN & !1 | 2, overlays: [Some(o), None], ..engine };
        let jobs: [(&str, Option<Job>); 6] = [
            ("nothing", None),
            ("NV21 landscape", Some(whole)),
            ("NV21 turned", Some(engine)),
            ("NV21 order 4", Some(Job { madctl: PANEL, ..turned(&self.screen, 4, 2, 0, 0) })),
            ("overlay alone", Some(alone)),
            ("nothing again", None),
        ];
        let (a, b) = (bytes(65536), bytes(65536));
        for kind in ["read", "write", "copy", "multiply"] {
            for (name, job) in &jobs {
                let (mut units, mut ticks, mut errors) = (0u32, 0u32, 0u32);
                for _ in 0..10 {
                    if job.as_ref().is_some_and(|j| !chip::start(j)) {
                        errors += 1;
                        continue;
                    }
                    let from = time::ticks();
                    loop {
                        work(kind, a, b, units as usize);
                        units += 1;
                        let since = time::ticks().wrapping_sub(from);
                        if if job.is_some() { chip::done() || since > 1000 } else { since >= 387 } {
                            errors += (since > 1000) as u32;
                            ticks += since;
                            break;
                        }
                    }
                    if let Some(j) = job {
                        chip::finish(j);
                    }
                    service::main();
                }
                println!("{kind}, {name}: {} units of 512 bytes a second, {ticks} ticks for 10, errors {errors}", units as u64 * 32768 / ticks.max(1) as u64);
            }
        }
        // the turn of bytes, with the CPU idle and at work; then what the CPU itself has to do
        let t = Turn { bytes_only: true, w: 320, h: 240, from: (self.marked.as_ptr() as u32, 0, 320), to: (self.turned[0].as_ptr() as u32, 0, 240) };
        for kind in ["", "read", "write", "copy"] {
            let (from, mut units) = (time::ticks(), 0);
            for _ in 0..50 {
                chip::turn_start(&t);
                time::ticks();
                while !chip::turn_done() {
                    if !kind.is_empty() {
                        work(kind, a, b, units);
                        units += 1;
                    }
                }
                spr_ack();
            }
            println!("50 turns of bytes, CPU at '{kind}': {} ticks, {units} units", time::ticks().wrapping_sub(from));
            service::main();
        }
        let timed = |name: &str, f: &mut dyn FnMut()| {
            let from = time::ticks();
            for _ in 0..50 {
                f();
                time::ticks(); // it loses half a second for each half second it is not asked
            }
            println!("50 times {name}: {} ticks", time::ticks().wrapping_sub(from));
            service::main();
        };
        timed("write the picture back from the cache", &mut || cache::clean(self.marked.as_ptr() as u32, 320 * 240));
        timed("invalidate the turned one", &mut || cache::invalidate(self.turned[0].as_ptr() as u32, 240 * 320));
        timed("the palette", &mut palettes_again);
        // a game's picture as DOOM makes it, and as an overlay; the data only has to be there
        let game: &[u8] = &self.big[..2 * 120 * 160];
        let t = view::Tables { luma: core::array::from_fn(|i| i as u8), chroma: core::array::from_fn(|i| 0x8080 ^ i as u16) };
        let [o, y, c] = self.turned.each_mut().map(|t| t.as_mut_ptr());
        // SAFETY: the planes have 240, 256 and 256 bytes a line, more than what is written; `big` is a multiple of 64.
        timed("a game's view to NV21, turned", &mut || unsafe {
            view::nv21(game.as_ptr().cast(), &t, y, c);
            cache::clean(y as u32, view::PITCH * 320);
            cache::clean(c as u32, view::PITCH * 160);
        });
        timed("a game's view to an overlay, turned", &mut || unsafe {
            view::overlay(game.as_ptr().cast(), o);
            cache::clean(o as u32, view::OVERLAY_PITCH * 320);
        });
        // the tables give a colour's own number as its brightness: both must be the same picture, but for the 255 that are not to be sent
        let (mut same, mut marks) = (0, 0);
        for (a, b) in self.turned[1].chunks(view::PITCH).zip(self.turned[0].chunks(view::OVERLAY_PITCH)).take(320) {
            for (i, (a, b)) in a.iter().zip(b).enumerate() {
                same += (a == b) as u32;
                marks += (i % 4 == 3 && (*a, *b) == (255, 254)) as u32;
            }
        }
        println!("{same} pixels the same in both, {marks} of colour 255 changed, of {}", 320 * view::OVERLAY_PITCH);
        self.turn_pages();
        self.show();
        println!("conversion to NV21 by apx: {} us", self.board.display.stats().convert_us);
        palettes();
    }

    /// What pages 10 and 11 show, turned by the rotation engine.
    fn turn_pages(&mut self) {
        let (w, h, to) = (320, 240, 256);
        for (bytes_only, from, to) in [
            (true, (self.marked.as_ptr() as u32, 0, w), (self.turned[0].as_ptr() as u32, 0, 240)),
            (false, (self.screen.luma(), self.screen.chroma(), self.screen.pitch), (self.turned[1].as_ptr() as u32, self.turned[2].as_ptr() as u32, to)),
        ] {
            chip::turn_start(&Turn { bytes_only, w, h, from, to });
            println!("turned for the pages: {}", chip::turn_wait());
        }
    }

    /// What the run-length encoder at 0xd000 makes of simple data.
    fn packs(&mut self) {
        println!("run-length encoder at 0xd000");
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
                    println!("  ... {:02x?}", &to[(n as usize).saturating_sub(8)..n as usize]);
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
    p.set(BG.0, dim(40, 40, 40));
    p.set(INK.0, dim(255, 255, 255));
    p.set(TITLE.0, dim(255, 220, 60));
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
        marked: bytes(320 * 240),
        turned: [bytes(240 * 320), bytes(256 * 320), bytes(256 * 160)],
    };
    for n in [&lab.square, &lab.wide, &lab.cell, &lab.half, &lab.small, &lab.screen, &lab.quarter] {
        n.clean();
    }
    draw_overlay(lab.overlay, 72, 56);
    cache::clean_slice(lab.overlay);
    for (i, b) in lab.big.iter_mut().enumerate() {
        let (x, y) = (i % 320, i / 320);
        let f = (100..124).contains(&x) && (40..200).contains(&y) || (100..200).contains(&x) && (40..64).contains(&y) || (100..170).contains(&x) && (100..124).contains(&y);
        *b = if x < 40 && y < 40 { 20 } else if f { 23 } else if y / 8 % 2 == 0 { 128 + (x * 127 / 320) as u8 } else { 128 + (y * 127 / 240) as u8 };
    }
    cache::clean_slice(lab.big);
    // The same with a square of colour 255, yellow, and under it one of 254: only the rotation engine makes something of a 255 that can be sent.
    lab.marked.copy_from_slice(lab.big);
    for (i, b) in lab.marked.iter_mut().enumerate() {
        match (i % 320, i / 320) {
            (240..280, 40..80) => *b = 255,
            (240..280, 90..130) => *b = 254,
            _ => {}
        }
    }
    cache::clean_slice(lab.marked);
    let _ = lab.board.frame.clear(BG);
    lab.text("measuring...", 100, 120, &FONT_9X15, INK);
    lab.show();
    palettes();
    chip::filter(true);
    lab.packs();
    lab.turns();
    lab.turn_pages();
    lab.enlarge();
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
                Key::Shutter => {}
                // the log holds 4 KB: one part at a time, for a computer that reads it (`tools/apxd.py follow`)
                Key::Back => {
                    lab.packs();
                    lab.turns();
                }
                Key::Print => {
                    lab.enlarge();
                    lab.times();
                }
                Key::M => lab.costs(),
                _ => continue,
            }
            lab.draw(page);
        }
        if lab.board.quit_asked() {
            apx::exit();
        }
    }
}
