//! What `../platform.h` declares, for a program written in C. A yes or no goes to C as an int.
#![no_std]

extern crate alloc;

use alloc::{
    alloc::{alloc_zeroed, dealloc},
    format,
    string::String,
};
use apx::hw::{
    audio::{self, speaker},
    console,
    global::Global,
    service,
};
use apx::{
    Board,
    card::{Card, CardError, File, Mode},
    ladder::{Calibration, KeySet},
    multikeys::{self, HeldKeys},
    volume,
};
use core::{
    alloc::Layout,
    ffi::{CStr, c_char},
    ptr::null_mut,
    slice,
};

static BOARD: Global<Option<Board>> = Global::new(None);
/// Made by the first question, calibrated when the card is mounted.
static KEYS: Global<Option<HeldKeys>> = Global::new(None);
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
extern "C" fn platform_faster() -> i32 {
    apx::cpu::faster() as i32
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
    platform_card_unmount();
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

/// # Safety
/// Both are places for a pointer.
#[unsafe(no_mangle)]
unsafe extern "C" fn platform_screen_planes_turned(from: usize, rows: usize, luma: *mut *mut u8, chroma: *mut *mut u8) -> usize {
    let Some((y, vu, pitch)) = board().display.planes_turned(from..from.saturating_add(rows)) else { return 0 };
    unsafe {
        *luma = y.as_mut_ptr();
        *chroma = vu.as_mut_ptr();
    }
    pitch
}

#[unsafe(no_mangle)]
extern "C" fn platform_screen_send_turned(from: usize, rows: usize) -> i32 {
    board().display.present_drawn_turned(from..from.saturating_add(rows)).into()
}

#[unsafe(no_mangle)]
extern "C" fn platform_screen_colours_turned(from: usize, rows: usize) -> *mut u8 {
    board().display.colours_turned(from..from.saturating_add(rows)).map_or(core::ptr::null_mut(), |c| c.as_mut_ptr())
}

/// # Safety
/// `palette`: 256 words, which stay where they are as long as the program runs.
#[unsafe(no_mangle)]
unsafe extern "C" fn platform_screen_send_colours_turned(from: usize, rows: usize, palette: *const [u32; 256]) -> i32 {
    board().display.present_colours_turned(from..from.saturating_add(rows), unsafe { &*palette }).into()
}

#[unsafe(no_mangle)]
extern "C" fn platform_keys() -> u32 {
    KEYS.with(|k| k.get_or_insert_with(|| HeldKeys::new(&Calibration::FIRST_CAMERA)).read()).0.into()
}
/// The bits of `PLATFORM_KEY_...` in platform.h.
const _: () = assert!(
    KeySet::UP.0 == 1 && KeySet::DOWN.0 == 2 && KeySet::BACK.0 == 4 && KeySet::M.0 == 8 && KeySet::SHUTTER.0 == 16 && KeySet::PRINT.0 == 32
        && KeySet::POWER.0 == 64
);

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

// ------------------------------------------------------------------ the card

/// The file before the card: it is closed first.
static FILE: Global<Option<File<'static>>> = Global::new(None);
static CARD: Global<Option<Card>> = Global::new(None);

/// PLATFORM_CARD_... of platform.h.
fn code(e: CardError) -> i32 {
    match e {
        CardError::NoCard => -1,
        CardError::NoFilesystem | CardError::Damaged => -2,
        CardError::NotFound => -3,
        CardError::Full => -4,
        CardError::Denied | CardError::WriteProtected => -5,
        CardError::Io => -6,
        _ => -7,
    }
}
fn told(r: Result<(), CardError>) -> i32 {
    r.map_or_else(code, |()| 0)
}

fn card() -> Result<&'static Card, CardError> {
    // SAFETY: a `Card` is only a token; platform_card_unmount, which takes it, drops the file first, the one thing that keeps the borrow.
    let card: *const Option<Card> = CARD.with(|c| c as *const _);
    unsafe { &*card }.as_ref().ok_or(CardError::Locked)
}
fn file<T>(f: impl FnOnce(&mut File<'static>) -> Result<T, CardError>) -> Result<T, CardError> {
    // SAFETY: as `board`. Not inside `with`: the card's driver serves the USB link while it waits.
    let file: *mut Option<File<'static>> = FILE.with(|f| f as *mut _);
    f(unsafe { &mut *file }.as_mut().ok_or(CardError::Locked)?)
}
fn close() {
    let file = FILE.with(|f| f.take());
    drop(file)
}
/// # Safety
/// `path` ends with a 0.
unsafe fn absolute(path: *const c_char) -> Result<String, CardError> {
    let path = unsafe { CStr::from_ptr(path) }.to_str().map_err(|_| CardError::BadPath)?;
    Ok(format!("/{}", path.trim_start_matches('/')))
}

#[unsafe(no_mangle)]
extern "C" fn platform_card_mount() -> i32 {
    if card().is_ok() {
        return 0;
    }
    told(Card::mount().map(|card| {
        let cal = multikeys::calibration_on(&card);
        KEYS.with(|k| k.get_or_insert_with(|| HeldKeys::new(&cal)).calibrate(&cal));
        if let Some(percent) = volume::on(&card) {
            speaker::set_volume(percent)
        }
        CARD.with(|c| *c = Some(card));
    }))
}

#[unsafe(no_mangle)]
extern "C" fn platform_card_unmount() -> i32 {
    close();
    let card = CARD.with(|c| c.take());
    card.map_or(0, |card| told(card.unmount()))
}

/// # Safety
/// `path` ends with a 0.
#[unsafe(no_mangle)]
unsafe extern "C" fn platform_file_open(path: *const c_char) -> i32 {
    close();
    told((|| {
        let file = card()?.open(&unsafe { absolute(path) }?)?;
        FILE.with(|f| *f = Some(file));
        Ok(())
    })())
}

#[unsafe(no_mangle)]
extern "C" fn platform_file_length() -> u32 {
    file(|f| Ok(u32::try_from(f.len()).unwrap_or(u32::MAX))).unwrap_or(0)
}

#[unsafe(no_mangle)]
extern "C" fn platform_file_seek(position: u32) -> i32 {
    told(file(|f| f.seek(position.into())))
}

/// # Safety
/// `to` has room for `length` bytes.
#[unsafe(no_mangle)]
unsafe extern "C" fn platform_file_read(to: *mut u8, length: usize) -> i32 {
    if length == 0 {
        return 0;
    }
    file(|f| f.read(unsafe { slice::from_raw_parts_mut(to, length) })).map_or_else(code, |n| n as i32)
}

#[unsafe(no_mangle)]
extern "C" fn platform_file_close() {
    close()
}

/// # Safety
/// `path` ends with a 0; `data` has `length` bytes.
#[unsafe(no_mangle)]
unsafe extern "C" fn platform_file_replace(path: *const c_char, data: *const u8, length: usize) -> i32 {
    told((|| {
        let (card, path) = (card()?, unsafe { absolute(path) }?);
        let new = format!("{path}.new");
        let data = if length == 0 { &[] } else { unsafe { slice::from_raw_parts(data, length) } };
        let written = card.open_with(&new, Mode::Replace).and_then(|mut f| f.write(data).and_then(|()| f.close()));
        if let Err(e) = written {
            let _ = card.remove(&new);
            return Err(e);
        }
        match card.remove(&path) {
            Ok(()) | Err(CardError::NotFound) => {}
            Err(e) => {
                let _ = card.remove(&new);
                return Err(e);
            }
        }
        card.rename(&new, &path)?;
        card.sync()
    })())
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
