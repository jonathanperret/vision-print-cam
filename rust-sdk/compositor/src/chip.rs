//! The registers, written here and not through the driver, which knows one setting only. Places in the stock firmware: `re/compositor.md`.
use apx::{
    hw::{cache, lcd, service, time},
    println, spr,
};
use core::arch::asm;

/// Filter words of the stock firmware, 0x0206ad54.
const COEFFICIENTS: [[u32; 8]; 5] = [
    [0x4000_0000, 0, 0x4000_0000, 0, 0x4000_0000, 0, 0x4000_0000, 0],
    [0x4000_0000, 0, 0x4000_0000, 0, 0x4000_0000, 0, 0x4000_0000, 0],
    [0x4000, 0xff08_3efb, 0xfc12_3af8, 0xfa1e_31f7, 0xf827_29f8, 0xf731_1efa, 0xf83a_12fc, 0xfb3e_08ff],
    [0x4000_0000, 0, 0x4000_0000, 0, 0x4000_0000, 0, 0x4000_0000, 0],
    [0x4000_0000, 0, 0x4000_0000, 0, 0x4000_0000, 0, 0x4000_0000, 0],
];

#[derive(Clone, Copy)]
pub struct Overlay {
    pub size: (u32, u32),
    pub place: (i32, i32),
    pub data: u32,
    pub length: u32,
}
/// One transfer: a window of the screen and what the compositor makes of its sources.
#[derive(Clone, Copy)]
pub struct Job {
    pub madctl: u8,
    /// x, y, width, height on the screen.
    pub window: (u32, u32, u32, u32),
    pub luma: u32,
    pub chroma: u32,
    pub pitch: u32,
    /// 0xc820, 0xc928, 0xc92c.
    pub picture: (u32, u32),
    pub before: (u32, u32),
    pub after: (u32, u32),
    /// 0xc818.
    pub parts: u32,
    pub overlays: [Option<Overlay>; 2],
    /// 0xc85c.
    pub options: u32,
    /// 0xc920 and 0xc924, if not source / target.
    pub ratio: Option<(u32, u32)>,
    /// Any other register, last.
    pub extra: Option<(u32, u32)>,
}
pub const PLAIN: u32 = 0x52081;

fn settle() {
    for _ in 0..200 {
        unsafe { asm!("l.nop", options(nomem, nostack)) };
    }
}
fn command(code: u8, data: &[u8]) -> bool {
    let byte = |value: u8, is_data: bool| {
        if is_data { spr::set(0x8010, 4) } else { spr::clear(0x8010, 4) }
        settle();
        spr::write(0xa858, value as u32);
        time::wait_while(164, || spr::read(0xa804) & 0x8000_0000 == 0)
    };
    byte(code, false) && data.iter().all(|&d| byte(d, true))
}
fn size(s: (u32, u32)) -> u32 {
    (s.1 - 1) << 16 | (s.0 - 1)
}

/// Starts a job, engines idle.
pub fn start(j: &Job) -> bool {
    let (x, y, w, h) = j.window;
    let range = |from: u32, n: u32| [(from >> 8) as u8, from as u8, ((from + n - 1) >> 8) as u8, (from + n - 1) as u8];
    if !(command(0x36, &[j.madctl]) && command(0x2a, &range(x, w)) && command(0x2b, &range(y, h)) && command(0x2c, &[])) {
        return false;
    }
    spr::set(0x8010, 4);
    settle();
    let out = size((w, h));
    let ratio = j.ratio.unwrap_or(((j.before.0 << 16) / j.after.0, (j.before.1 << 16) / j.after.1));
    for (r, v) in [
        (0xa800, 0), (0xc800, 0), (0xa804, 0x0080_9f00), (0xc80c, 0), (0xc810, out), (0xc820, size(j.picture)), (0xc824, 0),
        (0xc828, j.luma), (0xc830, j.chroma), (0xc82c, j.pitch / 4), (0xc834, j.pitch / 4),
        (0xc920, ratio.0), (0xc924, ratio.1), (0xc928, size(j.before)), (0xc92c, size(j.after)),
        (0xc85c, j.options),
    ] {
        spr::write(r, v);
    }
    for (o, base) in j.overlays.iter().zip([0xc83c, 0xc84c]) {
        let v = o.map_or([0; 4], |o| {
            let place = ((o.place.1 as u32) << 16) | (o.place.0 as u32 & 0xffff);
            [size(o.size), place, o.data, (o.length + 7 & !7) - 1]
        });
        for (i, v) in v.into_iter().enumerate() {
            spr::write(base + 4 * i as u32, v);
        }
    }
    if let Some((r, v)) = j.extra {
        spr::write(r, v);
    }
    for (r, v) in [
        (0xc818, j.parts), (0xa840, w), (0xa844, h), (0xa848, w - 1), (0xa84c, h - 1), (0xa854, w * h * 2 - 1), (0xa85c, 0x0210_0008), (0xa868, 0), (0xa86c, 0),
        (0xa800, 0x11), (0xc800, 3), (0xa800, 0x13),
    ] {
        spr::write(r, v);
    }
    true
}
pub fn done() -> bool {
    spr::read(0xa804) & 0x8000_0008 == 0x8000_0008 && spr::read(0xc80c) & 1 != 0
}
pub fn finish(j: &Job) {
    for (r, v) in [(0xc800, 0), (0xc818, 0), (0xc828, 0), (0xc830, 0), (0xc80c, 0), (0xa804, 0x0080_0800), (0xc85c, 0)] {
        spr::write(r, v);
    }
    // what a job's `extra` may have changed, as the driver sets it
    match j.extra {
        Some((0xc804, _)) => spr::write(0xc804, 15),
        Some((0xc808, _)) => spr::write(0xc808, 0),
        Some((0xc81c, _)) => spr::write(0xc81c, 0x707),
        Some((0x887c, _)) => spr::write(0x887c, 10 << 2),
        Some((0xc860, _)) => spr::write(0xc860, 0),
        _ => {}
    }
}
/// The screen started afresh, after a transfer that did not end.
pub fn restart() {
    lcd::stay_lit(); // the light stays on and the panel as it is: its next commands end what it was receiving
    lcd::stop();
    lcd::already_up();
    lcd::start();
}
/// A job from start to end: its ticks (1/32768 s), or none if it did not end within 100 ms. Logged either way.
pub fn run(name: &str, j: &Job) -> Option<u32> {
    if !start(j) {
        println!("{name}: the controller takes no command");
        restart();
        return None;
    }
    let from = time::ticks();
    let ended = time::wait_while(3277, || {
        service::poll();
        !done()
    });
    let took = time::ticks().wrapping_sub(from);
    let (a, c, k) = (spr::read(0xa804), spr::read(0xc80c), spr::read(0xc800));
    finish(j);
    if ended {
        println!("{name}: {took} ticks a804={a:08x} c80c={c:x}");
        Some(took)
    } else {
        println!("{name}: NOT DONE a804={a:08x} c80c={c:x} c800={k:x}");
        restart();
        None
    }
}

/// The filter of the scaler: the stock one, or each pixel from its nearest only.
pub fn filter(stock: bool) {
    for (i, &v) in COEFFICIENTS.as_flattened().iter().enumerate() {
        let v = if stock || !(16..24).contains(&i) { v } else { 0x4000 };
        spr::write(0xc880 + 4 * i as u32, v);
    }
}
/// The palettes at 0x50000 (overlay 0) and 0x50400 (overlay 1, by its place only: the stock firmware's own address for it, 0x507de, is odd).
pub fn palette(which: u32, words: &[u32; 256]) {
    for (i, &w) in words.iter().enumerate() {
        // SAFETY: the palette memory, written by words as the stock firmware's copy does.
        unsafe { ((0x50000 + 0x400 * which + 4 * i as u32) as *mut u32).write_volatile(w) };
    }
}

// ------------------------------------------------------------------ the rotation engine

pub struct Turn {
    /// One plane of bytes, as an overlay, and no colour plane.
    pub bytes_only: bool,
    pub w: u32,
    pub h: u32,
    pub from: (u32, u32, u32),
    pub to: (u32, u32, u32),
}
pub fn turn_open() {
    spr::clear(0x8844, 1 << 2);
    spr::clear(0x8880, 8);
    settle();
    spr::set(0x8880, 8);
}
/// The stock firmware's 0x0202dc78.
pub fn turn_start(t: &Turn) {
    spr::write(0x898c, 1 | (t.bytes_only as u32) << 1);
    spr::write(0x89a8, 1);
    spr::write(0x89a0, size((t.w, t.h)));
    spr::write(0x8990, t.from.0);
    spr::write(0x8994, t.from.1);
    spr::write(0x8998, t.to.0);
    spr::write(0x899c, t.to.1);
    spr::write(0x89a4, (t.to.2 / 4) << 16 | t.from.2 / 4);
    spr::set(0x898c, 1 << 31);
}
pub fn turn_done() -> bool {
    spr::read(0x89a8) & 1 != 0
}
pub fn turn_wait() -> bool {
    let ok = time::wait_while(3277, || {
        service::poll();
        !turn_done()
    });
    spr::write(0x89a8, 1);
    ok
}

// ------------------------------------------------------------------ the run-length encoder at 0xd000

/// The stock firmware's 0x0202df14: `from` is made into something at `to`. Its bytes, or none if it did not end.
pub fn pack(from: &[u8], to: &mut [u8], option: bool, backwards: bool) -> Option<u32> {
    cache::clean_slice(from);
    cache::flush(to.as_ptr() as u32, to.len());
    spr::clear(0x8844, 1 << 1);
    spr::clear(0x8880, 0x10);
    settle();
    spr::set(0x8880, 0x10);
    let first = from.as_ptr() as u32 + if backwards { from.len() as u32 - 4 } else { 0 };
    let control = 1 | if option { 0x3000 } else { 0 } | (backwards as u32) << 4;
    for (r, v) in [
        (0xd018, control), (0xd000, first), (0xd004, from.len() as u32 / 4), (0xd008, to.as_ptr() as u32), (0xd010, to.len() as u32 / 4), (0xd014, 3),
    ] {
        spr::write(r, v);
    }
    let start = time::ticks();
    spr::set(0xd018, 2);
    let ok = time::wait_while(3277, || {
        service::poll();
        spr::read(0xd014) & 3 == 0
    }) && time::wait_while(3277, || spr::read(0xd018) & 2 != 0);
    let (state, n) = (spr::read(0xd014), spr::read(0xd00c) * 4);
    spr::write(0xd014, state);
    cache::invalidate(to.as_ptr() as u32, to.len());
    println!(
        "pack option {} backwards {}: {} -> {n} bytes, {} ticks, state {state:x}{}",
        option as u32,
        backwards as u32,
        from.len(),
        time::ticks().wrapping_sub(start),
        if ok { "" } else { " NOT DONE" }
    );
    ok.then_some(n)
}
