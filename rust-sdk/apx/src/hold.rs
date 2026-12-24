//! POWER held three seconds asks a program to end, and a gauge that fills up on the screen meanwhile says so.
//!
//! The program asks [`crate::Board::quit_asked`] at every turn of its loop and, on `true`, puts its things away and calls [`crate::exit`].
//! The gauge is drawn over the picture on its way to the screen ([`crate::display`]), never in the program's own: nothing to redraw or
//! to put back. A program that does not ask has no gauge. One that sends its own planes asks [`quit_asked`] and calls
//! [`draw_turned`] on them.
use crate::keyicon::{Icon, IconSize};
use crate::time::Instant;

/// How long POWER is held.
pub const HOLD_MS: u32 = 3000;
/// The gauge shows from then on, so that a short press shows nothing.
const SHOW_MS: u32 = 300;
/// POWER is up once it has been for this long: a reading of the keys can be missed while the program is busy.
const UP_MS: u32 = 100;
/// A program that has not asked for this long was busy with something else (a print): what was held then does not count.
const AWAY_MS: u32 = 1000;

#[derive(Clone, Copy)]
struct Hold {
    /// Last seen down, or the first time asked.
    down: Instant,
    asked: Instant,
    /// POWER has been up since the program started: the press that started it does not count.
    armed: bool,
    since: Option<Instant>,
}
static mut HOLD: Option<Hold> = None;

/// Whether POWER has now been held for [`HOLD_MS`]. To be asked at every turn of the program's loop.
pub fn quit_asked() -> bool {
    let now = Instant::now();
    let mut keys = crate::sys::apx_buttons_info { state: 0, raw_state: 0, adc_timeouts: 0, events_dropped: 0, adc: 0, power: 0, led: 0 };
    unsafe { crate::sys::apx_buttons_get_info(&mut keys) };
    // SAFETY: one core, no interrupts, and nothing called from here comes back here.
    let mut hold = unsafe { *&raw const HOLD }.unwrap_or(Hold { down: now, asked: now, armed: false, since: None });
    if hold.asked.ms_since() > AWAY_MS {
        hold.since = None;
    }
    hold.asked = now;
    if keys.state & crate::Key::Power.mask() != 0 {
        hold.down = now;
        if hold.armed && hold.since.is_none() {
            hold.since = Some(now);
        }
    } else if hold.down.ms_since() >= UP_MS {
        hold.armed = true;
        hold.since = None;
    }
    unsafe { HOLD = Some(hold) };
    hold.since.is_some_and(|t| t.ms_since() >= HOLD_MS)
}

/// For how many milliseconds POWER has been held, when the gauge is to be on the screen.
pub fn shown() -> Option<u32> {
    let hold = unsafe { *&raw const HOLD }?;
    let ms = hold.since?.ms_since();
    (ms >= SHOW_MS && hold.asked.ms_since() <= AWAY_MS).then_some(ms)
}

/// The gauge's place on the 320 x 240 screen; all even.
const X: usize = 88;
const Y: usize = 104;
const WIDTH: usize = 144;
const HEIGHT: usize = 32;
const BAR: (core::ops::Range<usize>, core::ops::Range<usize>) = (36..132, 11..21);

/// How the planes of a picture lie in memory: as the picture is seen, or turned as the panel takes it (picture column x is line 319 - x).
#[derive(Clone, Copy)]
pub(crate) enum Layout {
    Plain,
    #[cfg(feature = "te-sync")]
    Turned,
}

impl Layout {
    fn luma(self, x: usize, y: usize) -> usize {
        match self {
            Layout::Plain => y * 320 + x,
            #[cfg(feature = "te-sync")]
            Layout::Turned => (319 - x) * 256 + y,
        }
    }
    /// Of the V, U pair of the 2 x 2 pixels at (x, y), both even.
    fn chroma(self, x: usize, y: usize) -> usize {
        match self {
            Layout::Plain => y / 2 * 320 + x,
            #[cfg(feature = "te-sync")]
            Layout::Turned => (159 - x / 2) * 256 + y,
        }
    }
}

/// What the gauge hides, to put it back in a picture that the program does not send again.
pub(crate) struct Under {
    luma: [[u8; WIDTH]; HEIGHT],
    chroma: [[[u8; 2]; WIDTH / 2]; HEIGHT / 2],
}

impl Under {
    pub(crate) const fn new() -> Under {
        Under { luma: [[0; WIDTH]; HEIGHT], chroma: [[[0; 2]; WIDTH / 2]; HEIGHT / 2] }
    }
    pub(crate) fn keep(&mut self, layout: Layout, luma: &[u8], chroma: &[u8]) {
        for (y, row) in self.luma.iter_mut().enumerate() {
            for (x, p) in row.iter_mut().enumerate() {
                *p = luma[layout.luma(X + x, Y + y)];
            }
        }
        for (y, row) in self.chroma.iter_mut().enumerate() {
            for (x, p) in row.iter_mut().enumerate() {
                let at = layout.chroma(X + 2 * x, Y + 2 * y);
                *p = [chroma[at], chroma[at + 1]];
            }
        }
    }
    pub(crate) fn put_back(&self, layout: Layout, luma: &mut [u8], chroma: &mut [u8]) {
        for (y, row) in self.luma.iter().enumerate() {
            for (x, p) in row.iter().enumerate() {
                luma[layout.luma(X + x, Y + y)] = *p;
            }
        }
        for (y, row) in self.chroma.iter().enumerate() {
            for (x, p) in row.iter().enumerate() {
                chroma[layout.chroma(X + 2 * x, Y + 2 * y)..][..2].copy_from_slice(p);
            }
        }
    }
}

/// The gauge after `ms`: white on a dark ground, whatever the program's colours.
pub(crate) fn draw(ms: u32, layout: Layout, luma: &mut [u8], chroma: &mut [u8]) {
    const GROUND: u8 = 24;
    const EMPTY: u8 = 80;
    const INK: u8 = 240;
    let full = BAR.0.start + BAR.0.len() * ms.min(HOLD_MS) as usize / HOLD_MS as usize;
    for y in 0..HEIGHT {
        for x in 0..WIDTH {
            let edge = x == 0 || y == 0 || x == WIDTH - 1 || y == HEIGHT - 1;
            let bar = BAR.0.contains(&x) && BAR.1.contains(&y);
            luma[layout.luma(X + x, Y + y)] = match (edge, bar) {
                (true, _) => INK,
                (_, true) if x < full => INK,
                (_, true) => EMPTY,
                _ => GROUND,
            };
            if x % 2 == 0 && y % 2 == 0 {
                chroma[layout.chroma(X + x, Y + y)..][..2].fill(128);
            }
        }
    }
    let top = (HEIGHT as i32 - IconSize::Large.side()) / 2;
    Icon::Power.shades(IconSize::Large, 8, top, |x, y, level| {
        luma[layout.luma(X + x as usize, Y + y as usize)] = GROUND + (INK - GROUND) / 3 * level;
    });
}

/// Draws the gauge, if it is to be [`shown`], in a program's own planes: 320 lines of 256 bytes, turned as the panel takes them.
#[cfg(feature = "te-sync")]
pub fn draw_turned(luma: &mut [u8], chroma: &mut [u8]) {
    if let Some(ms) = shown() {
        draw(ms, Layout::Turned, luma, chroma);
    }
}
