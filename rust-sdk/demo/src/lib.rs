//! vpc-demo: five screens for the Vision Print Camera 211646, written in Rust over the C SDK through the `apx` crate.
//!
//! - FIRE: a fire effect, 160 x 120 cells scaled to the screen.
//! - SPACE: wireframe solids turning over a starfield (integer 3D).
//! - ROCKS: a small game: steer, shoot, survive.
//! - KEYS: the key ladder, live.
//! - INFO: frame times, memory, sound and build figures.
//!
//! Keys: UP/DOWN choose, SHUTTER opens, BACK returns; POWER held 3 s turns the camera off, from any screen.
//! Nothing here touches the flash, the memory card, the image sensors or the printer.
#![no_std]

extern crate alloc;

mod fire;
mod fx;
mod info;
mod keytest;
mod rocks;
mod space;
mod ui;

use alloc::{format, vec::Vec};
use apx::display::{HEIGHT, Rgb, WIDTH};
use apx::sound::{self, Note, Tone, Wave, note};
use apx::time::{Instant, TICK_HZ};
use apx::{Board, Key, KeyEvent, println};
use embedded_graphics::mono_font::ascii::{FONT_6X10, FONT_7X13, FONT_9X15_BOLD, FONT_10X20};

/// 30 frames per second.
const FRAME_TICKS: u32 = TICK_HZ / 30;

/// Frame figures for one screen, averaged over the last second.
#[derive(Clone, Copy, Default)]
pub struct Perf {
    pub frames: u32,
    pub fps: u32,
    pub render_us: u32,
    pub convert_us: u32,
    pub wait_us: u32,
}

pub const SCREENS: [&str; 6] = ["MENU", "FIRE", "SPACE", "ROCKS", "KEYS", "INFO"];

/// What every screen runs in: services the board, reads the keys, watches POWER, sends and paces the frames, measures.
pub struct Shell {
    pub board: Board,
    pub started: Instant,
    pub perf: [Perf; 6],
    pub current: usize,
    power_since: Option<Instant>,
    frame_start: Instant,
    window_start: Instant,
    window: [u64; 4], // frames, render, convert, wait (us) in the current second
    last_report: Instant,
}

impl Shell {
    fn new(board: Board) -> Self {
        let now = Instant::now();
        Shell {
            board,
            started: now,
            perf: [Perf::default(); 6],
            current: 0,
            power_since: None,
            frame_start: now,
            window_start: now,
            window: [0; 4],
            last_report: now,
        }
    }

    /// Enters screen `n` of [`SCREENS`].
    pub fn enter(&mut self, n: usize) {
        self.current = n;
        self.window = [0; 4];
        self.window_start = Instant::now();
        self.last_report = Instant::now();
        println!("VPC-DEMO: {} (heap {} bytes in use)", SCREENS[n], apx::heap::stats().in_use);
    }

    /// Starts a frame: the key events since the last one. POWER held 3 s turns the camera off from here.
    pub fn begin(&mut self) -> Vec<KeyEvent> {
        apx::service();
        self.frame_start = Instant::now();
        let mut events = Vec::new();
        while let Some(e) = self.board.keys.next_event() {
            events.push(e);
        }
        if self.board.keys.held(Key::Power) {
            let since = *self.power_since.get_or_insert_with(Instant::now);
            if since.ms_since() >= 3000 {
                self.power_off();
            }
        } else {
            self.power_since = None;
        }
        events
    }

    pub fn held(&self, key: Key) -> bool {
        self.board.keys.held(key)
    }

    /// Ends a frame: sends it, waits for the next 1/30 s, keeps the figures.
    pub fn end(&mut self) {
        if let Some(since) = self.power_since {
            let ms = since.ms_since();
            if ms > 300 {
                ui::power_overlay(&mut self.board.frame, ms);
            }
        }
        let render = self.frame_start.us_since();
        self.board.display.present(&self.board.frame);
        let ds = self.board.display.stats();
        while self.frame_start.ticks_since() < FRAME_TICKS {
            apx::service();
        }
        self.window[0] += 1;
        self.window[1] += render as u64;
        self.window[2] += ds.convert_us as u64;
        self.window[3] += ds.wait_us as u64;
        if self.window_start.ms_since() >= 1000 {
            let n = self.window[0].max(1);
            let p = &mut self.perf[self.current];
            p.fps = (self.window[0] * 1000 / self.window_start.ms_since() as u64) as u32;
            p.render_us = (self.window[1] / n) as u32;
            p.convert_us = (self.window[2] / n) as u32;
            p.wait_us = (self.window[3] / n) as u32;
            self.window = [0; 4];
            self.window_start = Instant::now();
        }
        self.perf[self.current].frames += 1;
        if self.last_report.ms_since() >= 5000 {
            self.last_report = Instant::now();
            let p = self.perf[self.current];
            let (blocks, underruns) = sound::stats();
            println!(
                "VPC-DEMO: {} {} fps, draw {}.{} ms, convert {}.{} ms, wait {}.{} ms; heap {} B; sound blocks {} underruns {}",
                SCREENS[self.current],
                p.fps,
                p.render_us / 1000,
                p.render_us / 100 % 10,
                p.convert_us / 1000,
                p.convert_us / 100 % 10,
                p.wait_us / 1000,
                p.wait_us / 100 % 10,
                apx::heap::stats().in_use,
                blocks,
                underruns
            );
        }
    }

    /// The frame rate text for headers.
    pub fn fps_text(&self) -> alloc::string::String {
        let p = self.perf[self.current];
        format!("{} FPS  {}.{} MS", p.fps, p.render_us / 1000, p.render_us / 100 % 10)
    }

    fn power_off(&mut self) -> ! {
        let mut pal = ui::base_palette();
        pal.set(16, Rgb::new(0, 0, 0));
        self.board.display.set_palette(&pal);
        let f = &mut self.board.frame;
        let _ = embedded_graphics::draw_target::DrawTarget::clear(f, ui::BLACK);
        ui::text_center(f, "GOODBYE", 160, 100, &FONT_10X20, ui::ACCENT);
        ui::text_center(f, "release POWER", 160, 128, &FONT_7X13, ui::DIM);
        self.board.display.present(&self.board.frame);
        sound::melody(0, &GOODBYE, Wave::Triangle, 160);
        apx::time::delay_ms(400);
        apx::power_off();
    }
}

static HELLO: [Note; 6] = [note(523, 90), note(659, 90), note(784, 90), note(1047, 180), note(0, 60), note(1568, 260)];
static HELLO_BASS: [Note; 3] = [note(131, 270), note(196, 270), note(262, 400)];
static GOODBYE: [Note; 4] = [note(784, 110), note(659, 110), note(523, 110), note(392, 300)];

struct Item {
    name: &'static str,
    what: &'static str,
}

const ITEMS: [Item; 5] = [
    Item { name: "FIRE", what: "A fire effect, 160x120 cells, scaled" },
    Item { name: "SPACE", what: "Wireframe solids over a starfield" },
    Item { name: "ROCKS", what: "A small game: steer, shoot, survive" },
    Item { name: "KEYS", what: "The key ladder, live" },
    Item { name: "INFO", what: "Frame times, memory, sound, build" },
];

/// The menu: an animated background, the five screens, the selected one's description.
fn menu(sh: &mut Shell, selected: &mut usize) -> usize {
    let mut pal = ui::base_palette();
    // 16..79: the moving background, deep blue to teal and back
    pal.gradient(16, 79, &[Rgb::new(8, 12, 30), Rgb::new(16, 40, 70), Rgb::new(20, 70, 90), Rgb::new(16, 40, 70), Rgb::new(8, 12, 30)]);
    sh.board.display.set_palette(&pal);
    sh.enter(0);
    let mut t: u32 = 0;
    let mut col = [0u8; WIDTH];
    let mut row = [0u8; HEIGHT];
    loop {
        for e in sh.begin() {
            if !e.pressed {
                continue;
            }
            match e.key {
                Key::Up => {
                    *selected = (*selected + ITEMS.len() - 1) % ITEMS.len();
                    sound::play(1, Tone::new(Wave::Pulse, 660, 40).volume(90));
                }
                Key::Down => {
                    *selected = (*selected + 1) % ITEMS.len();
                    sound::play(1, Tone::new(Wave::Pulse, 520, 40).volume(90));
                }
                Key::Shutter | Key::M => {
                    sound::play(1, Tone::new(Wave::Square, 440, 120).slide_to(1320).volume(120));
                    return *selected;
                }
                _ => {}
            }
        }
        // Background: the sum of a moving wave across and one down, read from two small tables.
        t = t.wrapping_add(1);
        for (x, c) in col.iter_mut().enumerate() {
            *c = ((fx::sin((x as u32 * 410).wrapping_add(t * 700)) + 16384) >> 10) as u8;
        }
        for (y, r) in row.iter_mut().enumerate() {
            *r = ((fx::sin((y as u32 * 530).wrapping_sub(t * 450)) + 16384) >> 10) as u8;
        }
        let px = sh.board.frame.pixels_mut();
        for (line, &r) in px.chunks_exact_mut(WIDTH).zip(row.iter()) {
            for (p, &c) in line.iter_mut().zip(col.iter()) {
                *p = 16 + ((c + r) & 63);
            }
        }
        let fps = sh.fps_text();
        let f = &mut sh.board.frame;
        ui::text(f, "VISION PRINT CAMERA 211646", 20, 14, &FONT_7X13, ui::DIM);
        ui::text(f, "Rust on the JT5295", 20, 30, &FONT_10X20, ui::TEXT);
        let (x, y0, w) = (20, 62, 180u32);
        ui::fill(f, x, y0, w, 5 * 24 + 8, ui::SHADOW);
        for (i, item) in ITEMS.iter().enumerate() {
            let y = y0 + 4 + 24 * i as i32;
            if i == *selected {
                ui::fill(f, x + 4, y, w - 8, 22, ui::ACCENT);
                ui::text(f, item.name, x + 14, y + 4, &FONT_9X15_BOLD, ui::BLACK);
                ui::text(f, ">", x + w as i32 - 20, y + 4, &FONT_9X15_BOLD, ui::BLACK);
            } else {
                ui::text(f, item.name, x + 14, y + 4, &FONT_9X15_BOLD, ui::TEXT);
            }
        }
        ui::text_bg(f, ITEMS[*selected].what, 20, 196, &FONT_7X13, ui::TEXT, ui::SHADOW);
        // The keys as they sit on the camera.
        let (kx, ky) = (214, 70);
        ui::fill(f, kx, ky, 90, 104, ui::SHADOW);
        ui::text(f, "SHUTTER open", kx + 6, ky + 6, &FONT_6X10, ui::TEXT);
        ui::text(f, "UP/DOWN pick", kx + 6, ky + 22, &FONT_6X10, ui::TEXT);
        ui::text(f, "BACK    back", kx + 6, ky + 38, &FONT_6X10, ui::TEXT);
        ui::text(f, "POWER 3s off", kx + 6, ky + 54, &FONT_6X10, ui::TEXT);
        ui::text(f, "no flash,", kx + 6, ky + 74, &FONT_6X10, ui::DIM);
        ui::text(f, "card, printer", kx + 6, ky + 86, &FONT_6X10, ui::DIM);
        ui::footer(f, &format!("build {}   {}", apx::BUILD_ID, fps));
        sh.end();
    }
}

#[unsafe(no_mangle)]
pub extern "C" fn main() -> i32 {
    let board = Board::init();
    println!(
        "VPC-DEMO: start (rustc {} via rustc_codegen_gcc, build {}); display {}, sound {}",
        env!("RUSTC_VERSION_TEXT"),
        apx::BUILD_ID,
        if board.display.ready() { "ready" } else { "NOT ready" },
        if board.sound { "ready" } else { "off" }
    );
    let mut sh = Shell::new(board);
    sound::melody(0, &HELLO, Wave::Pulse, 150);
    sound::melody(1, &HELLO_BASS, Wave::Triangle, 200);
    let mut selected = 0;
    loop {
        match menu(&mut sh, &mut selected) {
            0 => fire::run(&mut sh),
            1 => space::run(&mut sh),
            2 => rocks::run(&mut sh),
            3 => keytest::run(&mut sh),
            _ => info::run(&mut sh),
        }
        sound::play(1, Tone::new(Wave::Square, 990, 90).slide_to(330).volume(100));
    }
}

/// Whether `key` went down among `events`.
pub fn pressed(events: &[KeyEvent], key: Key) -> bool {
    events.iter().any(|e| e.pressed && e.key == key)
}

