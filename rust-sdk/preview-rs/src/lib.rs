//! preview-rs: the live picture of the image sensors of the Vision Print Camera 211646 on its screen, in Rust over the C SDK.
//! A port of `c-programs/preview/` (C, build ef31694bd32b24b1, run on the camera 2026-12-20): the same register writes in the same order
//! (`sensor.rs`, `capture.rs`), the same buffers, the same turn into the panel's own order (MADCTL 00) and the same start of every
//! frame at the panel's tearing-effect event. The text is drawn with embedded-graphics instead of preview's 5 x 7 font.
//!
//! Keys: SHUTTER or M  other sensor            BACK  keep a copy of the next frame (c-programs/preview/fetch_frame.py reads it)
//!       UP            print the report again  DOWN  print the status lines      POWER held 3 s  power off        PRINT  nothing
//!
//! Nothing here touches the flash, the SD card or the printer, and nothing from the SDK's camera code is built (its Action Vision
//! start-up pulses PD0, a printer motor phase on this board).
#![no_std]

mod capture;
mod hw;
mod sensor;
mod tables {
    include!(concat!(env!("CARGO_MANIFEST_DIR"), "/build/stock_tables.rs"));
}

use apx::display::raw::{self as display, State};
use apx::sys;
use core::fmt::{self, Write as _};
use embedded_graphics::{
    Pixel,
    mono_font::{MonoTextStyle, ascii::FONT_9X15_BOLD},
    pixelcolor::Gray8,
    prelude::*,
    text::{Baseline, Text},
};
use hw::{TICKS_PER_S, ticks};
use sensor::{ACK, RESULT_NAMES, SKIPPED, TIMEOUT};

const POWER_OFF_MS: u32 = 3000;
const W: usize = 320;
const H: usize = 240;
const PITCH: usize = 320;
const FRAME_BYTES: usize = PITCH * H * 3 / 2; // Y plane, then interleaved V,U
const FRAME_TIMEOUT_TICKS: u32 = TICKS_PER_S;
const AUTO_RESTARTS: u32 = 2;
const SNAPSHOT_AUTO_FRAME: u32 = 30;
const PANEL_W: usize = 240;
const PANEL_H: usize = 320;
const PANEL_PITCH: usize = 256;

// ------------------------------------------------------------------ buffers (EXTRA_RAM, NOLOAD, see preview.ld)
#[repr(C, align(32))]
struct Frames([[u8; FRAME_BYTES]; 2]);
#[repr(C, align(32))]
struct Nv21([u8; FRAME_BYTES]);
#[repr(C, align(32))]
struct PanelBuf([u8; PANEL_PITCH * PANEL_H * 3 / 2]);
#[unsafe(link_section = ".screen_buffer.frames")]
static mut FRAME: Frames = Frames([[0; FRAME_BYTES]; 2]);
#[unsafe(link_section = ".screen_buffer.text")]
static mut TEXT_FRAME: Nv21 = Nv21([0; FRAME_BYTES]);
#[unsafe(link_section = ".screen_buffer.snapshot")]
static mut SNAPSHOT_FRAME: Nv21 = Nv21([0; FRAME_BYTES]);
#[unsafe(link_section = ".screen_buffer.panel")]
static mut PANEL: PanelBuf = PanelBuf([0; PANEL_PITCH * PANEL_H * 3 / 2]);

fn frame_ptr(n: usize) -> *mut u8 {
    unsafe { (*&raw mut FRAME).0[n].as_mut_ptr() }
}

/// What c-programs/preview/fetch_frame.py reads over the debug link, by its symbol (same layout as preview's). `sequence` is odd while a copy
/// is being made and goes up by 2 for every copy.
#[repr(C)]
pub struct PreviewSnapshot {
    magic: u32,
    sequence: u32,
    sensor: u32,
    frame_number: u32,
    width: u32,
    height: u32,
    pitch: u32,
    bytes: u32,
    data: u32,
    ticks: u32,
}
#[unsafe(no_mangle)]
#[used]
pub static mut preview_snapshot: PreviewSnapshot = PreviewSnapshot {
    magic: 0x5343_5056, // "VPCS"
    sequence: 0,
    sensor: 0,
    frame_number: 0,
    width: W as u32,
    height: H as u32,
    pitch: PITCH as u32,
    bytes: FRAME_BYTES as u32,
    data: 0,
    ticks: 0,
};

// ------------------------------------------------------------------ polling, console
fn poll() {
    unsafe {
        sys::apx_debug_poll();
        sys::apx_buttons_poll();
        sys::apx_display_poll();
        sys::apx_maintenance();
    }
}
fn flush_uart() {
    let mut u: sys::apx_uart_info = unsafe { core::mem::zeroed() };
    for _ in 0..200_000 {
        unsafe {
            sys::apx_uart_get_info(&mut u);
            if u.tx_queued == 0 {
                break;
            }
            sys::apx_uart_poll();
            sys::apx_maintenance();
        }
    }
}

/// A fixed buffer that `write!` fills and truncates.
struct Line<const N: usize> {
    buf: [u8; N],
    len: usize,
}
impl<const N: usize> Line<N> {
    const fn new() -> Self {
        Line { buf: [0; N], len: 0 }
    }
    fn as_str(&self) -> &str {
        unsafe { core::str::from_utf8_unchecked(&self.buf[..self.len]) }
    }
}
impl<const N: usize> fmt::Write for Line<N> {
    fn write_str(&mut self, s: &str) -> fmt::Result {
        for &b in s.as_bytes() {
            if self.len < N {
                self.buf[self.len] = b;
                self.len += 1;
            }
        }
        Ok(())
    }
}

// The report, kept in RAM so that it can be printed again (UP).
static mut REPORT: Line<4096> = Line::new();
static mut REPORT_DROPPED: u32 = 0;
fn say_line(line: &str) {
    let r = unsafe { &mut *&raw mut REPORT };
    if r.len + line.len() + 1 < r.buf.len() {
        r.buf[r.len..r.len + line.len()].copy_from_slice(line.as_bytes());
        r.len += line.len();
        r.buf[r.len] = b'\n';
        r.len += 1;
    } else {
        unsafe { REPORT_DROPPED += 1 };
    }
    apx::println!("{line}");
    flush_uart();
}
macro_rules! say {
    ($($arg:tt)*) => {{
        let mut l = Line::<200>::new();
        let _ = write!(l, $($arg)*);
        say_line(l.as_str());
    }};
}
fn print_report_again() {
    apx::println!("---- preview report, repeated ({} later lines not kept) ----", unsafe { REPORT_DROPPED });
    let r = unsafe { &*&raw const REPORT };
    for line in r.as_str().lines() {
        apx::println!("{line}");
        flush_uart();
    }
}

// ------------------------------------------------------------------ text, with embedded-graphics, into a Y plane
struct Luma<'a>(&'a mut [u8]);
impl OriginDimensions for Luma<'_> {
    fn size(&self) -> Size {
        Size::new(W as u32, H as u32)
    }
}
impl DrawTarget for Luma<'_> {
    type Color = Gray8;
    type Error = core::convert::Infallible;
    fn draw_iter<I: IntoIterator<Item = Pixel<Gray8>>>(&mut self, pixels: I) -> Result<(), Self::Error> {
        for Pixel(p, c) in pixels {
            if (p.x as u32) < W as u32 && (p.y as u32) < H as u32 {
                self.0[p.y as usize * PITCH + p.x as usize] = c.luma();
            }
        }
        Ok(())
    }
}
/// One line of text at (x, y) (top left). shadow: dark copy one pixel right and below first, so that it reads on any picture.
fn draw_text(luma: &mut [u8], x: i32, y: i32, s: &str, shadow: bool) {
    let mut t = Luma(luma);
    if shadow {
        let _ = Text::with_baseline(s, Point::new(x + 1, y + 1), MonoTextStyle::new(&FONT_9X15_BOLD, Gray8::new(0)), Baseline::Top).draw(&mut t);
    }
    let _ = Text::with_baseline(s, Point::new(x, y), MonoTextStyle::new(&FONT_9X15_BOLD, Gray8::new(255)), Baseline::Top).draw(&mut t);
}

// ------------------------------------------------------------------ the screen
// Held normally, picture point (x, y) is panel point (column y, line 319 - x) (MADCTL 00). In blocks of 16 x 32, as preview.
static mut TURN_TICKS: u32 = 0;
fn turn_to_panel(planes: *const u8) {
    let from = ticks();
    unsafe {
        let panel = (*&raw mut PANEL).0.as_mut_ptr();
        let vu = planes.add(PITCH * H);
        let out_vu = panel.add(PANEL_PITCH * PANEL_H);
        let mut c0 = 0;
        while c0 < PANEL_W {
            let mut l0 = 0;
            while l0 < PANEL_H {
                for l in l0..l0 + 32 {
                    let mut inp = planes.add(c0 * PITCH + (W - 1 - l));
                    let out = panel.add(l * PANEL_PITCH + c0);
                    for c in 0..16 {
                        *out.add(c) = *inp;
                        inp = inp.add(PITCH);
                    }
                }
                l0 += 32;
            }
            c0 += 16;
        }
        let mut c0 = 0;
        while c0 < PANEL_W / 2 {
            let mut l0 = 0;
            while l0 < PANEL_H / 2 {
                for l in l0..l0 + 32 {
                    let mut inp = vu.add(c0 * PITCH + (W / 2 - 1 - l) * 2);
                    let out = out_vu.add(l * PANEL_PITCH + c0 * 2);
                    for c in 0..8 {
                        *out.add(c * 2) = *inp;
                        *out.add(c * 2 + 1) = *inp.add(1);
                        inp = inp.add(PITCH);
                    }
                }
                l0 += 32;
            }
            c0 += 8;
        }
        TURN_TICKS = ticks().wrapping_sub(from);
    }
}

struct Preview {
    state: u32,
    sensor_index: u32,
    restarts: u32,
    armed: i32,
    pending: i32,
    shown: bool, // the display is sending PANEL
    armed_since: u32,
    started_at: u32,
    frames: u32,
    frames_total: u32,
    late_arms: u32,
    capture_errors: u32,
    last_error_status: u32,
    fps_window_start: u32,
    fps_window_frames: u32,
    fps_tenths: u32,
    snapshot_wanted: bool,
    text: [Line<32>; 15],
    tint_v: u8,
    tint_u: u8,
}
const IDLE: u32 = 0;
const RUNNING: u32 = 1;
const FAILED: u32 = 2;
const ABORTED: u32 = 3;

/// The display driver owns the planes of a queued frame until it stops being busy: that is PANEL, never a capture buffer.
fn display_send(p: &mut Preview, planes: *const u8) -> bool {
    if display::status() != State::Ready {
        return false;
    }
    turn_to_panel(planes);
    let panel = unsafe { (*&raw const PANEL).0.as_ptr() };
    // SAFETY: PANEL is not written again before the display has left Busy (display_release, display_send's status check).
    if !unsafe { display::blit_nv21(0, 0, PANEL_W as u32, PANEL_H as u32, panel, panel.add(PANEL_PITCH * PANEL_H), PANEL_PITCH as u32) } {
        return false;
    }
    p.shown = true;
    true
}
fn display_release(p: &mut Preview) {
    if p.shown && display::status() != State::Busy {
        p.shown = false;
    }
}
fn wait_display_idle() {
    let end = ticks().wrapping_add(TICKS_PER_S / 2);
    while display::status() == State::Busy && !hw::expired(end) {
        poll();
    }
}

macro_rules! screen_line {
    ($p:expr, $row:expr, $($arg:tt)*) => {{
        let row: usize = $row;
        if row < 15 {
            $p.text[row] = Line::new();
            let _ = write!($p.text[row], $($arg)*);
        }
    }};
}

fn frame_prepare(n: usize) {
    unsafe {
        sys::apx_dma_clean(frame_ptr(n) as *const _, FRAME_BYTES as _);
        sys::apx_dma_invalidate(frame_ptr(n) as *mut _, FRAME_BYTES as _);
    }
}
fn capture_clocked() -> bool {
    hw::read(0x8840) & 0x0800_0000 == 0
}
fn log_capture_registers(when: &str) {
    if !capture_clocked() {
        say!("{when}: capture block clock gate is off (8840={:08x}): its registers are not read", hw::read(0x8840));
        return;
    }
    let v = capture::snapshot();
    say!(
        "{when}: b000={:08x} b004={:08x} b008={:08x} b00c={:08x} b014={:08x} b018={:08x} b01c={:08x} b030={:08x} b034={:08x}",
        v[0], v[1], v[2], v[3], v[4], v[5], v[6], v[7], v[8]
    );
    say!(
        "{when}: b060={:08x} b064={:08x} b068={:x} b180={:08x} b184={:08x} b188={:08x} 8840={:08x} 4800={:08x}",
        v[9], v[10], v[11], v[12], v[13], v[14], v[15], v[16]
    );
}

impl Preview {
    fn frame_free(&self, n: usize) -> bool {
        self.pending != n as i32
    }
    fn screen_clear(&mut self) {
        self.text = [const { Line::new() }; 15];
        self.tint_v = 128;
        self.tint_u = 128;
    }
    /// Draws the message screen and queues it. Waits (bounded) for a transfer in progress, before and after.
    fn screen_show(&mut self) {
        wait_display_idle();
        display_release(self);
        if display::status() != State::Ready {
            return;
        }
        let tf = unsafe { &mut (*&raw mut TEXT_FRAME).0 };
        tf[..PITCH * H].fill(0x10);
        for pair in tf[PITCH * H..].chunks_exact_mut(2) {
            pair[0] = self.tint_v;
            pair[1] = self.tint_u;
        }
        for row in 0..15 {
            draw_text(&mut tf[..PITCH * H], 4, row as i32 * 16, self.text[row].as_str(), false);
        }
        let ptr = tf.as_ptr();
        display_send(self, ptr);
        wait_display_idle();
        display_release(self);
    }
    fn capture_stop(&mut self) {
        capture::gate_on();
        capture::disable();
        capture::scaled_off();
        self.armed = -1;
        self.pending = -1;
    }
    fn fail(&mut self, line1: &str, line2: &str) {
        self.capture_stop();
        self.state = FAILED;
        say!("S{} FAILED: {} {}. SHUTTER or M tries the other sensor.", self.sensor_index, line1, line2);
        self.screen_clear();
        screen_line!(self, 0, "PREVIEW-RS {:.16}", apx::BUILD_ID);
        screen_line!(self, 2, "SENSOR {}: NO PICTURE", self.sensor_index);
        screen_line!(self, 4, "{line1}");
        screen_line!(self, 5, "{line2}");
        screen_line!(self, 8, "SHUTTER/M: OTHER SENSOR");
        screen_line!(self, 9, "UP: REPORT TO THE LOG");
        screen_line!(self, 10, "POWER 3S: OFF");
        self.tint_v = 200;
        self.tint_u = 100;
        self.screen_show();
    }

    /// Start (or restart) the picture from one sensor, in the order of the stock sensor switch 0x02049570. No logging between the
    /// first register write and the last.
    fn sensor_start(&mut self, index: u32) {
        let mut first_stop = sensor::Phase { result: SKIPPED, status: 0 };
        let mut reads = [sensor::IdRead::new(); 4];
        let (mut probed, mut table_result, mut table_pairs, mut orientation, mut effect) = (0usize, SKIPPED, 0u32, SKIPPED, SKIPPED);
        let mut matched: Option<usize> = None;
        let mut latched: Option<bool> = None;

        self.sensor_index = index;
        if sensor::printer_supply_high() {
            self.state = ABORTED;
            say!("ABORT: PB6 (print head supply) reads high. Nothing on the sensor or capture side is written.");
            self.screen_clear();
            screen_line!(self, 0, "PREVIEW-RS {:.16}", apx::BUILD_ID);
            screen_line!(self, 3, "ABORT: PB6 HIGH");
            screen_line!(self, 4, "SENSORS NOT TOUCHED");
            screen_line!(self, 6, "POWER 3S: OFF");
            self.tint_v = 200;
            self.tint_u = 100;
            self.screen_show();
            return;
        }
        say!("S{index}: start (stock switch 0x02049570, select 0x0204{})", if index != 0 { "90a0" } else { "9110" });
        self.screen_clear();
        screen_line!(self, 0, "PREVIEW-RS {:.16}", apx::BUILD_ID);
        screen_line!(self, 2, "SENSOR {index}: STARTING...");
        self.screen_show();

        self.capture_stop(); // 0x02049590, 0x0204959c
        sensor::select(index); // 0x020495c4 -> 0x02049048
        sensor::bus_setup(&mut first_stop); // 0x0204917c..0x0204919c
        while probed < 4 && matched.is_none() {
            let p = &sensor::PROFILES[probed];
            sensor::id_read(p, &mut reads[probed]);
            let r = &reads[probed];
            if r.address_w.result == ACK && r.address_r.result == ACK && r.data.result != TIMEOUT && r.data.result != SKIPPED && r.value == p.id {
                matched = Some(probed);
            }
            probed += 1;
        }
        if let Some(m) = matched
            && sensor::PROFILES[m].id == 0x39
        {
            (table_pairs, table_result) = sensor::program_id39(); // 0x020493f4..0x020494bc
            if table_result == ACK {
                sensor::mclk_id39(); // 0x020495d8
                sensor::dvp_pins(); // 0x020495f0
                capture::dvp_setup_id39(); // the rest of 0x0203a528, then 0x020495f4
                frame_prepare(0);
                frame_prepare(1);
                let f0 = frame_ptr(0);
                latched = Some(capture::scaled_start(f0, unsafe { f0.add(PITCH * H) }, W as u32, H as u32, PITCH as u32)); // 0x02049614
                orientation = sensor::orientation_id39(index); // 0x0204962c
                hw::delay_ms(400); // 0x02049634
                capture::enable(); // 0x0204963c
                capture::disable(); // 0x02049644 -> 0x02047e90
                effect = sensor::effect_none_id39(); // 0x02048cd4..0x02048d44
                capture::enable(); // 0x02048fa4
                self.armed = 0;
                self.armed_since = ticks();
                self.started_at = self.armed_since;
            }
        }
        let after = sensor::snapshot();

        say!(
            "S{index}: first STOP {} st={:02x}; 8868={:08x} 8348={:08x} 884c={:08x} 9090={:x} 800c={:04x} 804c={:04x}",
            RESULT_NAMES[(first_stop.result & 3) as usize], first_stop.status, after[0], after[1], after[4], after[5], after[10], after[11]
        );
        for n in 0..probed {
            let (p, r) = (&sensor::PROFILES[n], &reads[n]);
            say!(
                "S{index} id {:02x} @{:02x} reg {:02x}: addrW {} reg {} addrR {} data {}({:02x}) -> read {:02x}{}",
                p.id, p.write_address, p.id_register, RESULT_NAMES[(r.address_w.result & 3) as usize], RESULT_NAMES[(r.reg.result & 3) as usize],
                RESULT_NAMES[(r.address_r.result & 3) as usize], RESULT_NAMES[(r.data.result & 3) as usize], r.data.status, r.value,
                if matched == Some(n) { " MATCH" } else { "" }
            );
        }
        let Some(m) = matched else {
            let any_timeout = reads[..probed].iter().any(|r| r.address_w.result == TIMEOUT);
            self.fail("NO SENSOR ANSWERS", if any_timeout { "(I2C TIMEOUTS)" } else { "(NO ID MATCH)" });
            return;
        };
        if sensor::PROFILES[m].id != 0x39 {
            let mut id = Line::<24>::new();
            let _ = write!(id, "ID {:02X} ANSWERED", sensor::PROFILES[m].id);
            self.fail(id.as_str(), "ONLY ID 39 IS DRIVEN");
            return;
        }
        say!(
            "S{index}: table {table_pairs} of {} pairs, last {}; latch {}; orientation {}; effect {}",
            tables::STK39_PAIRS, RESULT_NAMES[(table_result & 3) as usize],
            match latched { None => "-", Some(true) => "cleared", Some(false) => "STILL SET after 60 ms (as expected with capture off)" },
            RESULT_NAMES[(orientation & 3) as usize], RESULT_NAMES[(effect & 3) as usize]
        );
        if table_result != ACK {
            let mut at = Line::<24>::new();
            let _ = write!(at, "AT PAIR {table_pairs}: {}", RESULT_NAMES[(table_result & 3) as usize]);
            self.fail("REGISTER TABLE STOPPED", at.as_str());
            return;
        }
        if orientation != ACK || effect != ACK {
            say!("S{index}: WARNING: a register write after the table was not acknowledged; going on");
        }
        log_capture_registers("capture on");
        self.state = RUNNING;
        self.frames = 0;
        self.fps_window_start = ticks();
        self.fps_window_frames = 0;
        self.fps_tenths = 0;
        screen_line!(self, 2, "SENSOR {index}: ID 39 OK");
        screen_line!(self, 3, "WAITING FOR A FRAME...");
        self.screen_show();
    }

    fn take_snapshot(&mut self, n: usize) {
        unsafe {
            let s = &mut *&raw mut preview_snapshot;
            core::ptr::write_volatile(&mut s.sequence, s.sequence | 1);
            let dst = &mut (*&raw mut SNAPSHOT_FRAME).0;
            core::ptr::copy_nonoverlapping(frame_ptr(n), dst.as_mut_ptr(), FRAME_BYTES);
            s.sensor = self.sensor_index;
            s.frame_number = self.frames;
            s.ticks = ticks();
            s.data = dst.as_ptr() as u32;
            core::ptr::write_volatile(&mut s.sequence, s.sequence + 1);
            apx::println!("S{}: frame {} kept for fetch_frame.py (copy {})", self.sensor_index, self.frames, s.sequence / 2);
        }
    }

    fn screen_status_line(&self) {
        let te = display::te_info();
        apx::println!(
            "screen: TE sync {}, {} frames started at a TE event, {} without, TE period {} ticks, last wait {}, longest {}; last frame: turn {}, window to end of transfer {}",
            if te.enabled != 0 { "on" } else { "OFF" }, te.synced, te.timeouts, te.period_ticks, te.last_wait_ticks, te.max_wait_ticks,
            unsafe { TURN_TICKS }, display::last_transfer_ticks()
        );
    }
    fn status_line(&self) {
        if !capture_clocked() {
            apx::println!("S{}: state {}, capture block not clocked", self.sensor_index, self.state);
            return;
        }
        apx::println!(
            "S{}: state {}, {} frames ({} since start), {}.{} fps, {} late re-arms, {} error events (last {:08x}), b00c={:08x} b018={:08x}",
            self.sensor_index, self.state, self.frames, self.frames_total, self.fps_tenths / 10, self.fps_tenths % 10, self.late_arms,
            self.capture_errors, self.last_error_status, capture::status(), hw::read(0xb018)
        );
        self.screen_status_line();
    }

    fn rearm(&mut self, n: usize) {
        let f = frame_ptr(n);
        capture::rearm(f, unsafe { f.add(PITCH * H) });
        self.armed = n as i32;
        self.armed_since = ticks();
    }

    fn poll(&mut self) {
        if self.state != RUNNING {
            return;
        }
        display_release(self);
        if self.armed >= 0 {
            let status = capture::status();
            if status & capture::STATUS_ERRORS != 0 {
                // stock 0x0202f0c8: the handler's error branch
                self.capture_errors += 1;
                self.last_error_status = status;
                capture::recover(status);
                capture::ack(status & capture::STATUS_ERRORS);
                if self.capture_errors <= 4 {
                    apx::println!("S{}: capture error event, b00c={:08x}", self.sensor_index, status);
                }
            }
            if status & capture::STATUS_SCALED_DONE != 0 && !capture::armed() {
                let done = self.armed as usize;
                let other = done ^ 1;
                capture::ack(status & !capture::STATUS_ERRORS);
                // First of all the next frame: it has to be armed before the sensor starts it.
                if self.frame_free(other) {
                    self.rearm(other);
                } else {
                    self.armed = -1;
                    self.late_arms += 1;
                }
                unsafe { sys::apx_dma_invalidate(frame_ptr(done) as *mut _, FRAME_BYTES as _) };
                self.frames += 1;
                self.frames_total += 1;
                self.fps_window_frames += 1;
                if self.snapshot_wanted || self.frames == SNAPSHOT_AUTO_FRAME {
                    self.snapshot_wanted = false;
                    self.take_snapshot(done);
                }
                if self.frames == 1 {
                    apx::println!(
                        "S{}: first frame, {} ms after capture on",
                        self.sensor_index,
                        ticks().wrapping_sub(self.started_at) * 1000 / TICKS_PER_S
                    );
                }
                if matches!(self.frames, 30 | 300 | 3000) {
                    self.status_line();
                }
                let te = display::te_info();
                let mut line = Line::<64>::new();
                let _ = write!(
                    line,
                    "S{} #{} {}.{}FPS{}{}",
                    self.sensor_index, self.frames, self.fps_tenths / 10, self.fps_tenths % 10,
                    if te.enabled != 0 { " TE" } else { " NOTE" }, if self.capture_errors != 0 { " ERR" } else { "" }
                );
                let luma = unsafe { core::slice::from_raw_parts_mut(frame_ptr(done), PITCH * H) };
                draw_text(luma, 4, 2, line.as_str(), true);
                self.pending = done as i32;
            }
        }
        // Once turned into PANEL the capture buffer is free again: clean and invalidate it for the capture DMA.
        if self.pending >= 0 && !self.shown && display_send(self, frame_ptr(self.pending as usize)) {
            frame_prepare(self.pending as usize);
            self.pending = -1;
        }
        if self.armed < 0 {
            for n in 0..2 {
                if self.armed < 0 && self.frame_free(n) {
                    self.rearm(n);
                }
            }
        }
        let now = ticks();
        if now.wrapping_sub(self.fps_window_start) >= TICKS_PER_S {
            self.fps_tenths = (self.fps_window_frames as u64 * 10 * TICKS_PER_S as u64 / now.wrapping_sub(self.fps_window_start) as u64) as u32;
            self.fps_window_start = now;
            self.fps_window_frames = 0;
        }
        if self.armed >= 0 && now.wrapping_sub(self.armed_since) >= FRAME_TIMEOUT_TICKS {
            if self.restarts < AUTO_RESTARTS {
                say!(
                    "S{}: NO FRAME for 1 s after {} frames (automatic restart {} of {})",
                    self.sensor_index, self.frames, self.restarts + 1, AUTO_RESTARTS
                );
            } else {
                say!("S{}: NO FRAME for 1 s after {} frames, {} restarts used: giving up", self.sensor_index, self.frames, AUTO_RESTARTS);
            }
            log_capture_registers("no frame");
            if self.restarts < AUTO_RESTARTS {
                // NOT STOCK (as preview): page 0 first, so that the ID read of the restart is made on page 0.
                self.restarts += 1;
                if !sensor::printer_supply_high() {
                    say!("S{}: page 0 before the restart: {}", self.sensor_index, RESULT_NAMES[(sensor::reg_write(0x42, 0xfd, 0x00) & 3) as usize]);
                }
                self.sensor_start(self.sensor_index);
            } else {
                let mut values = Line::<27>::new();
                let _ = write!(values, "B00C={:08X}", capture::status());
                self.fail("SENSOR SENDS NO FRAMES", values.as_str());
            }
        }
    }
}

#[unsafe(no_mangle)]
pub extern "C" fn main() -> i32 {
    unsafe {
        if sys::apx_uart_init(115_200, 6, -1) == 0 {
            sys::apx_uart_console_enable(1);
        }
    }
    apx::println!("PREVIEW-RS: main");
    flush_uart();
    unsafe { sys::apx_usb_init() };
    apx::println!("PREVIEW-RS: usb up");
    flush_uart();
    unsafe { sys::apx_buttons_init() };
    display::init();
    let end = ticks().wrapping_add(3 * TICKS_PER_S);
    while display::status() != State::Ready {
        poll();
        if display::status() == State::Error {
            apx::println!("display init failed");
            break;
        }
        if hw::expired(end) {
            apx::println!("display init timed out");
            break;
        }
    }
    apx::println!("PREVIEW-RS: display {}", if display::status() == State::Ready { "ready" } else { "NOT ready" });
    flush_uart();
    // The panel's own line order (MADCTL 00) and every frame started at the TE event.
    let rotation_set = display::set_panel_order();
    let te_set = display::set_te_sync(true);

    let mut p = Preview {
        state: IDLE,
        sensor_index: 0,
        restarts: 0,
        armed: -1,
        pending: -1,
        shown: false,
        armed_since: 0,
        started_at: 0,
        frames: 0,
        frames_total: 0,
        late_arms: 0,
        capture_errors: 0,
        last_error_status: 0,
        fps_window_start: 0,
        fps_window_frames: 0,
        fps_tenths: 0,
        snapshot_wanted: false,
        text: [const { Line::new() }; 15],
        tint_v: 128,
        tint_u: 128,
    };
    {
        let e = sensor::snapshot();
        say!(
            "preview-rs build {}: entry 8868={:08x} 8348={:08x} 8850={:08x} 884c={:08x} 800c={:04x} 804c={:04x} PB level {:04x} dir {:04x}",
            apx::BUILD_ID, e[0], e[1], e[2], e[4], e[10], e[11], e[19], e[20]
        );
        say!(
            "frame buffers {:08x} {:08x}, {} bytes each; copy for fetch_frame.py at {:08x}",
            frame_ptr(0) as u32, frame_ptr(1) as u32, FRAME_BYTES, unsafe { (*&raw const SNAPSHOT_FRAME).0.as_ptr() } as u32
        );
        if !sensor::printer_supply_high() {
            log_capture_registers("entry");
        }
        let te = display::te_info();
        say!(
            "screen: panel order {}, TE sync {}, TE period {} ticks of 1/32768 s{}",
            if rotation_set { "set" } else { "NOT SET" }, if te_set { "on" } else { "NOT SET" }, te.period_ticks,
            if te.period_ticks != 0 { "" } else { " (NO TE EVENT SEEN: frames will go out unsynchronised)" }
        );
    }
    p.sensor_start(0);

    // POWER held 3 s powers off (the key that started us must be released first).
    let (mut power_since, mut last_state) = (0u32, 0u32);
    let (mut armed_power, mut holding) = (false, false);
    loop {
        poll();
        p.poll();
        let mut keys: sys::apx_buttons_info = unsafe { core::mem::zeroed() };
        unsafe { sys::apx_buttons_get_info(&mut keys) };
        let power = keys.state & sys::apx_button_APX_BUTTON_POWER != 0;
        if !power {
            armed_power = true;
            holding = false;
        } else if armed_power {
            if !holding {
                holding = true;
                power_since = hw::ms_now();
            } else if hw::ms_now().wrapping_sub(power_since) >= POWER_OFF_MS {
                apx::println!("power off requested");
                unsafe {
                    sys::apx_display_backlight(0); // at once: the SDK then waits for the key to be released
                    sys::apx_power_off(); // stops the capture (apx_camera_shutdown), returns only on failure
                    sys::apx_display_backlight(1);
                }
                holding = false;
                armed_power = false;
            }
        }
        let pressed = keys.state & !last_state;
        last_state = keys.state;
        if pressed & (sys::apx_button_APX_BUTTON_SHUTTER | sys::apx_button_APX_BUTTON_MODE) != 0 {
            p.restarts = 0;
            let next = if p.state == ABORTED { p.sensor_index } else { p.sensor_index ^ 1 };
            p.sensor_start(next);
        } else if pressed & sys::apx_button_APX_BUTTON_EXIT != 0 {
            if p.state == RUNNING {
                p.snapshot_wanted = true;
                apx::println!("BACK: the next frame will be kept for fetch_frame.py");
            }
        } else if pressed & sys::apx_button_APX_BUTTON_UP != 0 {
            print_report_again();
        } else if pressed & sys::apx_button_APX_BUTTON_DOWN != 0 {
            p.status_line();
        }
    }
}

#[panic_handler]
fn panic(info: &core::panic::PanicInfo) -> ! {
    apx::println!("PREVIEW-RS PANIC: {info}");
    flush_uart();
    loop {
        unsafe {
            sys::apx_debug_poll();
            sys::apx_maintenance();
        }
    }
}
