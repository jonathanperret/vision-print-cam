//! What `../platform.h` declares, for a program written in C. A yes or no goes to C as an int.
#![no_std]

extern crate alloc;

use alloc::alloc::{alloc_zeroed, dealloc};
use apx::hw::{
    audio::{self, speaker},
    console,
    global::Global,
    service,
};
use apx::{Board, multikeys};
use core::{alloc::Layout, ptr::null_mut, slice};

static BOARD: Global<Option<Board>> = Global::new(None);
static ON_SERVICE: Global<Option<extern "C" fn()>> = Global::new(None);

fn board() -> &'static mut Board {
    // SAFETY: one core, no interrupts, and the program's calls do not nest: what the library calls back (`platform_on_service`) is not to use the
    // screen. `Global` hands out the same pointer.
    let board: *mut Option<Board> = BOARD.with(|b| b as *mut _);
    match unsafe { &mut *board } {
        Some(board) => board,
        None => panic!("platform_start has not been called"),
    }
}

#[unsafe(no_mangle)]
extern "C" fn platform_start() {
    let board = Board::init();
    BOARD.with(|b| *b = Some(board));
}

#[unsafe(no_mangle)]
extern "C" fn platform_service() {
    apx::service()
}

#[unsafe(no_mangle)]
extern "C" fn platform_on_service(f: extern "C" fn()) {
    ON_SERVICE.set(Some(f));
    service::on_main(|| {
        if let Some(f) = ON_SERVICE.get() {
            f()
        }
    });
}

#[unsafe(no_mangle)]
extern "C" fn platform_exit() -> ! {
    apx::exit()
}

#[unsafe(no_mangle)]
extern "C" fn platform_build_id() -> *const u8 {
    const LENGTH: usize = apx::BUILD_ID.len();
    static ID: [u8; LENGTH + 1] = {
        let (mut id, mut n) = ([0; LENGTH + 1], 0);
        while n < LENGTH {
            id[n] = apx::BUILD_ID.as_bytes()[n];
            n += 1;
        }
        id
    };
    ID.as_ptr()
}

#[unsafe(no_mangle)]
extern "C" fn platform_ticks() -> u32 {
    apx::time::ticks()
}

/// # Safety
/// `text` has `length` bytes.
#[unsafe(no_mangle)]
unsafe extern "C" fn platform_log(text: *const u8, length: usize) {
    if length > 0 {
        console::write(unsafe { slice::from_raw_parts(text, length) })
    }
}

/// # Safety
/// Both are places for a pointer.
#[unsafe(no_mangle)]
unsafe extern "C" fn platform_screen_planes(luma: *mut *mut u8, chroma: *mut *mut u8) -> i32 {
    let Some((y, vu)) = board().display.planes() else { return 0 };
    unsafe {
        *luma = y.as_mut_ptr();
        *chroma = vu.as_mut_ptr();
    }
    1
}

#[unsafe(no_mangle)]
extern "C" fn platform_screen_send() -> i32 {
    board().display.present_drawn().into()
}

#[unsafe(no_mangle)]
extern "C" fn platform_ladder() -> i32 {
    multikeys::reading().map_or(-1, i32::from)
}

#[unsafe(no_mangle)]
extern "C" fn platform_speaker_start() -> i32 {
    audio::start().is_ok().into()
}

#[unsafe(no_mangle)]
extern "C" fn platform_speaker_volume(percent: u32) {
    speaker::set_volume(percent)
}

#[unsafe(no_mangle)]
extern "C" fn platform_speaker_playing() -> i32 {
    speaker::playing().into()
}

/// # Safety
/// The samples stay in place until they have been played.
#[unsafe(no_mangle)]
unsafe extern "C" fn platform_speaker_play(samples: *const i16, count: usize, rate: u32) -> i32 {
    unsafe { speaker::play(core::ptr::slice_from_raw_parts(samples, count), rate) }.is_ok().into()
}

#[unsafe(no_mangle)]
extern "C" fn platform_speaker_ready() -> i32 {
    speaker::ready().into()
}

/// # Safety
/// As [`platform_speaker_play`].
#[unsafe(no_mangle)]
unsafe extern "C" fn platform_speaker_queue(samples: *const i16, count: usize) -> i32 {
    unsafe { speaker::queue(core::ptr::slice_from_raw_parts(samples, count)) }.is_ok().into()
}

// ------------------------------------------------------------------ the C library's heap: ours, each block with its size before it

const HEAD: usize = 8;

fn block(size: usize) -> Option<Layout> {
    Layout::from_size_align(size.checked_add(HEAD)?, HEAD).ok()
}

/// Cleared, as `calloc` wants it.
#[unsafe(no_mangle)]
extern "C" fn malloc(size: usize) -> *mut u8 {
    let Some(layout) = block(size) else { return null_mut() };
    // SAFETY: the size is not 0; the head has room for it, aligned.
    unsafe {
        let start = alloc_zeroed(layout);
        if start.is_null() {
            return start;
        }
        start.cast::<usize>().write(size);
        start.add(HEAD)
    }
}

#[unsafe(no_mangle)]
extern "C" fn calloc(count: usize, size: usize) -> *mut u8 {
    count.checked_mul(size).map_or(null_mut(), malloc)
}

/// # Safety
/// `at` is null or came from [`malloc`] or [`calloc`], and is not used any more.
#[unsafe(no_mangle)]
unsafe extern "C" fn free(at: *mut u8) {
    if at.is_null() {
        return;
    }
    unsafe {
        let start = at.sub(HEAD);
        if let Some(layout) = block(start.cast::<usize>().read()) {
            dealloc(start, layout)
        }
    }
}
