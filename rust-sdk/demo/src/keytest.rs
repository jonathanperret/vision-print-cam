//! KEYS: the seven keys drawn where they sit on the camera, lit while held, with a press count; the ladder value read now, against
//! the stock key table's centres; the last events with their times. Each key plays its own note. BACK held 1 s leaves.
use crate::{Shell, ui};
use alloc::{collections::VecDeque, format, string::String};
use apx::display::Rgb;
use apx::sound::{self, Tone, Wave};
use apx::time::Instant;
use apx::Key;
use embedded_graphics::{
    mono_font::ascii::{FONT_6X10, FONT_7X13},
    prelude::*,
    primitives::{PrimitiveStyle, RoundedRectangle, Rectangle, Triangle},
};

/// Where each key is drawn: x, y, width (camera held as for a landscape picture).
fn place(k: Key) -> (i32, i32, u32) {
    match k {
        Key::Up => (12, 64, 50),
        Key::Down => (12, 102, 50),
        Key::Power => (12, 140, 50),
        Key::Back => (258, 64, 50),
        Key::M => (258, 102, 50),
        Key::Print => (258, 140, 50),
        Key::Shutter => (196, 30, 70),
    }
}

fn note_of(k: Key) -> u32 {
    match k {
        Key::Power => 392,
        Key::Up => 523,
        Key::Down => 587,
        Key::Back => 659,
        Key::M => 784,
        Key::Shutter => 880,
        Key::Print => 1047,
    }
}

pub fn run(sh: &mut Shell) {
    sh.enter(4);
    let mut pal = ui::base_palette();
    pal.set(16, Rgb::new(44, 50, 68)); // camera body
    pal.set(17, Rgb::new(8, 10, 14)); // its screen
    sh.board.display.set_palette(&pal);
    let mut counts = [0u32; 7];
    let mut log: VecDeque<String> = VecDeque::new();
    let mut back_since: Option<Instant> = None;
    loop {
        let ev = sh.begin();
        for e in &ev {
            let i = Key::ALL.iter().position(|k| *k == e.key).unwrap_or(0);
            if e.pressed {
                counts[i] += 1;
                sound::play(1, Tone::new(Wave::Triangle, note_of(e.key), 180).volume(170));
            }
            let t = apx::time::ticks_to_us(e.ticks) / 1000;
            log.push_front(format!("{:4}.{:03} {} {}", t / 1000, t % 1000, e.key.name(), if e.pressed { "down" } else { "up" }));
            log.truncate(7);
        }
        if sh.held(Key::Back) {
            let since = *back_since.get_or_insert_with(Instant::now);
            if since.ms_since() > 1000 {
                return;
            }
        } else {
            back_since = None;
        }

        let info = sh.board.keys.info();
        let fps = sh.fps_text();
        let f = &mut sh.board.frame;
        let _ = f.clear(ui::INK);
        ui::header(f, "KEYS", &fps);
        // The camera.
        let _ = RoundedRectangle::with_equal_corners(Rectangle::new(Point::new(70, 52), Size::new(180, 132)), Size::new(10, 10))
            .into_styled(PrimitiveStyle::with_fill(apx::display::Idx(16)))
            .draw(f);
        ui::fill(f, 82, 62, 156, 112, apx::display::Idx(17));
        for (n, line) in log.iter().enumerate() {
            ui::text(f, line, 88, 66 + 15 * n as i32, &FONT_6X10, if n == 0 { ui::TEXT } else { ui::DIM });
        }
        for (i, k) in Key::ALL.iter().enumerate() {
            let (x, y, w) = place(*k);
            let down = info.state & k.mask() != 0;
            let _ = RoundedRectangle::with_equal_corners(Rectangle::new(Point::new(x, y), Size::new(w, 30)), Size::new(6, 6))
                .into_styled(PrimitiveStyle::with_fill(if down { ui::ACCENT } else { ui::PANEL }))
                .draw(f);
            ui::text_center(f, k.name(), x + w as i32 / 2, y + 4, &FONT_6X10, if down { ui::BLACK } else { ui::TEXT });
            ui::text_center(f, &format!("{}", counts[i]), x + w as i32 / 2, y + 16, &FONT_6X10, if down { ui::BLACK } else { ui::DIM });
        }
        // The ladder: 0..1023 across, the stock centres marked.
        let (bx, by, bw) = (20, 198, 280);
        let xof = |v: u32| bx + (v.min(1023) * bw / 1023) as i32;
        ui::fill(f, bx, by, bw, 6, ui::PANEL);
        for k in Key::ALL {
            let x = xof(k.ladder_centre() as u32);
            ui::fill(f, x, by - 3, 1, 12, ui::LINE);
            ui::text_center(f, &k.name()[..2.min(k.name().len())], x, by + 9, &FONT_6X10, ui::DIM);
        }
        let x = xof(info.adc as u32);
        let _ = Triangle::new(Point::new(x - 5, by - 9), Point::new(x + 5, by - 9), Point::new(x, by - 1)).into_styled(PrimitiveStyle::with_fill(ui::ACCENT)).draw(f);
        ui::text(f, &format!("LADDER {:4}", info.adc), 20, 180, &FONT_7X13, ui::TEXT);
        ui::text_right(f, &format!("ADC TIMEOUTS {}  DROPPED {}", info.adc_timeouts, info.events_dropped), 186, 34, &FONT_6X10, ui::DIM);
        ui::footer(f, "Press any key.  Hold BACK 1 s to leave.");
        sh.end();
    }
}

