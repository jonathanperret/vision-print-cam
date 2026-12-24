//! A test run from the computer (`tools/camtest.py`), over [`crate::usblink`]'s requests: **keys** pressed as if on the camera, and the
//! **picture** the program last sent to the screen. A program does nothing for either: [`crate::Keys`] gives the computer's presses
//! beside the real ones, and [`crate::Display`] notes where the picture it sends is. Without feature `usblink` all of this is empty.
//!
//! - A key pressed this way is let go by itself when its time is over (10 s at most for one request), and when the cable goes, so that a
//!   computer that falls silent leaves nothing held. [`crate::Keys::held`], `info` and `ladder` (so [`crate::multikeys`] too) see it.
//!   Code that reads the SDK's key driver itself, and the SDK's own C, do not.
//! - The picture is the program's own buffer, the one the screen was sent: nothing is copied and no memory taken until the computer
//!   asks; then 115 KB of heap until it has fetched them. Nothing here touches the panel.
#[cfg(feature = "usblink")]
pub(crate) use real::*;

#[cfg(not(feature = "usblink"))]
mod none {
    /// A buffer the screen may be shown from is about to be written.
    pub(crate) fn screen_writing() {}
    /// The screen has been sent 320 x 240 NV21 (V first), rows `pitch` apart.
    pub(crate) fn screen_linear(_luma: *const u8, _chroma: *const u8, _pitch: usize) {}
    /// The screen has been sent (or, part of it, holds) the panel's own order: 320 lines of 240, picture column x on line 319 - x.
    pub(crate) fn screen_turned(_luma: *const u8, _chroma: *const u8, _pitch: usize) {}
}
#[cfg(not(feature = "usblink"))]
pub(crate) use none::*;

#[cfg(feature = "usblink")]
mod real {
    use crate::keys::{Key, KeyEvent};
    use crate::sys;
    use alloc::vec::Vec;
    use core::cell::UnsafeCell;

    const W: usize = 320;
    const H: usize = 240;
    /// NV21 of the screen.
    pub(crate) const PICTURE_BYTES: usize = W * H * 3 / 2;
    const MOST_MS: u32 = 10_000;
    const QUEUE: usize = 32;

    struct State {
        /// Keys held for the computer, bit n = key n of `Key::ALL`, and the tick each is let go at.
        held: u8,
        until: [u32; 7],
        events: [KeyEvent; QUEUE],
        first: usize,
        count: usize,
        /// Luma, chroma, pitch and whether in the panel's order.
        screen: Option<(*const u8, *const u8, usize, bool)>,
        writing: bool,
        wanted: bool,
        picture: Vec<u8>,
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
        writing: false,
        wanted: false,
        picture: Vec::new(),
    }));
    fn state() -> &'static mut State {
        // SAFETY: see Shared.
        unsafe { &mut *STATE.0.get() }
    }
    fn ticks() -> u32 {
        unsafe { sys::apx_ticks() }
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
    pub(crate) fn press(keys: u8, ms: u32) {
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
    pub(crate) fn tick() {
        let s = state();
        if s.held == 0 {
            return;
        }
        let now = ticks();
        let mut due = if unsafe { sys::apx_usb_configured() == 0 } { 0x7f } else { 0 };
        for i in 0..7 {
            if now.wrapping_sub(s.until[i]) < 1 << 31 {
                due |= 1 << i;
            }
        }
        let_go(s, due);
    }
    pub(crate) fn held() -> u8 {
        tick();
        state().held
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
        sent(luma, chroma, pitch, false);
    }
    pub(crate) fn screen_turned(luma: *const u8, chroma: *const u8, pitch: usize) {
        sent(luma, chroma, pitch, true);
    }
    fn sent(luma: *const u8, chroma: *const u8, pitch: usize, turned: bool) {
        let s = state();
        (s.screen, s.writing) = (Some((luma, chroma, pitch, turned)), false);
        if s.wanted {
            copy(s);
        }
    }

    /// What [`ask_picture`] found.
    #[derive(Clone, Copy)]
    pub(crate) enum Asked {
        /// Being drawn: ask again.
        Later = 0,
        Ready = 1,
        /// The program has not sent a picture by a way that is watched.
        Nothing = 2,
        NoMemory = 3,
    }

    /// Takes a picture of the screen for [`picture`].
    pub(crate) fn ask_picture() -> Asked {
        let s = state();
        if s.screen.is_none() {
            return Asked::Nothing;
        }
        if s.picture.len() != PICTURE_BYTES {
            if s.picture.try_reserve_exact(PICTURE_BYTES).is_err() {
                return Asked::NoMemory;
            }
            s.picture.resize(PICTURE_BYTES, 0);
            s.wanted = true;
        }
        if s.wanted && !s.writing {
            copy(s);
        }
        if s.wanted { Asked::Later } else { Asked::Ready }
    }

    fn copy(s: &mut State) {
        s.wanted = false;
        let Some((luma, chroma, pitch, turned)) = s.screen else { return };
        if s.picture.len() != PICTURE_BYTES {
            return;
        }
        let (y_out, c_out) = s.picture.split_at_mut(W * H);
        // SAFETY: the planes noted by the display, static and of these sizes.
        unsafe {
            if turned {
                for (y, row) in y_out.as_chunks_mut::<W>().0.iter_mut().enumerate() {
                    for (x, out) in row.iter_mut().enumerate() {
                        *out = *luma.add((W - 1 - x) * pitch + y);
                    }
                }
                for (y, row) in c_out.as_chunks_mut::<W>().0.iter_mut().enumerate() {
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

    /// Bytes of the picture taken, from `at`; the memory is given back with the last of them.
    pub(crate) fn picture(at: usize, out: &mut [u8]) -> usize {
        let s = state();
        if s.wanted || at >= s.picture.len() {
            return 0;
        }
        let n = out.len().min(s.picture.len() - at);
        out[..n].copy_from_slice(&s.picture[at..at + n]);
        if at + n == s.picture.len() {
            s.picture = Vec::new();
        }
        n
    }
}
