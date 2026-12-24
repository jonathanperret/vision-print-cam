//! hello-rust: a `no_std`/`no_main` Rust program for the Vision Print Camera 211646 (AppoTech JT5295).
//!
//! Linked with the C SDK's start-up code (`startup.S` calls `main`) and linker script. Everything that touches the hardware
//! goes through the C SDK over FFI (`apx.rs`). What it does: UART console, screen (colour bars, text, a computed pattern and
//! shapes drawn by the embedded-graphics crate, through the same NV21 path as the DOOM port), `alloc` over picolibc's malloc, and a panic handler that reports on the
//! UART. SHUTTER triggers a deliberate panic; POWER held three seconds ends the program: back to the card launcher if it started it, or off. Nothing here touches the flash, the card, the sensors or the printer.
#![no_std]
#![no_main]

extern crate alloc;

mod apx;
#[path = "../../apx/src/exit.rs"]
mod exit;
mod font;

use alloc::{format, string::String, vec::Vec};
use core::alloc::{GlobalAlloc, Layout};
use core::fmt::{self, Write};
use core::sync::atomic::{AtomicU32, Ordering};

// ---------------------------------------------------------------- console: picolibc's stdout (USB log ring + UART mirror)
unsafe extern "C" {
    fn putchar(c: i32) -> i32;
}
struct Console;
impl Write for Console {
    fn write_str(&mut self, s: &str) -> fmt::Result {
        for b in s.bytes() {
            unsafe { putchar(b as i32) };
        }
        Ok(())
    }
}
fn flush_uart() {
    let mut info = apx::UartInfo::default();
    for _ in 0..200_000 {
        unsafe {
            apx::apx_uart_get_info(&mut info);
            if info.tx_queued == 0 {
                break;
            }
            apx::apx_uart_poll();
            apx::apx_maintenance();
        }
    }
}
macro_rules! say {
    ($($arg:tt)*) => {{ let _ = writeln!(Console, $($arg)*); flush_uart(); }};
}

// ---------------------------------------------------------------- heap: picolibc malloc (the SDK's sbrk, 12 KiB by default)
struct CHeap;
unsafe impl GlobalAlloc for CHeap {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        // picolibc's malloc aligns to 8 here; nothing in this program asks for more.
        if layout.align() > 8 {
            return core::ptr::null_mut();
        }
        unsafe { apx::malloc(layout.size()) as *mut u8 }
    }
    unsafe fn dealloc(&self, ptr: *mut u8, _layout: Layout) {
        unsafe { apx::free(ptr as *mut _) }
    }
}
#[global_allocator]
static HEAP: CHeap = CHeap;

// ---------------------------------------------------------------- panic: report on the UART, keep the debug link served
static PANICS: AtomicU32 = AtomicU32::new(0);
#[panic_handler]
fn panic(info: &core::panic::PanicInfo) -> ! {
    if PANICS.load(Ordering::Relaxed) == 0 {
        PANICS.store(1, Ordering::Relaxed);
        say!("RUST PANIC: {}", info);
        unsafe {
            if apx::apx_display_status() == apx::DISPLAY_READY {
                apx::apx_display_fill(0, 0, 320, 24, 0xf800);
            }
        }
    }
    loop {
        poll();
    }
}

fn poll() {
    unsafe {
        apx::apx_debug_poll();
        apx::apx_buttons_poll();
        apx::apx_display_poll();
        apx::apx_maintenance();
    }
}

// ---------------------------------------------------------------- screen: two NV21 planes, as sensorid/main.c
const W: usize = 320;
const H: usize = 240;
#[repr(C, align(32))]
struct Plane<const N: usize>([u8; N]);
#[unsafe(link_section = ".screen_buffer.y")]
static mut PLANE_Y: Plane<{ W * H }> = Plane([0; W * H]);
#[unsafe(link_section = ".screen_buffer.vu")]
static mut PLANE_VU: Plane<{ W * H / 2 }> = Plane([0; W * H / 2]);

struct Screen {
    y: &'static mut [u8; W * H],
    vu: &'static mut [u8; W * H / 2],
}
/// Full-range BT.601, as the SDK's NV21 path expects.
fn yuv(r: u8, g: u8, b: u8) -> (u8, u8, u8) {
    let (r, g, b) = (r as i32, g as i32, b as i32);
    let y = (77 * r + 150 * g + 29 * b) >> 8;
    let u = ((-43 * r - 85 * g + 128 * b) >> 8) + 128;
    let v = ((128 * r - 107 * g - 21 * b) >> 8) + 128;
    (y.clamp(0, 255) as u8, u.clamp(0, 255) as u8, v.clamp(0, 255) as u8)
}
impl Screen {
    fn pixel(&mut self, x: usize, y: usize, rgb: (u8, u8, u8)) {
        if x >= W || y >= H {
            return;
        }
        let (l, u, v) = yuv(rgb.0, rgb.1, rgb.2);
        self.y[y * W + x] = l;
        let c = (y / 2) * W + (x & !1);
        self.vu[c] = v;
        self.vu[c + 1] = u;
    }
    fn rect(&mut self, x0: usize, y0: usize, w: usize, h: usize, rgb: (u8, u8, u8)) {
        for y in y0..y0 + h {
            for x in x0..x0 + w {
                self.pixel(x, y, rgb);
            }
        }
    }
    /// 5x7 font drawn at twice its size: 12 x 16 pixels per character.
    fn text(&mut self, x0: usize, y0: usize, s: &str, rgb: (u8, u8, u8)) {
        for (i, ch) in s.bytes().enumerate() {
            let c = ch.to_ascii_uppercase();
            let c = if (0x20..=0x5a).contains(&c) { c } else { b'?' };
            let glyph = &font::FONT[(c - 0x20) as usize];
            for (gx, column) in glyph.iter().enumerate() {
                for gy in 0..7 {
                    if column & (1 << gy) != 0 {
                        self.rect(x0 + i * 12 + gx * 2, y0 + gy * 2, 2, 2, rgb);
                    }
                }
            }
        }
    }
    fn show(&mut self) -> bool {
        unsafe {
            let end = apx::apx_ticks().wrapping_add(16384);
            while apx::apx_display_status() == apx::DISPLAY_BUSY && (apx::apx_ticks().wrapping_sub(end) as i32) < 0 {
                poll();
            }
            if apx::apx_display_status() != apx::DISPLAY_READY {
                return false;
            }
            let r = apx::apx_display_blit_nv21(0, 0, W as u32, H as u32, self.y.as_ptr(), self.vu.as_ptr(), W as u32);
            let end = apx::apx_ticks().wrapping_add(16384);
            while apx::apx_display_status() == apx::DISPLAY_BUSY && (apx::apx_ticks().wrapping_sub(end) as i32) < 0 {
                poll();
            }
            r == 0
        }
    }
}

// ---------------------------------------------------------------- embedded-graphics draws on the same planes
use embedded_graphics::{
    mono_font::{MonoTextStyle, ascii::FONT_7X13_BOLD},
    pixelcolor::Rgb888,
    prelude::*,
    primitives::{Circle, Line, PrimitiveStyle, RoundedRectangle, Rectangle, Triangle},
    text::Text,
};
impl OriginDimensions for Screen {
    fn size(&self) -> Size {
        Size::new(W as u32, H as u32)
    }
}
impl DrawTarget for Screen {
    type Color = Rgb888;
    type Error = core::convert::Infallible;
    fn draw_iter<I: IntoIterator<Item = Pixel<Rgb888>>>(&mut self, pixels: I) -> Result<(), Self::Error> {
        for Pixel(p, c) in pixels {
            if p.x >= 0 && p.y >= 0 {
                self.pixel(p.x as usize, p.y as usize, (c.r(), c.g(), c.b()));
            }
        }
        Ok(())
    }
}
fn draw_shapes(screen: &mut Screen) {
    let _ = RoundedRectangle::with_equal_corners(Rectangle::new(Point::new(4, 162), Size::new(312, 76)), Size::new(10, 10))
        .into_styled(PrimitiveStyle::with_stroke(Rgb888::new(255, 255, 255), 2))
        .draw(screen);
    let _ = Circle::new(Point::new(16, 168), 64).into_styled(PrimitiveStyle::with_fill(Rgb888::new(222, 80, 20))).draw(screen);
    let _ = Circle::new(Point::new(32, 184), 32).into_styled(PrimitiveStyle::with_fill(Rgb888::new(0, 0, 32))).draw(screen);
    let _ = Triangle::new(Point::new(100, 230), Point::new(140, 170), Point::new(180, 230))
        .into_styled(PrimitiveStyle::with_stroke(Rgb888::new(0, 255, 128), 3))
        .draw(screen);
    for i in 0..8 {
        let _ = Line::new(Point::new(196, 230), Point::new(196 + i * 16, 170))
            .into_styled(PrimitiveStyle::with_stroke(Rgb888::new(255 - (i * 30) as u8, (i * 36) as u8, 255), 1))
            .draw(screen);
    }
    let _ = Text::new("embedded-graphics 0.8", Point::new(86, 156), MonoTextStyle::new(&FONT_7X13_BOLD, Rgb888::new(255, 255, 0))).draw(screen);
}

// ---------------------------------------------------------------- things only a working compiler and runtime get right
#[repr(C)]
struct Mixed {
    a: u8,
    b: u64,
    c: u16,
}
#[inline(never)]
fn checks() -> (u32, String) {
    let mut failed = 0u32;
    let mut note = String::new();
    let v = core::hint::black_box(1_000_003u32);
    // 32-bit multiply/divide/modulo: the SDK's hardware routines behind libgcc's names.
    if v.wrapping_mul(4099) != 4_099_012_297u32.wrapping_add(0) || v / 7 != 142_857 || v % 1000 != 3 {
        failed |= 1;
    }
    // 64-bit arithmetic: compiler-builtins / libgcc.
    let w = core::hint::black_box(0x1234_5678_9abc_def0u64);
    if w / 1_000_000_007 != 1_311_768_458 || w % 1_000_000_007 != 281_411_114 || w.wrapping_mul(w) != 0xa5e2_0890_f2a5_2100 {
        failed |= 2;
    }
    // Soft float.
    let f = core::hint::black_box(1.5f32);
    if (f * f + 0.25) as u32 != 2 || (core::hint::black_box(10.0f64) / 4.0) != 2.5 {
        failed |= 4;
    }
    // Layout agreed with the C compiler: 64-bit integers align to 4 on OpenRISC.
    if core::mem::offset_of!(Mixed, b) != 4 || core::mem::size_of::<Mixed>() != 16 || core::mem::align_of::<u64>() != 4 {
        failed |= 8;
    }
    // alloc: Vec, sort, iterators, String formatting.
    let mut primes: Vec<u32> = (2..60u32).filter(|n| (2..*n).all(|d| n % d != 0)).collect();
    primes.sort_by(|a, b| b.cmp(a));
    if primes.len() != 17 || primes[0] != 59 || primes.iter().sum::<u32>() != 440 {
        failed |= 16;
    }
    let _ = write!(note, "{} primes, top {}, pi {:.2}", primes.len(), primes[0], 355.0f32 / 113.0);
    if note != "17 primes, top 59, pi 3.14" {
        failed |= 32;
    }
    (failed, note)
}

// ---------------------------------------------------------------- calling convention against the C compiler (ffi_check.c)
#[repr(C)]
#[derive(Clone, Copy)]
struct Pt {
    x: i16,
    y: i16,
}
#[repr(C)]
#[derive(Clone, Copy)]
struct Pair64 {
    lo: u32,
    hi: u32,
}
#[repr(C)]
#[derive(Clone, Copy)]
struct Big {
    v: [u32; 5],
}
unsafe extern "C" {
    fn c_mix(a: u8, b: u64, c: u16, d: u64) -> u64;
    fn c_neg(v: i64, s: i8) -> i64;
    fn c_half(v: f64, w: f32) -> f64;
    fn c_pt_sum(p: Pt) -> i32;
    fn c_big_sum(b: Big, extra: u32) -> u32;
    fn c_big_make(seed: u32) -> Big;
    fn c_pt_make(x: i32, y: i32) -> Pt;
    fn c_pair_make(lo: u32, hi: u32) -> Pair64;
    fn c_sum_variadic(count: i32, ...) -> i32;
    fn c_calls_rust() -> i32;
}
#[unsafe(no_mangle)]
pub extern "C" fn rust_mix(a: u8, b: u64, c: u16, d: u64) -> u64 {
    (b ^ (d << 1)).wrapping_add(a as u64 * 1000).wrapping_add(c as u64)
}
#[unsafe(no_mangle)]
extern "C" fn rust_pt_sum(p: Pt) -> i32 {
    p.x as i32 * 100 + p.y as i32
}
#[unsafe(no_mangle)]
extern "C" fn rust_big(out: &mut Big, seed: u32) {
    for (i, v) in out.v.iter_mut().enumerate() {
        *v = seed + i as u32;
    }
}
/// Bit n set = case n disagrees with the C compiler.
#[inline(never)]
fn ffi_checks() -> u32 {
    let mut failed = 0u32;
    let bb = core::hint::black_box::<u32>;
    unsafe {
        let (b, d) = (0x1122_3344_5566_7788u64, 0x0102_0304_0506_0708u64);
        if c_mix(3, core::hint::black_box(b), 9, d) != rust_mix(3, b, 9, d) {
            failed |= 1;
        }
        if c_neg(core::hint::black_box(5_000_000_000), -1) != -5_000_000_000 {
            failed |= 2;
        }
        if c_half(core::hint::black_box(9.0), 0.5) != 5.0 {
            failed |= 4;
        }
        if c_pt_sum(Pt { x: bb(7) as i16, y: -3 }) != 697 {
            failed |= 8;
        }
        if c_big_sum(Big { v: [1, 2, 3, 4, bb(5)] }, 100) != 115 {
            failed |= 16;
        }
        let big = c_big_make(bb(40));
        if big.v != [40, 41, 42, 43, 44] {
            failed |= 32;
        }
        let pt = c_pt_make(bb(7) as i32, -3);
        if pt.x != 7 || pt.y != -3 {
            failed |= 64;
        }
        let pair = c_pair_make(bb(0xdead_beef), 0x1234_5678);
        if pair.lo != 0xdead_beef || pair.hi != 0x1234_5678 {
            failed |= 128;
        }
        if c_sum_variadic(4, bb(10) as i32, 20i32, 30i32, 40i32) != 100 {
            failed |= 256;
        }
        if c_calls_rust() != 1 {
            failed |= 512;
        }
    }
    failed
}

static FRAMES: AtomicU32 = AtomicU32::new(0);

#[unsafe(no_mangle)]
pub extern "C" fn main() -> i32 {
    unsafe {
        if apx::apx_uart_init(115200, apx::APX_UART_NO_PIN, -1) == 0 {
            apx::apx_uart_console_enable(1);
        }
    }
    say!("HELLO-RUST: main (rustc {} via rustc_codegen_gcc)", env!("RUSTC_VERSION_TEXT"));
    unsafe {
        apx::apx_usb_init();
        apx::apx_buttons_init();
        apx::apx_display_init();
        let end = apx::apx_ticks().wrapping_add(3 * 32768);
        while apx::apx_display_status() != apx::DISPLAY_READY {
            poll();
            if apx::apx_display_status() == apx::DISPLAY_ERROR || (apx::apx_ticks().wrapping_sub(end) as i32) >= 0 {
                break;
            }
        }
    }
    let ready = unsafe { apx::apx_display_status() } == apx::DISPLAY_READY;
    let (w, h) = unsafe { (apx::apx_display_width(), apx::apx_display_height()) };
    say!("HELLO-RUST: display {} {}x{}", if ready { "ready" } else { "NOT ready" }, w, h);

    let (failed, note) = checks();
    say!("HELLO-RUST: checks {} (mask {:#x}); {}", if failed == 0 { "passed" } else { "FAILED" }, failed, note);

    let ffi = ffi_checks();
    say!("HELLO-RUST: C calling convention mask {:#x} (0 = all ten cases agree)", ffi);

    let mut screen = unsafe { Screen { y: &mut (*&raw mut PLANE_Y).0, vu: &mut (*&raw mut PLANE_VU).0 } };
    screen.rect(0, 0, W, H, (0, 0, 32));
    // Eight colour bars.
    const BARS: [(u8, u8, u8); 8] =
        [(255, 255, 255), (255, 255, 0), (0, 255, 255), (0, 255, 0), (255, 0, 255), (255, 0, 0), (0, 0, 255), (0, 0, 0)];
    for (i, c) in BARS.iter().enumerate() {
        screen.rect(i * 40, 0, 40, 48, *c);
    }
    screen.text(10, 60, "HELLO FROM RUST", (255, 160, 0));
    screen.text(10, 82, "NO-STD ON THE JT5295", (255, 255, 255));
    screen.text(10, 104, &note, (160, 255, 160));
    let line = format!("CHECKS {}  FFI {:#X}", if failed == 0 { "PASSED" } else { "FAILED" }, ffi);
    screen.text(10, 126, &line, if failed == 0 { (0, 255, 0) } else { (255, 0, 0) });
    // A computed pattern behind, then shapes and text from the embedded-graphics crate.
    for y in 0..96usize {
        for x in 0..W {
            let (dx, dy) = (x as i32 - 160, y as i32 - 48);
            let d = ((dx * dx + dy * dy) as u32 / 48) as u8;
            screen.pixel(x, 144 + y, (d.wrapping_mul(3) / 2, 0, 64u8.saturating_sub(d)));
        }
    }
    draw_shapes(&mut screen);
    let shown = screen.show();
    FRAMES.store(FRAMES.load(Ordering::Relaxed) + 1, Ordering::Relaxed);
    say!("HELLO-RUST: frame {} {}", FRAMES.load(Ordering::Relaxed), if shown { "sent" } else { "NOT sent" });
    say!("HELLO-RUST: idle; SHUTTER panics on purpose, POWER held ends");

    let mut samples = [0u16; 4];
    let mut power_up = unsafe { apx::apx_ticks() }; // when POWER was last seen not pressed
    loop {
        poll();
        let mut info = apx::ButtonsInfo::default();
        unsafe { apx::apx_buttons_get_info(&mut info) };
        if info.state & apx::BUTTON_SHUTTER != 0 {
            // An index the compiler cannot see through: the bounds check must fire and reach the panic handler.
            let i = core::hint::black_box(info.adc as usize + 4);
            samples[i] = info.adc;
            say!("unreachable {}", samples[0]);
        }
        let now = unsafe { apx::apx_ticks() };
        if info.state & apx::BUTTON_POWER == 0 {
            power_up = now;
        } else if now.wrapping_sub(power_up) >= 3 * 32768 {
            say!("HELLO-RUST: end{}", if exit::possible() { ", back to the launcher" } else { "" });
            exit::to_launcher();
            unsafe { apx::apx_power_off() };
        }
    }
}

// ---------------------------------------------------------------- what sensorid/stubs.c defines, here in Rust
// runtime.c names four functions that only a boot from the SPI flash reaches; a RAM launch never does. Their real definitions
// live in the flash and battery drivers, which this image does not build.
#[unsafe(no_mangle)]
pub extern "C" fn apx_spi_boot_prepare() {}
#[unsafe(no_mangle)]
pub extern "C" fn apx_spi_boot_recovery() {}
#[unsafe(no_mangle)]
pub extern "C" fn apx_battery_probe(_n: u32) {}
#[unsafe(no_mangle)]
pub extern "C" fn apx_spi_boot_fail(id: u32, arg: u32) -> ! {
    panic!("apx_spi_boot_fail({id}, {arg}) reached, which should be impossible");
}
