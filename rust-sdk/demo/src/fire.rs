//! FIRE: heat cells (160 x 120) rise, drift and cool; each cell is drawn as 2 x 2 pixels through a 64-entry palette.
//! SHUTTER turns the source on and off, UP/DOWN set the wind, M changes the colours.
use crate::{Shell, fx::Rng, pressed, ui};
use alloc::{format, vec};
use apx::Key;
use apx::display::{Rgb, WIDTH};
use apx::sound::{self, Tone, Wave};
use embedded_graphics::mono_font::ascii::FONT_7X13;

const FW: usize = 160;
const FH: usize = 120;
const LEVELS: u8 = 63;

const COLOURS: [(&str, [Rgb; 6]); 3] = [
    ("EMBER", [Rgb::new(0, 0, 0), Rgb::new(70, 6, 4), Rgb::new(180, 30, 8), Rgb::new(240, 110, 20), Rgb::new(255, 210, 80), Rgb::new(255, 255, 230)]),
    ("GAS", [Rgb::new(0, 0, 0), Rgb::new(6, 10, 60), Rgb::new(20, 50, 170), Rgb::new(60, 140, 250), Rgb::new(150, 220, 255), Rgb::new(250, 255, 255)]),
    ("COPPER", [Rgb::new(0, 0, 0), Rgb::new(4, 40, 20), Rgb::new(10, 120, 60), Rgb::new(60, 200, 120), Rgb::new(170, 250, 170), Rgb::new(250, 255, 240)]),
];

fn palette(kind: usize) -> apx::display::Palette {
    let mut p = ui::base_palette();
    p.gradient(16, 16 + LEVELS, &COLOURS[kind].1);
    p
}

pub fn run(sh: &mut Shell) {
    sh.enter(1);
    let mut kind = 0;
    sh.board.display.set_palette(&palette(kind));
    let mut heat = vec![0u8; FW * FH];
    let mut rng = Rng::new(apx::time::ticks() | 1);
    let mut source = true;
    let mut wind: i32 = 0;
    loop {
        let ev = sh.begin();
        if pressed(&ev, Key::Back) {
            return;
        }
        if pressed(&ev, Key::Shutter) {
            source = !source;
            sound::play(2, Tone::new(Wave::Noise, if source { 900 } else { 300 }, 250).slide_to(if source { 4000 } else { 80 }).volume(120));
        }
        if pressed(&ev, Key::Up) {
            wind = (wind + 1).min(2);
        }
        if pressed(&ev, Key::Down) {
            wind = (wind - 1).max(-2);
        }
        if pressed(&ev, Key::M) {
            kind = (kind + 1) % COLOURS.len();
            sh.board.display.set_palette(&palette(kind));
        }

        // The source: the bottom row, flickering; without it, it cools.
        let bottom = (FH - 1) * FW;
        for x in 0..FW {
            let r = rng.next();
            heat[bottom + x] = if source { LEVELS - (r & 7) as u8 } else { heat[bottom + x].saturating_sub((r & 3) as u8) };
        }
        // Each cell moves up one row, drifts by -1..1 plus the wind, and cools by one level one time in two.
        const DX: [i32; 4] = [-1, 0, 1, 0];
        for y in 1..FH {
            let mut bits = 0u32;
            for x in 0..FW {
                if x % 8 == 0 {
                    bits = rng.next();
                }
                let r = bits & 15;
                bits >>= 4;
                let src = heat[y * FW + x];
                let dst = (x as i32 + DX[(r & 3) as usize] + if r & 8 != 0 { wind } else { 0 }).clamp(0, FW as i32 - 1) as usize;
                let cool = ((r >> 2) & 1) as u8;
                heat[(y - 1) * FW + dst] = src.saturating_sub(cool);
            }
        }
        // Scale 2 x 2 into the frame.
        let px = sh.board.frame.pixels_mut();
        for (y, cells) in heat.chunks_exact(FW).enumerate() {
            let (top, bottom) = px[2 * y * WIDTH..(2 * y + 2) * WIDTH].split_at_mut(WIDTH);
            for (pair, &h) in top.as_chunks_mut::<2>().0.iter_mut().zip(cells) {
                *pair = [16 + h, 16 + h];
            }
            bottom.copy_from_slice(top);
        }
        // An ember now and then.
        if source && rng.below(5) == 0 {
            sound::play(3, Tone::new(Wave::Noise, 2000 + rng.below(4000), 25).volume(30 + rng.below(30) as u8));
        }

        let fps = sh.fps_text();
        let f = &mut sh.board.frame;
        ui::header(f, "FIRE", &fps);
        let w = match wind {
            -2 => "<<",
            -1 => "<",
            1 => ">",
            2 => ">>",
            _ => "-",
        };
        ui::text_bg(f, &format!("{}  WIND {}  SOURCE {}", COLOURS[kind].0, w, if source { "ON" } else { "OFF" }), 8, 26, &FONT_7X13, ui::TEXT, ui::SHADOW);
        ui::footer(f, "SHUTTER source  UP/DOWN wind  M colours  BACK menu");
        sh.end();
    }
}
