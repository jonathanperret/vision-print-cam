//! POWER held for a second asks a program to end, and the screen says so meanwhile: the picture closes into the eye of the camera's face, the
//! contrary of how the starter and the camera application open. If the camera turns off next, the eye shuts; if a menu started the program and comes
//! back, the eye stays awake, and the menu opens out of it. Let go before, and the picture opens again; but once the eye is half shut the camera
//! turns off all the same, when it is shut.
//!
//! The program asks [`crate::Board::quit_asked`] at every turn of its loop and, on `true`, puts its things away and calls [`crate::exit`].
//! The face is drawn over the picture on its way to the screen ([`crate::display`]), never in the program's own: nothing to redraw or
//! to put back. A program that does not ask has none. One that sends its own planes asks [`quit_asked`] and calls
//! [`draw_turned`] on them.
//!
//! Without the feature `closing` nothing shows, and only a whole [`HOLD_MS`] counts.
#[cfg(feature = "closing")]
use crate::display::Rgb;
#[cfg(feature = "closing")]
use crate::nv21;
use crate::time::Instant;
#[cfg(feature = "closing")]
use splash::{EYE, EYE_EDGE, EYE_RADIUS, HEIGHT, Look, Order, WIDTH};

/// How long POWER is held.
pub const HOLD_MS: u32 = 1000;
/// Nothing shows before, so that a short press shows nothing; then the circle closes, until [`CLOSED_MS`]; the eye is shut at [`SHUT_MS`],
/// or, when it stays awake, the circle takes until then.
const SHOW_MS: u32 = 200;
const CLOSED_MS: u32 = 550;
const SHUT_MS: u32 = 920;
/// The eye is half shut: from here on POWER may be let go, the camera turns off at [`HOLD_MS`]. Not on the way to a menu.
const COMMIT_MS: u32 = (CLOSED_MS + SHUT_MS) / 2;
/// It opens again so many times faster.
const BACK: u32 = 4;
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
    /// When it was let go, and how far the picture had closed.
    let_go: Option<(Instant, u32)>,
    /// The end leads back to a menu ([`crate::exit`]), not off.
    home: bool,
}
static mut HOLD: Option<Hold> = None;

impl Hold {
    /// Held for long enough to turn off, also if it has been let go since.
    fn committed(&self) -> bool {
        cfg!(feature = "closing") && !self.home && self.since.is_some_and(|since| since.ms_since().saturating_sub(self.down.ms_since()) >= COMMIT_MS)
    }
}

/// Whether POWER has now been held for [`HOLD_MS`], or let go so late that it counts as held ([`COMMIT_MS`]). To be asked at every turn of the program's loop. `power`: whether it is down now
/// ([`crate::Keys::held`]).
pub fn quit_asked(power: bool) -> bool {
    let now = Instant::now();
    // SAFETY: one core, no interrupts, and nothing called from here comes back here.
    let mut hold = unsafe { *&raw const HOLD }.unwrap_or(Hold { down: now, asked: now, armed: false, since: None, let_go: None, home: false });
    if hold.asked.ms_since() > AWAY_MS {
        (hold.since, hold.let_go) = (None, None);
    }
    hold.asked = now;
    if power {
        hold.down = now;
        if hold.armed && hold.since.is_none() {
            (hold.since, hold.home) = (Some(now), crate::exit::possible());
        }
    } else if hold.down.ms_since() >= UP_MS {
        hold.armed = true;
        if hold.committed() {
            // the eye goes on shutting
        } else if let Some(since) = hold.since.take() {
            hold.let_go = Some((now, since.ms_since().min(SHUT_MS)));
        }
    }
    unsafe { HOLD = Some(hold) };
    (power || hold.committed()) && hold.since.is_some_and(|t| t.ms_since() >= HOLD_MS)
}

/// How far the picture has closed, in milliseconds of a hold, when that is to be on the screen: also for a moment after POWER was let go.
#[inline(always)]
pub fn shown() -> Option<u32> {
    if !cfg!(feature = "closing") {
        return None;
    }
    let hold = unsafe { *&raw const HOLD }?;
    let held = hold.since.map_or(0, |t| t.ms_since());
    let back = hold.let_go.map_or(0, |(t, from)| from.saturating_sub(t.ms_since().saturating_mul(BACK)));
    let ms = held.max(back);
    (ms >= SHOW_MS && hold.asked.ms_since() <= AWAY_MS).then_some(ms)
}

#[cfg(feature = "closing")]
/// The face, awake, as build.rs has drawn it: for each two lines, runs of equal blocks of 2 x 2 pixels, their number and the colours of the four; with
/// bit 7 of the number, of all four at once.
mod face {
    include!(concat!(env!("OUT_DIR"), "/face.rs"));
    /// The runs of lines `n` and `n + 1`: first pixel, end, colours (of the first line, then of the second).
    pub fn runs(n: usize) -> impl Iterator<Item = (usize, usize, [u8; 4])> {
        let (mut at, mut x) = (STARTS[n / 2] as usize, 0);
        core::iter::from_fn(move || {
            if x == splash::HEIGHT {
                return None;
            }
            let count = RUNS[at];
            let colours = if count & 0x80 != 0 { [RUNS[at + 1]; 4] } else { [RUNS[at + 1], RUNS[at + 2], RUNS[at + 3], RUNS[at + 4]] };
            at += if count & 0x80 != 0 { 2 } else { 5 };
            let from = x;
            x += 2 * (count & 0x7f) as usize;
            Some((from, x, colours))
        })
    }
}
/// Lines drawn at a time while the eye is shutting.
#[cfg(feature = "closing")]
const LINES: usize = 16;

#[cfg(feature = "closing")]
static TABLE: nv21::Table = {
    let (mut table, mut n) = ([0; 256], 0);
    while n < 256 {
        let [r, g, b] = splash::colour(n as u8);
        let (y, u, v) = Rgb::new(r, g, b).yuv();
        table[n] = nv21::entry(y, u, v);
        n += 1;
    }
    table
};

#[cfg(not(feature = "closing"))]
pub(crate) fn draw(_: u32, _: usize, _: &mut [u8], _: &mut [u8]) {}

/// Closes a picture as far as it is after `ms`: 320 lines of `pitch` bytes, turned as the panel takes them (picture column x is line 319 - x), the
/// V, U pairs of lines n and n + 1 (n even) in line n / 2 of theirs.
#[cfg(feature = "closing")]
pub(crate) fn draw(ms: u32, pitch: usize, luma: &mut [u8], chroma: &mut [u8]) {
    /// To the corner farthest from the eye.
    const WHOLE: i32 = splash::FARTHEST;
    // the eye's middle: line, place in it
    const MIDDLE: (i32, i32) = (WIDTH as i32 - EYE.0, EYE.1);
    // parts of 256: of the way to the eye, fast and then slower; of the eye's own picture in the circle; of the lids' way
    let part = |from: u32, to: u32| (ms.saturating_sub(from) * 256 / (to - from)).min(256) as i32;
    let home = unsafe { *&raw const HOLD }.is_some_and(|h| h.home);
    let left = 256 - part(SHOW_MS, if home { SHUT_MS } else { CLOSED_MS });
    let radius = EYE_RADIUS + ((WHOLE - EYE_RADIUS) * left * left >> 16);
    let over = ((256 - left - 192) * 4).max(0);
    let eye = if home { 256 } else { 256 - splash::smooth(part(CLOSED_MS, SHUT_MS)) };
    /// The two lines, and that of the V, U pairs.
    struct Two<'a>(&'a mut [u8], &'a mut [u8], &'a mut [u8]);
    impl Two<'_> {
        /// Pixels `from..to` (even) as blocks of these colours, so many parts of 256 over what is there.
        fn lay(&mut self, from: usize, to: usize, colours: [u8; 4], over: i32) {
            if from >= to {
                return;
            }
            let [a, b, c, d] = colours.map(|c| TABLE[c as usize]);
            let sum = a + b + c + d;
            for (row, new) in [(&mut *self.0, [a as u8, b as u8]), (&mut *self.1, [c as u8, d as u8]), (&mut *self.2, [(sum >> 12) as u8, (sum >> 22) as u8])] {
                let row = &mut row[from..to];
                if over < 256 {
                    let blend = |p: &mut u8, new: u8| *p = (*p as i32 + ((new as i32 - *p as i32) * over >> 8)) as u8;
                    row.as_chunks_mut::<2>().0.iter_mut().for_each(|[p, q]| (blend(p, new[0]), blend(q, new[1])).1);
                } else if new[0] == new[1] {
                    row.fill(new[0]);
                } else {
                    row.as_chunks_mut::<2>().0.fill(new);
                }
            }
        }
    }
    let mut rows = luma.chunks_exact_mut(2 * pitch).zip(chroma.chunks_exact_mut(pitch)).map(|(two, vu)| {
        let (first, second) = two.split_at_mut(pitch);
        Two(first, second, vu)
    });
    for (n, mut two) in (0..WIDTH).step_by(2).zip(&mut rows) {
        let up = n as i32 + 1 - MIDDLE.0;
        let half = if up.abs() >= radius { 0 } else { (radius * radius - up * up).isqrt() };
        let (from, to) = (((MIDDLE.1 - half).max(0) & !1) as usize, ((MIDDLE.1 + half) as usize & !1).min(HEIGHT));
        for (start, end, colours) in face::runs(n) {
            two.lay(start, end.min(from), colours, 256);
            two.lay(start.max(to), end, colours, 256);
            if over > 0 {
                two.lay(start.max(from), end.min(to), colours, over);
            }
        }
    }
    drop(rows);
    if eye < 256 {
        // the lids: only the eye is drawn
        const REACH: usize = (EYE_EDGE as usize).next_multiple_of(LINES / 2);
        let top = MIDDLE.0 as usize - REACH & !1;
        let mut px = [0; LINES * HEIGHT];
        for n in (top..top + 2 * REACH).step_by(LINES) {
            splash::draw_eye_lines(&mut px, n, Order::Panel, &Look { eye, ..splash::AWAKE });
            for (n, lines) in (n..).step_by(2).zip(px.as_chunks::<{ 2 * HEIGHT }>().0) {
                let (first, second) = luma[n * pitch..][..2 * pitch].split_at_mut(pitch);
                let mut two = Two(first, second, &mut chroma[n / 2 * pitch..][..pitch]);
                let up = (n as i32 + 1 - MIDDLE.0).abs() + 1;
                let half = (EYE_EDGE * EYE_EDGE - up * up).max(0).isqrt() - 1;
                for x in ((MIDDLE.1 - half + 1) as usize & !1..(MIDDLE.1 + half.max(0)) as usize & !1).step_by(2) {
                    two.lay(x, x + 2, [lines[x], lines[x + 1], lines[HEIGHT + x], lines[HEIGHT + x + 1]], 256);
                }
            }
        }
    }
}

/// Closes a program's own picture as far as is to be [`shown`]: planes of 320 lines of 256 bytes, turned as the panel takes them, written anew each time.
pub fn draw_turned(luma: &mut [u8], chroma: &mut [u8]) {
    if let Some(ms) = shown() {
        draw(ms, 256, luma, chroma);
    }
}
