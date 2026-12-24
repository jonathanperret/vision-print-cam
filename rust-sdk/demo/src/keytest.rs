//! KEYS: the seven keys drawn where they sit on the camera, lit while held, with a press count; the ladder value read now, against
//! the stock key table's centres; the last events with their times. BACK held 1 s leaves.
//!
//! Sound: while the ladder reads anything but idle, a continuous tone whose pitch is the ladder value itself (0..1023 over four
//! octaves from 110 Hz). It follows the raw reading, not the decoded key, so a value the key table does not know (two keys at once,
//! a key half pressed) gives a pitch of its own.
use crate::{Shell, ui};
use alloc::{collections::VecDeque, format, string::String};
use apx::display::Rgb;
use apx::sound::{self, Wave};
use apx::time::Instant;
use apx::Key;
use apx::keyicon::{self, Icon, IconSize};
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

/// Above this the ladder is idle (it reads 1023 with no key; the highest key, DOWN, was measured at 916).
const IDLE_ABOVE: u16 = 990;
const VOICE: usize = 2;

/// Ladder value to pitch: 0..1023 over four octaves from 110 Hz to 1760 Hz, 48 semitones, interpolated between them so that the
/// pitch moves smoothly with the value.
pub fn pitch(adc: u16) -> u32 {
    // 2^(k/12) in 16.16
    const SEMI: [u32; 13] = [65536, 69433, 73562, 77936, 82570, 87480, 92682, 98193, 104032, 110218, 116772, 123715, 131072];
    let s = adc.min(1023) as u32 * 48 * 256 / 1023; // semitones, in 1/256
    let (n, frac) = (s >> 8, s & 255);
    let (octave, k) = (n / 12, (n % 12) as usize);
    let ratio = SEMI[k] + (((SEMI[k + 1] - SEMI[k]) * frac) >> 8);
    ((110 * ratio) >> 16) << octave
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
    let mut sounding = false;
    loop {
        let ev = sh.begin();
        for e in &ev {
            let i = Key::ALL.iter().position(|k| *k == e.key).unwrap_or(0);
            if e.pressed {
                counts[i] += 1;
            }
            let t = apx::time::ticks_to_us(e.ticks) / 1000;
            log.push_front(format!("{:4}.{:03} {} {}", t / 1000, t % 1000, e.key.name(), if e.pressed { "down" } else { "up" }));
            log.truncate(7);
        }
        if sh.held(Key::Back) {
            let since = *back_since.get_or_insert_with(Instant::now);
            if since.ms_since() > 1000 {
                sound::release(VOICE, 60);
                return;
            }
        } else {
            back_since = None;
        }

        let info = sh.board.keys.info();
        // The tone: on while the ladder is not idle, its pitch the value read, gliding over one frame to the new value.
        let hz = pitch(info.adc);
        if info.adc <= IDLE_ABOVE {
            if !sounding {
                sound::hold(VOICE, Wave::Triangle, hz, 170);
                sounding = true;
            } else {
                sound::glide(VOICE, hz, 33);
            }
        } else if sounding {
            sound::release(VOICE, 80);
            sounding = false;
        }
        let fps = sh.fps_text();
        let f = &mut sh.board.frame;
        let _ = f.clear(ui::INK);
        ui::header(f, "KEYS", &fps);
        // The camera.
        let _ = RoundedRectangle::with_equal_corners(Rectangle::new(Point::new(70, 52), Size::new(180, 124)), Size::new(10, 10))
            .into_styled(PrimitiveStyle::with_fill(apx::display::Idx(16)))
            .draw(f);
        ui::fill(f, 82, 62, 156, 108, apx::display::Idx(17));
        for (n, line) in log.iter().enumerate() {
            ui::text(f, line, 88, 66 + 15 * n as i32, &FONT_6X10, if n == 0 { ui::TEXT } else { ui::DIM });
        }
        for (i, k) in Key::ALL.iter().enumerate() {
            let (x, y, w) = place(*k);
            let down = info.state & k.mask() != 0;
            let _ = RoundedRectangle::with_equal_corners(Rectangle::new(Point::new(x, y), Size::new(w, 30)), Size::new(6, 6))
                .into_styled(PrimitiveStyle::with_fill(if down { ui::ACCENT } else { ui::PANEL }))
                .draw(f);
            let label = format!("{}{}", Icon::from(*k).marker(), if *k == Key::M { "" } else { k.name() });
            ui::keys_center(f, &label, x + w as i32 / 2, y + 4, &FONT_6X10, if down { ui::BLACK_ON_ACCENT } else { ui::TEXT_ON_PANEL });
            ui::text_center(f, &format!("{}", counts[i]), x + w as i32 / 2, y + 16, &FONT_6X10, if down { ui::BLACK } else { ui::DIM });
        }
        // The ladder: 0..1023 across, the stock centres marked.
        let (bx, by, bw) = (20, 200, 280);
        let xof = |v: u32| bx + (v.min(1023) * bw / 1023) as i32;
        ui::fill(f, bx, by, bw, 6, ui::PANEL);
        for k in Key::ALL {
            let x = xof(k.ladder_centre() as u32);
            ui::fill(f, x, by - 3, 1, 12, ui::LINE);
            keyicon::draw_shaded(f, Icon::from(k), IconSize::Small, Point::new(x - 7, by + 9), ui::DIM_ON_INK);
        }
        let x = xof(info.adc as u32);
        let _ = Triangle::new(Point::new(x - 5, by - 9), Point::new(x + 5, by - 9), Point::new(x, by - 1)).into_styled(PrimitiveStyle::with_fill(ui::ACCENT)).draw(f);
        ui::text(f, &format!("LADDER {:4}", info.adc), 20, 177, &FONT_7X13, ui::TEXT);
        if sounding {
            ui::text_right(f, &format!("TONE {} HZ", hz), 300, 177, &FONT_7X13, ui::ACCENT);
        }
        ui::text_right(f, &format!("ADC TIMEOUTS {}  DROPPED {}", info.adc_timeouts, info.events_dropped), 186, 34, &FONT_6X10, ui::DIM);
        ui::footer(f, "Press any key.  Hold ↩ 1 s to leave.");
        sh.end();
    }
}

