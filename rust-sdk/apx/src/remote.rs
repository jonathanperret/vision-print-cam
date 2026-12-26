//! A test run from the computer (`tools/camtest.py`), over the debug link's requests ([`jt5295::usb::debug::on_other`]): **keys** pressed as if on
//! the camera, and the **picture** the program last sent to the screen. A program does nothing for either: [`crate::Keys`] gives the computer's
//! presses beside the real ones, and [`crate::Display`] notes where the picture it sends is.
//!
//! - A key pressed this way is let go by itself when its time is over (10 s at most for one request), and when the cable goes, so that a
//!   computer that falls silent leaves nothing held. [`crate::Keys::held`], `info` and `ladder` (so [`crate::multikeys::HeldKeys`] too) see it.
//!   Code that reads the keys' driver itself does not, nor does [`crate::multikeys::Reader`].
//! - The picture is the program's own buffer, the one the screen was sent: nothing is copied and no memory taken until the computer
//!   asks; then 115 KB of heap (78 KB if it is of colour numbers) until it has fetched them. Nothing here touches the panel.
//! - The requests: KEYS (32; address = keys, bit n = key n of `Key::ALL`; length = for how many ms, 0 lets go), SHOT (33; takes a picture of the
//!   screen: answers 0 ask again, 1 ready, 2 none, 3 no memory) and PIXELS (34; address = from which byte of its NV21).
use crate::keys::{Key, KeyEvent};
use crate::ladder::{Calibration, KeySet};
use jt5295::time::ticks;
use jt5295::{service, usb};
use alloc::vec::Vec;
use core::cell::UnsafeCell;

const W: usize = 320;
const H: usize = 240;
/// NV21 of the screen.
const PICTURE_BYTES: usize = W * H * 3 / 2;
/// A picture of colour numbers takes less: the 320 x 240 numbers, Y, U and V of each of the 256, and the first and last row that were sent.
const NUMBERS_BYTES: usize = W * H + 256 * 3 + 2;
const MOST_MS: u32 = 10_000;
const QUEUE: usize = 32;

struct State {
    /// Keys held for the computer, bit n = key n of `Key::ALL`, and the tick each is let go at.
    held: u8,
    until: [u32; 7],
    events: [KeyEvent; QUEUE],
    first: usize,
    count: usize,
    /// Luma, chroma, pitch, whether in the panel's order, and from which row to which (the others are black).
    screen: Option<(*const u8, *const u8, usize, bool, (usize, usize))>,
    /// Then it is colour numbers, in the panel's order, and there is no chroma.
    palette: Option<&'static [u32; 256]>,
    writing: bool,
    wanted: bool,
    /// NV21, or what [`NUMBERS_BYTES`] says: its length tells which.
    picture: Vec<u8>,
    /// What the program takes the keys to read.
    calibration: Calibration,
}
struct Shared(UnsafeCell<State>);
// SAFETY: one core, no interrupts; no reference is held across a call that serves the board.
unsafe impl Sync for Shared {}
static STATE: Shared = Shared(UnsafeCell::new(State {
    held: 0,
    until: [0; 7],
    events: [KeyEvent { key: Key::Up, pressed: false, ticks: 0 }; QUEUE],
    first: 0,
    count: 0,
    screen: None,
    palette: None,
    writing: false,
    wanted: false,
    picture: Vec::new(),
    calibration: Calibration::FIRST_CAMERA,
}));
fn state() -> &'static mut State {
    // SAFETY: see Shared.
    unsafe { &mut *STATE.0.get() }
}

/// Called once, by `Board::init`.
pub(crate) fn start() {
    usb::debug::on_other(answer);
    service::on_main(tick);
}
fn answer(operation: u8, address: u32, length: u32, body: &mut [u8]) -> Option<usize> {
    match operation {
        32 => {
            press(address as u8 & 0x7f, length);
            Some(0)
        }
        33 => {
            body[0] = ask_picture() as u8;
            Some(1)
        }
        34 => Some(picture(address as usize, &mut body[..length as usize])),
        35 => {
            body[..2].copy_from_slice(&crate::usblink::answer(address));
            Some(2)
        }
        _ => None,
    }
}

fn event(s: &mut State, key: Key, pressed: bool) {
    if s.count < QUEUE {
        s.events[(s.first + s.count) % QUEUE] = KeyEvent { key, pressed, ticks: ticks() };
        s.count += 1;
    }
}
fn let_go(s: &mut State, keys: u8) {
    for (i, key) in Key::ALL.into_iter().enumerate() {
        if s.held & keys & 1 << i != 0 {
            s.held &= !(1 << i);
            event(s, key, false);
        }
    }
}

/// Holds `keys` for `ms` from now; 0 lets them go. A key already held is held on, without a new press.
fn press(keys: u8, ms: u32) {
    tick();
    let s = state();
    if ms == 0 {
        return let_go(s, keys);
    }
    let until = ticks().wrapping_add(ms.min(MOST_MS) * 32768 / 1000);
    for (i, key) in Key::ALL.into_iter().enumerate() {
        if keys & 1 << i != 0 {
            s.until[i] = until;
            if s.held & 1 << i == 0 {
                s.held |= 1 << i;
                event(s, key, true);
            }
        }
    }
}

/// Lets go what is due. `apx::service` and the keys call it.
fn tick() {
    let s = state();
    if s.held == 0 {
        return;
    }
    let now = ticks();
    let mut due = if usb::connected() { 0 } else { 0x7f };
    for i in 0..7 {
        if now.wrapping_sub(s.until[i]) < 1 << 31 {
            due |= 1 << i;
        }
    }
    let_go(s, due);
}
pub(crate) fn held() -> KeySet {
    tick();
    KeySet(state().held)
}
/// The ladder's value as these keys would pull it, unless a real key is down.
pub(crate) fn ladder(value: u16) -> u16 {
    let keys = held();
    if keys.0 == 0 || value < 990 { value } else { (state().calibration.value16(keys) + 8) / 16 }
}
#[cfg(feature = "card")]
pub(crate) fn calibrate(cal: &Calibration) {
    state().calibration = *cal;
}
pub(crate) fn next_event() -> Option<KeyEvent> {
    tick();
    let s = state();
    if s.count == 0 {
        return None;
    }
    let e = s.events[s.first];
    (s.first, s.count) = ((s.first + 1) % QUEUE, s.count - 1);
    Some(e)
}

pub(crate) fn screen_writing() {
    state().writing = true;
}
pub(crate) fn screen_linear(luma: *const u8, chroma: *const u8, pitch: usize) {
    sent(luma, chroma, pitch, false, (0, H));
}
pub(crate) fn screen_turned(luma: *const u8, chroma: *const u8, pitch: usize) {
    sent(luma, chroma, pitch, true, (0, H));
}
pub(crate) fn screen_turned_rows(luma: *const u8, chroma: *const u8, pitch: usize, rows: (usize, usize)) {
    sent(luma, chroma, pitch, true, rows);
}
pub(crate) fn screen_colours(data: *const u8, palette: &'static [u32; 256], rows: (usize, usize)) {
    show((data, data, rows.1 - rows.0, true, rows), Some(palette));
}
fn sent(luma: *const u8, chroma: *const u8, pitch: usize, turned: bool, rows: (usize, usize)) {
    show((luma, chroma, pitch, turned, rows), None);
}
fn show(screen: (*const u8, *const u8, usize, bool, (usize, usize)), palette: Option<&'static [u32; 256]>) {
    let s = state();
    s.palette = palette;
    (s.screen, s.writing) = (Some(screen), false);
    if s.wanted {
        copy(s);
    }
}

/// What [`ask_picture`] found.
#[derive(Clone, Copy)]
enum Asked {
    /// Being drawn: ask again.
    Later = 0,
    Ready = 1,
    /// The program has not sent a picture by a way that is watched.
    Nothing = 2,
    NoMemory = 3,
}

/// Takes a picture of the screen for [`picture`].
fn ask_picture() -> Asked {
    let s = state();
    if s.screen.is_none() {
        return Asked::Nothing;
    }
    let bytes = bytes(s);
    if s.picture.len() != bytes {
        s.picture = Vec::new();
        if s.picture.try_reserve_exact(bytes).is_err() {
            return Asked::NoMemory;
        }
        s.picture.resize(bytes, 0);
        s.wanted = true;
    }
    if s.wanted && !s.writing {
        copy(s);
    }
    if s.wanted { Asked::Later } else { Asked::Ready }
}

/// What a picture of the screen as it is now takes.
fn bytes(s: &State) -> usize {
    if s.palette.is_some() { NUMBERS_BYTES } else { PICTURE_BYTES }
}

fn copy(s: &mut State) {
    let Some((luma, chroma, pitch, turned, (from, to))) = s.screen else { return };
    if s.picture.len() != bytes(s) {
        return; // a picture of the other kind came: ask_picture makes room for it
    }
    s.wanted = false;
    if let Some(palette) = s.palette {
        let (numbers, tail) = s.picture.split_at_mut(W * H);
        for (y, row) in numbers.as_chunks_mut::<W>().0[from..to].iter_mut().enumerate() {
            for (x, out) in row.iter_mut().enumerate() {
                // SAFETY: the picture noted by the display, static and of this size.
                *out = unsafe { *luma.add((W - 1 - x) * pitch + y) };
            }
        }
        for (out, c) in tail.as_chunks_mut::<3>().0.iter_mut().zip(palette) {
            let (r, g, b) = ((c >> 11 & 31) * 255 / 31, (c >> 5 & 63) * 255 / 63, (c & 31) * 255 / 31);
            *out = crate::display::Rgb::new(r as u8, g as u8, b as u8).yuv().into();
        }
        tail[256 * 3..].copy_from_slice(&[from as u8, to as u8]);
        return;
    }
    let (y_out, c_out) = s.picture.split_at_mut(W * H);
    // SAFETY: the planes noted by the display, static and of these sizes.
    unsafe {
        if turned {
            y_out.fill(0);
            c_out.fill(128);
            for (y, row) in y_out.as_chunks_mut::<W>().0[from..to].iter_mut().enumerate() {
                for (x, out) in row.iter_mut().enumerate() {
                    *out = *luma.add((W - 1 - x) * pitch + y);
                }
            }
            for (y, row) in c_out.as_chunks_mut::<W>().0[from / 2..to / 2].iter_mut().enumerate() {
                for (x, out) in row.as_chunks_mut::<2>().0.iter_mut().enumerate() {
                    let at = chroma.add((W / 2 - 1 - x) * pitch + 2 * y);
                    *out = [*at, *at.add(1)];
                }
            }
        } else {
            for (y, row) in y_out.as_chunks_mut::<W>().0.iter_mut().enumerate() {
                core::ptr::copy_nonoverlapping(luma.add(y * pitch), row.as_mut_ptr(), W);
            }
            for (y, row) in c_out.as_chunks_mut::<W>().0.iter_mut().enumerate() {
                core::ptr::copy_nonoverlapping(chroma.add(y * pitch), row.as_mut_ptr(), W);
            }
        }
    }
}

/// Byte `at` of the NV21 of a picture of colour numbers ([`NUMBERS_BYTES`]).
fn nv21(picture: &[u8], at: usize) -> u8 {
    let (numbers, tail) = picture.split_at(W * H);
    // A byte of chroma is that of the first pixel of its 2 x 2: V in the even columns, U in the odd ones.
    let (y, x, part) = if at < W * H { (at / W, at % W, 0) } else { ((at - W * H) / W * 2, at % W & !1, 2 - (at & 1)) };
    if (tail[256 * 3] as usize..tail[256 * 3 + 1] as usize).contains(&y) {
        tail[numbers[y * W + x] as usize * 3 + part]
    } else {
        [0, 128, 128][part]
    }
}

/// Bytes of the picture taken, from `at`; the memory is given back with the last of them.
fn picture(at: usize, out: &mut [u8]) -> usize {
    let s = state();
    if s.wanted || s.picture.is_empty() || at >= PICTURE_BYTES {
        return 0;
    }
    let n = out.len().min(PICTURE_BYTES - at);
    if s.picture.len() == PICTURE_BYTES {
        out[..n].copy_from_slice(&s.picture[at..at + n]);
    } else {
        for (i, o) in out[..n].iter_mut().enumerate() {
            *o = nv21(&s.picture, at + i);
        }
    }
    if at + n == PICTURE_BYTES {
        s.picture = Vec::new();
    }
    n
}
