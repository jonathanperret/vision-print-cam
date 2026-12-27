//! POWER held for a second asks a program to end, and the screen says so meanwhile: the picture closes into the eye of the camera's face, the
//! contrary of how the starter and the camera application open. If the camera turns off next, the eye shuts; if a menu started the program and comes
//! back, the eye stays awake, and the menu opens out of it. Let go before, and the picture opens again.
//!
//! The program asks [`crate::Board::quit_asked`] at every turn of its loop and, on `true`, puts its things away and calls [`crate::exit`].
//! The face is drawn over the picture on its way to the screen ([`crate::display`]), never in the program's own: nothing to redraw or
//! to put back. A program that does not ask has none. One that sends its own planes asks [`quit_asked`] and calls
//! [`draw_turned`] on them.
#[cfg(feature = "closing")]
use crate::display::Rgb;
#[cfg(feature = "closing")]
use crate::nv21;
use crate::time::Instant;
#[cfg(feature = "closing")]
use splash::{EYE, EYE_PATCH, EYE_RADIUS, Look, Order, Pixels};

/// How long POWER is held.
pub const HOLD_MS: u32 = 1000;
/// Nothing shows before, so that a short press shows nothing; then the circle closes, until [`CLOSED_MS`]; the eye is shut at [`SHUT_MS`],
/// or, when it stays awake, the circle takes until then.
const SHOW_MS: u32 = 200;
#[cfg(feature = "closing")]
const CLOSED_MS: u32 = 550;
const SHUT_MS: u32 = 920;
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

/// Whether POWER has now been held for [`HOLD_MS`]. To be asked at every turn of the program's loop. `power`: whether it is down now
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
        if let Some(since) = hold.since.take() {
            hold.let_go = Some((now, since.ms_since().min(SHUT_MS)));
        }
    }
    unsafe { HOLD = Some(hold) };
    power && hold.since.is_some_and(|t| t.ms_since() >= HOLD_MS)
}

/// How far the picture has closed, in milliseconds of a hold, when that is to be on the screen: also for a moment after POWER was let go.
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

/// How the planes of a picture lie in memory: as the picture is seen, or turned as the panel takes it (picture column x is line 319 - x).
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Layout {
    Plain,
    Turned,
}
#[cfg(feature = "closing")]
impl Layout {
    /// Lines, pixels in one, bytes from one to the next in the planes, the eye's middle (line, place in it), and the face's order.
    /// The V, U pairs of lines n and n + 1 (n even) are in line n / 2 of theirs.
    fn shape(self) -> (usize, usize, usize, (i32, i32), Order) {
        match self {
            Layout::Plain => (240, 320, 320, (EYE.1, EYE.0), Order::Rows),
            Layout::Turned => (320, 240, 256, (320 - EYE.0, EYE.1), Order::Panel),
        }
    }
}

#[cfg(feature = "closing")]
/// The program's picture as it was, whole.
#[repr(C, align(32))]
struct Under {
    luma: [u8; 256 * 320],
    chroma: [u8; 256 * 160],
}

#[cfg(feature = "closing")]
/// The face, and what is under its eye.
#[repr(C, align(32))]
struct Face {
    px: Pixels,
    patch: [[u8; EYE_PATCH]; EYE_PATCH],
}
#[cfg(feature = "closing")]
/// 80 KB and 120 KB, taken from the heap when the picture starts to close and given back when it is whole again ([`free`]). Without room for
/// the first nothing is drawn; without room for the second only a picture that is about to be followed by another, a live one.
static mut FACE: *mut Face = core::ptr::null_mut();
#[cfg(feature = "closing")]
static mut UNDER: *mut Under = core::ptr::null_mut();
#[cfg(feature = "closing")]
/// What is in `FACE`: for which layout, and with the eye how far open.
static mut DRAWN: Option<(Layout, i32)> = None;

#[cfg(feature = "closing")]
/// # Safety
/// Any bytes make a T, and the last one that was given is no longer used.
unsafe fn taken<T>(place: *mut *mut T) -> Option<&'static mut T> {
    unsafe {
        if (*place).is_null() {
            *place = alloc::alloc::alloc(core::alloc::Layout::new::<T>()).cast();
        }
        (*place).as_mut()
    }
}
#[cfg(feature = "closing")]
/// Gives the memory back.
pub(crate) fn free() {
    // SAFETY: one core, no interrupts; whoever uses them lets go of them before it returns.
    unsafe {
        if !FACE.is_null() {
            alloc::alloc::dealloc(FACE.cast(), core::alloc::Layout::new::<Face>());
        }
        if !UNDER.is_null() {
            alloc::alloc::dealloc(UNDER.cast(), core::alloc::Layout::new::<Under>());
        }
        (FACE, UNDER, DRAWN) = (core::ptr::null_mut(), core::ptr::null_mut(), None);
    }
}
#[cfg(feature = "closing")]
/// Keeps a picture that is about to be closed; false: no room.
pub(crate) fn keep(luma: &[u8], chroma: &[u8]) -> bool {
    // SAFETY: as in `free`. The face comes first: nothing is drawn without it.
    let Some(under) = (unsafe { taken(&raw mut FACE).and_then(|_| taken(&raw mut UNDER)) }) else { return false };
    under.luma[..luma.len()].copy_from_slice(luma);
    under.chroma[..chroma.len()].copy_from_slice(chroma);
    true
}
#[cfg(feature = "closing")]
/// The picture that was kept last, whole again; false: there is none.
pub(crate) fn put_back(luma: &mut [u8], chroma: &mut [u8]) -> bool {
    // SAFETY: as in `free`.
    let Some(under) = (unsafe { UNDER.as_ref() }) else { return false };
    luma.copy_from_slice(&under.luma[..luma.len()]);
    chroma.copy_from_slice(&under.chroma[..chroma.len()]);
    true
}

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

#[cfg(feature = "closing")]
/// The face with its eye `eye` / 256 open.
fn face(layout: Layout, eye: i32) -> Option<&'static Pixels> {
    let order = layout.shape().4;
    // SAFETY: as in `free`; only `draw` comes here.
    let (face, drawn) = unsafe { (taken(&raw mut FACE)?, &mut *&raw mut DRAWN) };
    if drawn.is_none_or(|(l, _)| l != layout) {
        splash::draw_face(&mut face.px, order, 256);
        splash::eye_patch(&mut face.px, order, &mut face.patch, false);
        *drawn = Some((layout, -1));
    }
    if *drawn != Some((layout, eye)) {
        splash::eye_patch(&mut face.px, order, &mut face.patch, true);
        splash::draw_eye(&mut face.px, order, &Look { eye, ..splash::AWAKE });
        *drawn = Some((layout, eye));
    }
    Some(&face.px)
}

#[cfg(feature = "closing")]
/// The picture closed as far as it is after `ms`. `luma`, `chroma`: the picture itself, untouched. False: no room for the face, nothing done.
pub(crate) fn draw(ms: u32, layout: Layout, luma: &mut [u8], chroma: &mut [u8]) -> bool {
    /// To the corner farthest from the eye.
    const WHOLE: i32 = splash::FARTHEST;
    // parts of 256: of the way to the eye, fast and then slower; of the eye's own picture in the circle; of the lids' way
    let part = |from: u32, to: u32| (ms.saturating_sub(from) * 256 / (to - from)).min(256) as i32;
    let home = unsafe { *&raw const HOLD }.is_some_and(|h| h.home);
    let left = 256 - part(SHOW_MS, if home { SHUT_MS } else { CLOSED_MS });
    let radius = EYE_RADIUS + ((WHOLE - EYE_RADIUS) * left * left >> 16);
    let over = ((256 - left - 192) * 4).max(0);
    let eye = if home { 256 } else { 256 - splash::smooth(part(CLOSED_MS, SHUT_MS)) };
    let Some(px) = face(layout, eye) else { return false };
    let (lines, length, pitch, middle, _) = layout.shape();
    for n in (0..lines).step_by(2) {
        let up = n as i32 + 1 - middle.0;
        let half = if up.abs() >= radius { 0 } else { (radius * radius - up * up).isqrt() };
        let (from, to) = if over == 256 {
            (length, length)
        } else {
            (((middle.1 - half).max(0) & !1) as usize, ((middle.1 + half) as usize & !1).min(length))
        };
        let (first, second) = (&px[n * length..][..length], &px[(n + 1) * length..][..length]);
        let (y0, y1) = luma[n * pitch..][..2 * pitch].split_at_mut(pitch);
        let vu = &mut chroma[n / 2 * pitch..][..length];
        let mut put = |x: usize, over: i32| {
            let (a, b, c, d) = (TABLE[first[x] as usize], TABLE[first[x + 1] as usize], TABLE[second[x] as usize], TABLE[second[x + 1] as usize]);
            let sum = a + b + c + d;
            let new = [a as u8, b as u8, c as u8, d as u8, (sum >> 12) as u8, (sum >> 22) as u8];
            let blend = |p: &mut u8, new: u8| *p = if over == 256 { new } else { (*p as i32 + ((new as i32 - *p as i32) * over >> 8)) as u8 };
            for (row, new) in [&mut *y0, &mut *y1, &mut *vu].into_iter().zip(new.as_chunks::<2>().0) {
                blend(&mut row[x], new[0]);
                blend(&mut row[x + 1], new[1]);
            }
        };
        for x in (0..from).step_by(2).chain((to..length).step_by(2)) {
            put(x, 256);
        }
        if over > 0 {
            for x in (from..to).step_by(2) {
                put(x, over);
            }
        }
    }
    true
}

/// Closes a program's own picture as far as is to be [`shown`]: planes of 320 lines of 256 bytes, turned as the panel takes them, written anew each time.
pub fn draw_turned(luma: &mut [u8], chroma: &mut [u8]) {
    #[cfg(not(feature = "closing"))]
    let _ = (luma, chroma);
    #[cfg(feature = "closing")]
    if let Some(ms) = shown() {
        draw(ms, Layout::Turned, luma, chroma);
    } else {
        free();
    }
}
