//! Pocket Dimensional 1000 on the Vision Print Camera 211646: Julien Dorra's photographic hunt (github.com/juliendorra/
//! pocket-dimensional-1000), played on the camera itself.
//!
//! Aim the camera at detail (foliage, fabric, sharp edges). The viewfinder shows the scene in false blue, the dimensional resonance
//! of the square under the reticle and two detail analysers, across the columns (bottom) and down the rows (right); a pulse quickens as the resonance rises. When the patch is rich
//! enough the HUD turns green, PRESENCE DETECTED, with a beating contact sound. Press SHUTTER (or PRINT): the camera takes a 640 x 480
//! photograph, a being of one of six families grows between its real edges (only on paper, never on the screen) and a dimensional
//! receipt comes out of the printer with its four readings.
//!
//! Keys: SHUTTER  capture and develop (only with a presence), then PRINT prints the receipt, any other key drops it      M  English / French      M held 1 s  sound on / off
//!       BACK held 1 s  the other lens (front / selfie), forgetting the places seen        POWER held 3 s  off
//!
//! The game (`pd1000-core`) is the original C ported to Rust and checked against it output for output (`check/`). The camera side is
//! photo-print's, run on the camera on 2026-12-21: its sensor, capture and printer C files are linked unchanged (`hw`), and this file
//! repeats its main.c's sequences around them. Nothing here touches the flash or the memory card.
#![no_std]

#[allow(non_camel_case_types, non_upper_case_globals, non_snake_case, dead_code, clippy::all)]
mod hw {
    include!("hw_sys.rs");
}

use apx::display::raw::{self as display, State};
use apx::{println, sys};
use core::mem::MaybeUninit;
use pd1000_core::{hunt::Engine, lcd, receipt, sound};

// ------------------------------------------------------------------------------------------------------------------ constants
const TICKS_PER_S: u32 = 32768;
const W: usize = 320;
const H: usize = 240;
const PITCH: usize = 320;
const FRAME_BYTES: usize = PITCH * H * 3 / 2;
const PANEL_W: usize = 240;
const PANEL_H: usize = 320;
const PANEL_PITCH: usize = 256;
const PANEL_BYTES: usize = PANEL_PITCH * PANEL_H * 3 / 2;
const PHOTO_W: usize = 640;
const PHOTO_H: usize = 480;
const PHOTO_BYTES: usize = PHOTO_W * PHOTO_H * 3 / 2;
const TICKET_BYTES: usize = receipt::DOTS * receipt::LINES;
const FRAME_TIMEOUT_TICKS: u32 = TICKS_PER_S; // photo-print: the SDK gives a frame one second
const PHOTO_TIMEOUT_TICKS: u32 = 3 * TICKS_PER_S / 2; // photo-print
const AUTO_RESTARTS: u32 = 2; // photo-print
const POWER_OFF_MS: u32 = 3000;
const HOLD_MS: u32 = 1000;
// The reticle is fixed at the centre: the player turns the camera, guided by the two analysers (owner, 2026-12-21). The game's
// camera ports fix its column; this camera's first version also moved its row with UP / DOWN, which the owner found of no use.
const RETICLE_X: i32 = 160;
const RETICLE_Y: i32 = 120;
// Not in the game (owner, 2026-12-21: "the detection is too easy"): the game's scan saturates on any texture, so a presence also
// needs the spot to stand out, the reticle's analyser bins at least STANDOUT percent of the others' mean on both axes, held for
// LOCK_MS (the corner gauge fills; it drains twice as fast). Starting values, to be tuned on the camera from the once-a-second log.
const STANDOUT: i32 = 180;
const LOCK_MS: i32 = 1000;
const VOLUME: u32 = 70; // the DOOM port's speaker level

const _: () = assert!(receipt::LINES as u32 <= hw::PST_PRINT_LINES_MAX && receipt::DOTS as u32 == hw::PST_DOTS);

// ------------------------------------------------------------------------------------------------------------------ buffers
#[repr(C, align(32))]
struct Frames([[u8; FRAME_BYTES]; 2]);
#[repr(C, align(32))]
struct Panel([u8; PANEL_BYTES]);
#[repr(C, align(32))]
struct Rgb([u16; W * H]);
#[repr(C, align(32))]
struct Scene([u8; W * H]);
#[repr(C, align(32))]
struct Ticket([u8; TICKET_BYTES]);
#[repr(C, align(32))]
struct Pcm([i16; sound::SAMPLES]);
#[repr(C, align(32))]
struct Photo([u8; PHOTO_BYTES]);

// EXTRA_RAM (NOLOAD): the two capture destinations and the frame sent to the panel, as photo-print.
#[unsafe(link_section = ".screen_buffer.frames")]
static mut FRAMES: Frames = Frames([[0; FRAME_BYTES]; 2]);
#[unsafe(link_section = ".screen_buffer.panel")]
static mut PANEL: Panel = Panel([0; PANEL_BYTES]);
// The codec bank (NOLOAD, claimed through .jpeg_buffer): the viewfinder picture, the frozen scene, the receipt, the sound.
#[unsafe(link_section = ".jpeg_buffer.rgb")]
static mut RGB: Rgb = Rgb([0; W * H]);
#[unsafe(link_section = ".jpeg_buffer.scene")]
static mut SCENE: Scene = Scene([0; W * H]);
#[unsafe(link_section = ".jpeg_buffer.ticket")]
static mut TICKET: Ticket = Ticket([0; TICKET_BYTES]);
#[unsafe(link_section = ".jpeg_buffer.pcm")]
static mut PCM: Pcm = Pcm([0; sound::SAMPLES]);
// The application window (NOLOAD): the 640 x 480 photograph, as photo-print.
#[unsafe(link_section = ".large_buffer")]
static mut PHOTO: Photo = Photo([0; PHOTO_BYTES]);

static mut ENGINE: Engine = Engine::new();
static mut JOB: MaybeUninit<hw::pst_job> = MaybeUninit::zeroed();

fn frame_ptr(n: usize) -> *mut u8 {
    unsafe { (*&raw mut FRAMES).0[n].as_mut_ptr() }
}
fn rgb() -> &'static mut [u16; W * H] {
    unsafe { &mut (*&raw mut RGB).0 }
}
fn scene() -> &'static mut [u8; W * H] {
    unsafe { &mut (*&raw mut SCENE).0 }
}
fn engine() -> &'static mut Engine {
    unsafe { &mut *&raw mut ENGINE }
}

// ------------------------------------------------------------------------------------------------------------------ time, polling
fn ticks() -> u32 {
    unsafe { sys::apx_ticks() }
}
fn ms_now() -> u32 {
    let t = ticks();
    (t >> 12) * 125 + (((t & 4095) * 125) >> 12)
}
fn expired(deadline: u32) -> bool {
    ticks().wrapping_sub(deadline) as i32 >= 0
}
/// photo-print's poll: the USB debug link, the keys, the screen DMA, the watchdog (and the UART and speaker, inside apx_maintenance).
fn poll() {
    unsafe {
        sys::apx_debug_poll();
        // The key ladder's conversion takes several polls (start, settle, read) and expires 5 ms after it starts; the game's
        // frame keeps the CPU busy longer than that between polls, so each poll here runs one conversion to its end (at most
        // about 120 us: four ticks of the 32768 Hz counter).
        let t0 = sys::apx_ticks();
        loop {
            sys::apx_buttons_poll();
            if sys::apx_ticks().wrapping_sub(t0) >= 4 {
                break;
            }
        }
        sys::apx_display_poll();
        sys::apx_maintenance();
    }
}
fn wait_ms(ms: u32) {
    let end = ms_now().wrapping_add(ms);
    while (ms_now().wrapping_sub(end) as i32) < 0 {
        poll();
    }
}
fn flush_uart() {
    apx::console::flush();
}

// ------------------------------------------------------------------------------------------------------------------ the screen
// The 320 x 240 RGB565 picture (lcd.h's grid) into the panel's own order (MADCTL 00, 240 x 320, pitch 256) as the game's 211646 port
// does it (survey.c `show`, and web/panel.js simulates it): picture (x, y) is panel line 319 - x, column y; one V,U pair per 2 x 2.
const fn expand(i: usize, max: usize) -> i32 {
    (i * 255 / max) as i32
}
// survey.c's arithmetic, tabulated (the CPU multiplies through a peripheral, one call per product): for each 5- or 6-bit field
// its 8-bit value and its weighted share of the luma, 77 R + 150 G + 29 B.
static R8: [i32; 32] = {
    let mut t = [0; 32];
    let mut i = 0;
    while i < 32 {
        t[i] = expand(i, 31);
        i += 1;
    }
    t
};
static B8: [i32; 32] = R8;
static LR: [i32; 32] = {
    let mut t = [0; 32];
    let mut i = 0;
    while i < 32 {
        t[i] = 77 * expand(i, 31);
        i += 1;
    }
    t
};
static LG: [i32; 64] = {
    let mut t = [0; 64];
    let mut i = 0;
    while i < 64 {
        t[i] = 150 * expand(i, 63);
        i += 1;
    }
    t
};
static LB: [i32; 32] = {
    let mut t = [0; 32];
    let mut i = 0;
    while i < 32 {
        t[i] = 29 * expand(i, 31);
        i += 1;
    }
    t
};
/// The chroma bytes for a sum of four differences d = red - luma (or blue - luma), -1020..=1020: 128 + d * k / 1024, clamped.
const fn chroma_table(k: i32) -> [u8; 2041] {
    let mut t = [0u8; 2041];
    let mut i = 0;
    while i < 2041 {
        let v = 128 + (i as i32 - 1020) * k / 1024;
        t[i] = if v < 0 { 0 } else if v > 255 { 255 } else { v as u8 };
        i += 1;
    }
    t
}
static CV: [u8; 2041] = chroma_table(182);
static CU: [u8; 2041] = chroma_table(144);

fn display_idle() {
    let end = ticks().wrapping_add(TICKS_PER_S / 2);
    while display::status() == State::Busy && !expired(end) {
        poll();
    }
}

fn present() -> bool {
    display_idle();
    if display::status() != State::Ready {
        return false;
    }
    let src = rgb();
    let panel = unsafe { &mut (*&raw mut PANEL).0 };
    let plane = PANEL_PITCH * PANEL_H;
    let mut y = 0;
    while y < H {
        let mut x = 0;
        while x < W {
            let (mut red, mut blue, mut lum) = (0i32, 0i32, 0i32);
            for j in 0..2 {
                for i in 0..2 {
                    let p = src[(y + j) * W + x + i] as usize;
                    let (r, g, b) = (p >> 11, (p >> 5) & 63, p & 31);
                    let v = (LR[r] + LG[g] + LB[b] + 128) >> 8;
                    panel[(W - 1 - x - i) * PANEL_PITCH + y + j] = v as u8;
                    red += R8[r];
                    blue += B8[b];
                    lum += v;
                }
            }
            let k = plane + (W / 2 - 1 - x / 2) * PANEL_PITCH + y;
            panel[k] = CV[(red - lum + 1020) as usize];
            panel[k + 1] = CU[(blue - lum + 1020) as usize];
            x += 2;
        }
        y += 2;
        if y % 16 == 0 {
            poll(); // survey.c polls the keys while it converts
        }
    }
    unsafe { display::blit_nv21(0, 0, PANEL_W as u32, PANEL_H as u32, panel.as_ptr(), panel.as_ptr().add(plane), PANEL_PITCH as u32) }
}

/// A message screen in the HUD's colours: lines centred, the first in the HUD's bright ink.
fn message(lines: &[&str], green: bool) {
    let d = rgb();
    d.fill(0x0044);
    let n = lines.len() as i32;
    let mut y = 120 - n * 13;
    for (i, s) in lines.iter().enumerate() {
        let x = (320 - s.len() as i32 * 12) / 2;
        let ink = if i == 0 { if green { 0xbfe9 } else { 0xffff } } else { 0x5fff };
        lcd::label(d, x, y, s, ink);
        y += 26;
    }
    present();
    display_idle();
}

/// A band over the current viewfinder picture (the frozen frame while the photograph is being developed and printed).
fn banner(top: &str, bottom: &str) {
    let d = rgb();
    lcd::fill(d, 0, 0, 320, 30, 0x0044);
    lcd::label(d, (320 - top.len() as i32 * 12) / 2, 8, top, 0xbfe9);
    if !bottom.is_empty() {
        lcd::fill(d, 0, 210, 320, 30, 0x0044);
        lcd::label(d, (320 - bottom.len() as i32 * 12) / 2, 218, bottom, 0xffff);
    }
    present();
    display_idle();
}

// ------------------------------------------------------------------------------------------------------------------ sound
static mut SOUND_READY: bool = false;
static mut SOUND_ON: bool = true;

fn play(cue: u32, level: u32) {
    unsafe {
        if !SOUND_READY || !SOUND_ON {
            return;
        }
        // The browser stops the voice that is playing before starting the next (playBuffer).
        sys::apx_audio_stop();
        let pcm = &mut (*&raw mut PCM).0;
        let n = sound::render(pcm, cue, level);
        let r = sys::apx_audio_play(pcm.as_ptr(), n * 2, sound::RATE);
        if r != 0 {
            println!("PD1000: sound {} refused ({})", cue, r);
        }
    }
}
fn sound_quiet() {
    unsafe {
        if SOUND_READY {
            sys::apx_audio_stop();
        }
    }
}
fn sound_wait(max_ms: u32) {
    let end = ms_now().wrapping_add(max_ms);
    loop {
        let mut info: sys::apx_audio_info = unsafe { core::mem::zeroed() };
        unsafe { sys::apx_audio_get_info(&mut info) };
        let busy = info.state == sys::apx_audio_state_APX_AUDIO_PLAYING || info.state == sys::apx_audio_state_APX_AUDIO_DRAINING;
        if !busy || (ms_now().wrapping_sub(end) as i32) >= 0 {
            return;
        }
        poll();
    }
}

// ------------------------------------------------------------------------------------------------------------------ the camera
// photo-print's main.c, call for call: the same C functions (sensor_stock.c, capture_stock.c) in the same order.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum CamState {
    Idle,
    Running,
    Failed,
    Aborted,
    Frozen,
}

struct Camera {
    state: CamState,
    lens: u32,
    armed: i32,
    pending: i32,
    armed_since: u32,
    started_at: u32,
    frames: u32,
    restarts: u32,
    errors: u32,
}

const RESULT_NAMES: [&str; 4] = ["ack", "NACK", "TIMEOUT", "-"];

impl Camera {
    fn frame_prepare(&self, n: usize) {
        unsafe {
            sys::apx_dma_clean(frame_ptr(n) as *const _, FRAME_BYTES);
            sys::apx_dma_invalidate(frame_ptr(n) as *mut _, FRAME_BYTES);
        }
    }
    fn frame_free(&self, n: usize) -> bool {
        self.pending != n as i32
    }
    /// photo-print's capture_stop: the first steps of the stock sensor switch, and what stock does before a print.
    fn stop(&mut self) {
        unsafe {
            hw::cap_gate_on();
            hw::cap_disable();
            hw::cap_scaled_off();
        }
        self.armed = -1;
        self.pending = -1;
    }
    /// photo-print's sensor_start (preview's): the stock sensor switch 0x02049570 for one sensor. Returns whether it is running.
    fn start(&mut self, index: u32) -> bool {
        self.lens = index;
        if unsafe { hw::stk_printer_supply_high() } != 0 {
            self.state = CamState::Aborted;
            println!("PD1000: ABORT: PB6 (print head supply) reads high; sensors not touched");
            return false;
        }
        println!("PD1000: sensor {} start", index);
        self.stop();
        let mut first_stop: hw::stk_phase = unsafe { core::mem::zeroed() };
        let mut reads: [hw::stk_id_read; 4] = unsafe { core::mem::zeroed() };
        let (mut probed, mut matched) = (0usize, -1i32);
        let (mut table_result, mut table_pairs, mut orientation, mut effect) = (hw::STK_SKIPPED, 0u32, hw::STK_SKIPPED, hw::STK_SKIPPED);
        unsafe {
            hw::stk_select(index);
            hw::stk_bus_setup(&mut first_stop);
            while probed < 4 && matched < 0 {
                let p = &(*(&raw const hw::stk_profiles))[probed];
                hw::stk_id_read(p, &mut reads[probed]);
                let r = &reads[probed];
                if r.address_w.result as u32 == hw::STK_ACK
                    && r.address_r.result as u32 == hw::STK_ACK
                    && r.data.result as u32 != hw::STK_TIMEOUT
                    && r.data.result as u32 != hw::STK_SKIPPED
                    && r.value == p.id
                {
                    matched = probed as i32;
                }
                probed += 1;
            }
            if matched >= 0 && (*(&raw const hw::stk_profiles))[matched as usize].id == 0x39 {
                table_pairs = hw::stk_program_id39(&mut table_result);
                if table_result == hw::STK_ACK {
                    hw::stk_mclk_id39();
                    hw::stk_dvp_pins();
                    hw::cap_dvp_setup_id39();
                    self.frame_prepare(0);
                    self.frame_prepare(1);
                    hw::cap_scaled_start(frame_ptr(0), frame_ptr(0).add(PITCH * H), W as u32, H as u32, PITCH as u32);
                    orientation = hw::stk_orientation_id39(index);
                    sys::apx_delay_ms(400);
                    hw::cap_enable();
                    hw::cap_disable();
                    effect = hw::stk_effect_none_id39();
                    hw::cap_enable();
                    self.armed = 0;
                    self.armed_since = ticks();
                    self.started_at = self.armed_since;
                }
            }
        }
        if matched < 0 {
            println!("PD1000: sensor {}: no ID answered ({} profiles probed, first stop {})", index, probed, RESULT_NAMES[(first_stop.result & 3) as usize]);
            self.state = CamState::Failed;
            self.stop();
            return false;
        }
        if table_result != hw::STK_ACK {
            println!("PD1000: sensor {}: register table stopped at pair {}: {}", index, table_pairs, RESULT_NAMES[(table_result & 3) as usize]);
            self.state = CamState::Failed;
            self.stop();
            return false;
        }
        if orientation != hw::STK_ACK || effect != hw::STK_ACK {
            println!("PD1000: sensor {}: a write after the table was not acknowledged; going on", index);
        }
        println!("PD1000: sensor {} running ({} pairs)", index, table_pairs);
        self.state = CamState::Running;
        self.frames = 0;
        true
    }
    /// photo-print's live_resume: the capture block back at 320 x 240 and armed, the sensor untouched.
    fn resume(&mut self) {
        if self.state == CamState::Aborted {
            return;
        }
        if unsafe { hw::stk_printer_supply_high() } != 0 {
            println!("PD1000: live: PB6 reads high, capture not restarted");
            return;
        }
        self.stop();
        self.frame_prepare(0);
        self.frame_prepare(1);
        unsafe {
            hw::cap_scaled_start(frame_ptr(0), frame_ptr(0).add(PITCH * H), W as u32, H as u32, PITCH as u32);
            hw::cap_enable();
        }
        self.armed = 0;
        self.armed_since = ticks();
        self.started_at = self.armed_since;
        self.state = CamState::Running;
        self.restarts = 0;
        self.frames = 0;
    }
    /// photo-print's preview_poll, but the finished frame is handed to the game instead of the screen: returns it once.
    fn poll(&mut self) -> Option<usize> {
        if self.state != CamState::Running {
            return None;
        }
        let mut done_frame = None;
        if self.armed >= 0 {
            let status = unsafe { hw::cap_status() };
            if status & hw::CAP_STATUS_ERRORS != 0 {
                self.errors += 1;
                unsafe {
                    hw::cap_recover(status);
                    hw::cap_ack(status & hw::CAP_STATUS_ERRORS);
                }
                if self.errors <= 4 {
                    println!("PD1000: capture error event, b00c={:08x}", status);
                }
            }
            if status & hw::CAP_STATUS_SCALED_DONE != 0 && unsafe { hw::cap_armed() } == 0 {
                let done = self.armed as usize;
                let other = done ^ 1;
                unsafe { hw::cap_ack(status & !hw::CAP_STATUS_ERRORS) };
                if self.frame_free(other) {
                    unsafe { hw::cap_rearm(frame_ptr(other), frame_ptr(other).add(PITCH * H)) };
                    self.armed = other as i32;
                    self.armed_since = ticks();
                } else {
                    self.armed = -1;
                }
                unsafe { sys::apx_dma_invalidate(frame_ptr(done) as *mut _, FRAME_BYTES) };
                self.frames += 1;
                if self.frames == 1 {
                    println!("PD1000: sensor {}: first frame {} ms after capture on", self.lens, ticks().wrapping_sub(self.started_at) * 1000 / TICKS_PER_S);
                }
                self.pending = done as i32;
                done_frame = Some(done);
            }
        }
        if self.armed < 0 {
            for n in 0..2 {
                if self.armed < 0 && self.frame_free(n) && self.pending != n as i32 {
                    unsafe { hw::cap_rearm(frame_ptr(n), frame_ptr(n).add(PITCH * H)) };
                    self.armed = n as i32;
                    self.armed_since = ticks();
                }
            }
        }
        if self.armed >= 0 && ticks().wrapping_sub(self.armed_since) >= FRAME_TIMEOUT_TICKS {
            if self.restarts < AUTO_RESTARTS {
                self.restarts += 1;
                println!("PD1000: sensor {}: no frame for 1 s after {} frames (automatic restart {} of {})", self.lens, self.frames, self.restarts, AUTO_RESTARTS);
                // photo-print (preview's, not stock): page 0 first, then the start again
                if unsafe { hw::stk_printer_supply_high() } == 0 {
                    unsafe { hw::stk_reg_write(0x42, 0xfd, 0x00) };
                }
                let lens = self.lens;
                let restarts = self.restarts;
                self.start(lens);
                self.restarts = restarts;
            } else {
                println!("PD1000: sensor {}: no frame, restarts used: giving up", self.lens);
                self.state = CamState::Failed;
                self.stop();
            }
        }
        done_frame
    }
    /// The game is done with frame n: it may be filled again.
    fn release(&mut self, n: usize) {
        self.frame_prepare(n);
        if self.pending == n as i32 {
            self.pending = -1;
        }
    }
    /// One complete scaled frame (photo-print's photo_wait_frame).
    fn wait_frame(&mut self) -> bool {
        let from = ticks();
        let end = from.wrapping_add(PHOTO_TIMEOUT_TICKS);
        while !expired(end) {
            poll();
            let status = unsafe { hw::cap_status() };
            if status & hw::CAP_STATUS_ERRORS != 0 {
                self.errors += 1;
                unsafe {
                    hw::cap_recover(status);
                    hw::cap_ack(status & hw::CAP_STATUS_ERRORS);
                }
            }
            if status & hw::CAP_STATUS_SCALED_DONE != 0 && unsafe { hw::cap_armed() } == 0 {
                unsafe { hw::cap_ack(status & !hw::CAP_STATUS_ERRORS) };
                return true;
            }
        }
        false
    }
    /// photo-print's take_photo: the scaler at the full 640 x 480, two frames, the second kept, capture stopped.
    fn take_photo(&mut self) -> bool {
        display_idle();
        self.stop();
        let photo = unsafe { (*&raw mut PHOTO).0.as_mut_ptr() };
        unsafe {
            sys::apx_dma_clean(photo as *const _, PHOTO_BYTES);
            sys::apx_dma_invalidate(photo as *mut _, PHOTO_BYTES);
            hw::cap_scaled_start(photo, photo.add(PHOTO_W * PHOTO_H), PHOTO_W as u32, PHOTO_H as u32, PHOTO_W as u32);
            hw::cap_enable();
        }
        let mut ok = self.wait_frame();
        if ok {
            unsafe { hw::cap_rearm(photo, photo.add(PHOTO_W * PHOTO_H)) };
            ok = self.wait_frame();
        }
        self.stop(); // stock 0x0202feb0(0): nothing writes into RAM from here on
        unsafe { sys::apx_dma_invalidate(photo as *mut _, PHOTO_BYTES) };
        if !ok {
            println!("PD1000: photo: no frame came, b00c={:08x}", unsafe { hw::cap_status() });
        }
        self.state = CamState::Frozen;
        ok
    }
}

// ------------------------------------------------------------------------------------------------------------------ the game
struct Game {
    fr: bool,
    resonance: u32,
    band: u32,
    lock: i32,
    last_frame: u32,
    next_log: u32,
    next_pulse: u32,
    next_contact: u32,
    serial: u32,
    runs: u32,
    printer_ok: bool,
}

impl Game {
    /// One live frame: the game's `frame()` (web/game.js): scan, sound cues, viewfinder.
    fn frame(&mut self, cam: &mut Camera, n: usize) {
        let luma = unsafe { core::slice::from_raw_parts(frame_ptr(n) as *const u8, W * H) };
        scene().copy_from_slice(luma);
        cam.release(n);
        let scanned = pd1000_core::hunt::scan(scene(), PITCH, RETICLE_X, RETICLE_Y);
        let pr = lcd::Profiles::measure(scene(), RETICLE_X, RETICLE_Y);
        let (sc, sr) = pr.standout(RETICLE_X, RETICLE_Y);
        let now = ms_now();
        // the lock: the game's own test (a band) and both axes standing out, held LOCK_MS
        let dt = (now.wrapping_sub(self.last_frame) as i32).clamp(0, 250);
        self.last_frame = now;
        let standing = scanned >> 8 != 0 && sc.min(sr) >= STANDOUT;
        self.lock = if standing { (self.lock + dt).min(LOCK_MS) } else { (self.lock - 2 * dt).max(0) };
        let next = if standing && self.lock >= LOCK_MS { scanned >> 8 } else { 0 };
        // what is shown and heard: the game's strength scaled by how far the spot stands out (full at STANDOUT)
        let stand = ((sc.min(sr) - 100) * 100 / (STANDOUT - 100)).clamp(0, 100) as u32;
        self.resonance = (scanned & 255) * stand / 100;
        let code = self.resonance | (next << 8);
        if (now.wrapping_sub(self.next_log) as i32) >= 0 {
            self.next_log = now.wrapping_add(1000);
            println!("PD1000: scan {} band {}, stands out cols {}% rows {}%, lock {} ms, shown {}%", scanned & 255, scanned >> 8, sc, sr, self.lock, self.resonance);
        }
        // scanSound(): the contact beat when a presence appears, otherwise a pulse that quickens with the resonance
        if next != 0 && self.band == 0 && (now.wrapping_sub(self.next_contact) as i32) >= 0 {
            play(sound::CONTACT, self.resonance);
            self.next_contact = now.wrapping_add(1100);
            self.next_pulse = now.wrapping_add(1050);
        } else if (now.wrapping_sub(self.next_pulse) as i32) >= 0 && self.resonance > 3 {
            play(sound::PULSE, self.resonance);
            self.next_pulse = now.wrapping_add(1750 - 12 * self.resonance);
        }
        self.band = next;
        LCD.with(|l| {
            l.draw(rgb(), scene(), RETICLE_X, RETICLE_Y, code, self.fr);
            l.draw_side(rgb(), &pr, RETICLE_X, RETICLE_Y, code, standing, self.lock * 1000 / LOCK_MS);
        });
        present();
    }

    fn t<'a>(&self, en: &'a str, fr: &'a str) -> &'a str {
        if self.fr { fr } else { en }
    }

    /// The shot: the browser's `shoot()` on the camera. The scene that showed the presence gives the readings; the photograph,
    /// taken just after, is developed (encounter at 640 x 480, the browser's scale 2) and printed with them.
    fn shoot(&mut self, cam: &mut Camera) {
        let band = self.band as i32;
        let (edges, sum, squares) = receipt::measure(scene(), RETICLE_X, RETICLE_Y);
        play(sound::SHUTTER, self.resonance);
        banner(self.t("CAPTURE", "CAPTURE"), "");
        let have_photo = cam.take_photo();
        banner(self.t("DEVELOPING...", "D@VELOPPEMENT..."), "");
        let photo = unsafe { &mut (&mut (*&raw mut PHOTO).0)[..PHOTO_W * PHOTO_H] };
        let t0 = ticks();
        let mut links = if have_photo { engine().encounter(photo, 2, RETICLE_X, RETICLE_Y, band) } else { 0 };
        let mut scale = 2;
        if links == 0 {
            // The photograph came later than the scene; if the camera moved and nothing anchors there, develop the scene itself
            // (the game's camera ports do it at 320 x 240) and print it at 640 x 480.
            let s = scene();
            for y in 0..PHOTO_H {
                for x in 0..PHOTO_W {
                    photo[y * PHOTO_W + x] = s[(y / 2) * W + x / 2];
                }
            }
            links = engine().encounter(&mut photo[..], 2, RETICLE_X, RETICLE_Y, band);
            scale = 1;
        }
        let develop_ms = ticks().wrapping_sub(t0) * 1000 / TICKS_PER_S;
        let form = engine().morphology();
        let returned = engine().matched();
        if links == 0 {
            println!("PD1000: no signal in the photograph (band {}, developed in {} ms)", band, develop_ms);
            message(&[self.t("NO SIGNAL", "AUCUN SIGNAL"), self.t("NOTHING TO PRINT", "RIEN A IMPRIMER")], false);
            wait_ms(1500);
            cam.resume();
            return;
        }
        let r = receipt::readings(edges, sum, squares, links);
        self.serial += 1;
        println!(
            "PD1000: shot {}: band {}, form {}, {} links{}, {} (photo {}), developed in {} ms; tether {} drift {} pulse {} planes {}",
            self.serial,
            band,
            form,
            links,
            if returned != 0 { ", a place seen before" } else { "" },
            if scale == 2 { "photograph" } else { "scene" },
            if have_photo { "ok" } else { "missing" },
            develop_ms,
            r.anchor,
            r.drift,
            r.pulse,
            r.planes
        );
        let ticket = unsafe { &mut (*&raw mut TICKET).0 };
        receipt::compose(ticket, photo, &r, self.serial, self.fr);
        // The receipt is ready: its readings are shown and PRINT prints it; any other key, or a minute, drops it (owner, 2026-12-21:
        // printing at every shot wasted paper).
        if self.offer(&r) {
            let outcome = self.print(ticket);
            self.result(outcome);
        } else {
            println!("PD1000: shot {}: not printed", self.serial);
        }
        cam.resume();
    }

    /// photo-print's run_once for a print: the job through its unchanged print path, then the stock 80-line feed.
    fn print(&mut self, ticket: &[u8]) -> Option<hw::pst_outcome> {
        if !self.printer_ok {
            println!("PD1000: printer not ready: nothing printed");
            return None;
        }
        let mut info: hw::pst_buffer_info = unsafe { core::mem::zeroed() };
        unsafe { hw::pst_buffer_figures(ticket.as_ptr(), receipt::LINES as u32, &mut info) };
        println!("PD1000: receipt {} lines, {}% of dot-passes heated (limit {}%)", receipt::LINES, info.heated_percent, hw::PST_HEAT_PERCENT_MAX);
        banner(self.t("PRINTING...", "IMPRESSION..."), self.t("TEAR OFF WHEN IT STOPS", "D@CHIRER A LA FIN"));
        sound_wait(400); // the shutter sound ends, then the speaker is stopped: nothing of it runs while PB6 is on
        sound_quiet();
        display_idle(); // no screen transfer during the job
        println!("PD1000: print {} now; UART silent until it ends", self.runs + 1);
        flush_uart();
        let job = unsafe { (*&raw mut JOB).assume_init_mut() };
        unsafe { hw::pst_job(job, ticket.as_ptr(), receipt::LINES as u32, hw::PST_POST_FEED_LINES) };
        self.runs += 1;
        println!(
            "PD1000: print {}: {}; printed {}/{}, fed {}; {} strobes, longest {} units; PB6 on {} ms; thermistor at start {} (band {}), lines {}..{}; paper {}",
            self.runs,
            unsafe { core::ffi::CStr::from_ptr(*(&raw const hw::pst_outcome_name).cast::<*const core::ffi::c_char>().add(job.outcome as usize)) }.to_str().unwrap_or("?"),
            job.lines_printed,
            job.lines_asked,
            job.lines_fed,
            job.strobes,
            job.strobe_units_max,
            job.t_off.wrapping_sub(job.t_on) * 1000 / TICKS_PER_S,
            job.therm_on,
            job.band_on,
            job.therm_line_min,
            job.therm_line_max,
            job.paper_on
        );
        Some(job.outcome)
    }

    /// After the shot: the readings on the screen (they are not the being) and how the print went.
    /// The readings of a developed shot and the offer to print it: true when PRINT is pressed.
    fn offer(&mut self, r: &receipt::Readings) -> bool {
        let fr = self.fr;
        let mut lines: [[u8; 26]; 5] = [[b' '; 26]; 5];
        let mut lens = [0usize; 5];
        let mut put = |i: usize, s: &str, v: &[u8]| {
            let mut n = 0;
            for b in s.bytes().chain(v.iter().copied()) {
                if n < 26 {
                    lines[i][n] = b;
                    n += 1;
                }
            }
            lens[i] = n;
        };
        let mut buf = [0u8; 16];
        let n = fmt_tenths(&mut buf, r.anchor as i32, false, fr, "%");
        put(0, if fr { "ANCRAGE " } else { "TETHER " }, &buf[..n]);
        let n = fmt_tenths(&mut buf, r.drift, true, fr, "S");
        put(1, if fr { "D@RIVE " } else { "DRIFT " }, &buf[..n]);
        let n = fmt_tenths(&mut buf, r.pulse as i32, false, fr, "HZ");
        put(2, if fr { "POULS " } else { "PULSE " }, &buf[..n]);
        let mut pl = [0u8; 4];
        let mut k = 0;
        let mut v = r.planes;
        let mut digits = [0u8; 4];
        loop {
            digits[k] = b'0' + (v % 10) as u8;
            k += 1;
            v /= 10;
            if v == 0 || k == 4 {
                break;
            }
        }
        for (i, d) in digits[..k].iter().rev().enumerate() {
            pl[i] = *d;
        }
        put(3, if fr { "UBIQUIT@ " } else { "UBIQUITY " }, &pl[..k]);
        put(4, receipt::echo(r, fr), b"");
        let text = |i: usize| core::str::from_utf8(&lines[i][..lens[i]]).unwrap_or("");
        message(
            &[
                self.t("SIGNAL CAPTURED", "SIGNAL CAPTUR@"),
                text(0),
                text(1),
                text(2),
                text(3),
                text(4),
                self.t("PRESS PRINT TO PRINT", "PRINT POUR IMPRIMER"),
                self.t("ANY OTHER KEY TO DROP", "AUTRE TOUCHE ABANDONNE"),
            ],
            true,
        );
        let end = ms_now().wrapping_add(60_000);
        key_events();
        while (ms_now().wrapping_sub(end) as i32) < 0 {
            poll();
            let pressed = key_events().0;
            if pressed != 0 {
                return pressed & K_PRINT != 0;
            }
        }
        false
    }

    /// After a print: how it went, until a key or 3 s.
    fn result(&mut self, outcome: Option<hw::pst_outcome>) {
        let (head, ok): (&str, bool) = match outcome {
            None => (self.t("PRINTER NOT READY", "IMPRIMANTE INDISPONIBLE"), false),
            Some(o) if o == hw::pst_outcome_PST_DONE => (self.t("PRINT COMPLETE", "TIRAGE TERMIN@"), true),
            Some(o) if o == hw::pst_outcome_PST_PAPER_OUT || o == hw::pst_outcome_PST_REFUSED_NO_PAPER => (self.t("NO PAPER", "PLUS DE PAPIER"), false),
            Some(o) if o == hw::pst_outcome_PST_REFUSED_HOT || o == hw::pst_outcome_PST_STOPPED_HOT => (self.t("TOO HOT", "TROP CHAUD"), false),
            Some(o) if o == hw::pst_outcome_PST_REFUSED_BUFFER => (self.t("TOO DARK TO PRINT", "TROP SOMBRE"), false),
            Some(_) => (self.t("PRINT ERROR", "ERREUR IMPRESSION"), false),
        };
        message(&[head], ok);
        let end = ms_now().wrapping_add(3000);
        key_events();
        while (ms_now().wrapping_sub(end) as i32) < 0 {
            poll();
            if key_events().0 != 0 {
                break;
            }
        }
    }
}

/// One reading's value as the browser writes it: one decimal, a comma in French, a sign for the drift.
fn fmt_tenths(out: &mut [u8; 16], tenths: i32, signed: bool, fr: bool, unit: &str) -> usize {
    let mut n = 0;
    let mut push = |b: u8, out: &mut [u8; 16]| {
        if n < 16 {
            out[n] = b;
            n += 1;
        }
    };
    if signed && tenths != 0 {
        push(if tenths < 0 { b'-' } else { b'+' }, out);
    }
    let v = tenths.unsigned_abs();
    let mut digits = [0u8; 10];
    let (mut k, mut w) = (0, v / 10);
    loop {
        digits[k] = b'0' + (w % 10) as u8;
        k += 1;
        w /= 10;
        if w == 0 {
            break;
        }
    }
    while k > 0 {
        k -= 1;
        push(digits[k], out);
    }
    push(if fr { b',' } else { b'.' }, out);
    push(b'0' + (v % 10) as u8, out);
    push(b' ', out);
    for b in unit.bytes() {
        push(b, out);
    }
    n
}

/// The viewfinder renderer, built once (its palette table), kept out of the stack.
struct LcdCell(core::cell::UnsafeCell<MaybeUninit<lcd::Lcd>>, core::cell::UnsafeCell<bool>);
unsafe impl Sync for LcdCell {}
impl LcdCell {
    fn with<R>(&self, f: impl FnOnce(&lcd::Lcd) -> R) -> R {
        unsafe {
            if !*self.1.get() {
                (*self.0.get()).write(lcd::Lcd::new());
                *self.1.get() = true;
            }
            f((*self.0.get()).assume_init_ref())
        }
    }
}
static LCD: LcdCell = LcdCell(core::cell::UnsafeCell::new(MaybeUninit::uninit()), core::cell::UnsafeCell::new(false));

/// Drains the button driver's event queue: the keys pressed and the keys released since the last call.
fn key_events() -> (u32, u32) {
    let (mut pressed, mut released) = (0, 0);
    let mut ev: sys::apx_button_event = unsafe { core::mem::zeroed() };
    while unsafe { sys::apx_buttons_next(&mut ev) } != 0 {
        pressed |= ev.pressed;
        released |= ev.released;
    }
    (pressed, released)
}

fn keys_state() -> u32 {
    let mut info: sys::apx_buttons_info = unsafe { core::mem::zeroed() };
    unsafe { sys::apx_buttons_get_info(&mut info) };
    info.state
}

const K_SHUTTER: u32 = sys::apx_button_APX_BUTTON_SHUTTER;
const K_POWER: u32 = sys::apx_button_APX_BUTTON_POWER;
const K_M: u32 = sys::apx_button_APX_BUTTON_MODE;
const K_PRINT: u32 = sys::apx_button_APX_BUTTON_PRINT;
const K_BACK: u32 = sys::apx_button_APX_BUTTON_EXIT;

#[unsafe(no_mangle)]
pub extern "C" fn main() -> i32 {
    // photo-print's start: the printer pins as found first (reads only), then the SDK
    let mut found: hw::pst_snapshot = unsafe { core::mem::zeroed() };
    unsafe { hw::pst_snapshot(&mut found) };
    unsafe {
        if sys::apx_uart_init(115200, 6, -1) == 0 {
            sys::apx_uart_console_enable(1);
        }
    }
    println!("PD1000: Pocket Dimensional 1000, build {}", apx::BUILD_ID);
    flush_uart();
    unsafe {
        sys::apx_usb_init();
        sys::apx_buttons_init();
    }
    display::init();
    let end = ticks().wrapping_add(3 * TICKS_PER_S);
    while display::status() != State::Ready {
        poll();
        if display::status() == State::Error || expired(end) {
            println!("PD1000: display did not start");
            break;
        }
    }
    let order = display::set_panel_order();
    let te = display::set_te_sync(true);
    wait_ms(50);
    println!("PD1000: screen panel order {}, TE sync {}", if order { "set" } else { "NOT SET" }, if te { "on" } else { "NOT ON" });
    engine().set_service(poll);

    let mut cam = Camera { state: CamState::Idle, lens: 0, armed: -1, pending: -1, armed_since: 0, started_at: 0, frames: 0, restarts: 0, errors: 0 };
    let mut game = Game { fr: false, resonance: 0, band: 0, lock: 0, last_frame: 0, next_log: 0, next_pulse: 0, next_contact: 0, serial: 0, runs: 0, printer_ok: false };

    // photo-print's abort: PB6 high at start means something is wrong; PA9 low and nothing else
    let supply_found_high = unsafe { hw::pst_supply_high() } != 0 || (found.pins[0 /* K_LEVEL */][1 /* bank B */] >> 6) & 1 != 0;
    if supply_found_high {
        unsafe { hw::pst_strobe_low() };
        cam.state = CamState::Aborted;
        message(&["CHECK HARDWARE", "PRINT HEAD SUPPLY", "FOUND ON", "POWER 3S: OFF"], false);
    } else {
        unsafe { hw::pst_strobe_low() };
        let mut why: *const core::ffi::c_char = core::ptr::null();
        let bad = unsafe { hw::pst_check(&mut why) };
        game.printer_ok = bad == 0;
        if bad != 0 {
            println!("PD1000: printer not ready ({:#x}): presses will not print", bad);
            message(&["PRINTER NOT READY", "THE HUNT GOES ON", "WITHOUT PAPER"], false);
            wait_ms(2000);
        }
        // the speaker, after the screen, as the DOOM port does
        unsafe {
            if sys::apx_audio_init() == 0 {
                sys::apx_audio_volume(VOLUME);
                SOUND_READY = true;
            } else {
                println!("PD1000: speaker did not start");
            }
        }
        message(&["POCKET", "DIMENSIONAL 1000", "RESONANCE CAMERA"], true);
        wait_ms(1200);
        if !cam.start(0) {
            message(&["SENSOR UNAVAILABLE", "SHUTTER: TRY AGAIN"], false);
        }
    }

    let (mut power_since, mut power_armed) = (0u32, false);
    let (mut back_since, mut m_since) = (None::<u32>, None::<u32>);
    let mut back_held_done = false;
    let mut m_held_done = false;
    loop {
        poll();
        if let Some(n) = cam.poll() {
            game.frame(&mut cam, n);
        }
        // presses and releases from the driver's queue, so that a short tap during a long frame is not lost
        let (pressed, released) = key_events();
        let state = keys_state();
        if pressed | released != 0 {
            println!("PD1000: keys pressed {:x} released {:x} state {:x}", pressed, released, state);
        }
        let now = ms_now();
        // POWER held 3 s, once released since start (photo-print)
        if state & K_POWER == 0 {
            power_armed = true;
            power_since = now;
        } else if power_armed && now.wrapping_sub(power_since) >= POWER_OFF_MS {
            println!("PD1000: power off");
            flush_uart();
            sound_quiet();
            power_armed = false;
            unsafe {
                sys::apx_display_backlight(0); // at once: the SDK then waits for the key to be released
                sys::apx_power_off(); // returns only on failure
                sys::apx_display_backlight(1);
            }
        }
        if cam.state == CamState::Aborted {
            continue;
        }
        if cam.state == CamState::Failed {
            if pressed & K_SHUTTER != 0 {
                cam.restarts = 0;
                if !cam.start(cam.lens) {
                    message(&["SENSOR UNAVAILABLE", "SHUTTER: TRY AGAIN"], false);
                }
            }
            continue;
        }
        // M: language on release; held 1 s: sound
        if state & K_M != 0 {
            let since = *m_since.get_or_insert(now);
            if !m_held_done && now.wrapping_sub(since) >= HOLD_MS {
                m_held_done = true;
                unsafe { SOUND_ON = !SOUND_ON };
                let on = unsafe { SOUND_ON };
                println!("PD1000: sound {}", if on { "on" } else { "off" });
                if !on {
                    sound_quiet();
                }
                message(&[if on { game.t("SOUND ON", "SON ACTIV@") } else { game.t("SOUND OFF", "SON COUP@") }], false);
                wait_ms(700);
            }
        } else {
            if released & K_M != 0 && !m_held_done {
                game.fr = !game.fr;
            }
            m_since = None;
            m_held_done = false;
        }
        // BACK held 1 s: the other lens, forgetting the places (the game's survey port)
        if state & K_BACK != 0 {
            let since = *back_since.get_or_insert(now);
            if !back_held_done && now.wrapping_sub(since) >= HOLD_MS {
                back_held_done = true;
                engine().forget();
                let lens = cam.lens ^ 1;
                message(&[if lens != 0 { game.t("SELFIE LENS", "AUTOPORTRAIT") } else { game.t("FRONT LENS", "OBJECTIF AVANT") }], true);
                cam.restarts = 0;
                if !cam.start(lens) {
                    message(&["SENSOR UNAVAILABLE", "SHUTTER: TRY AGAIN"], false);
                }
                game.band = 0;
                game.lock = 0;
            }
        } else {
            back_since = None;
            back_held_done = false;
        }
        // SHUTTER: the shot, only with a presence (the browser's shutter is locked otherwise); PRINT then prints it (offer)
        if pressed & K_SHUTTER != 0 && cam.state == CamState::Running {
            if game.band == 0 {
                println!("PD1000: SHUTTER with no presence (lock {} ms): no shot", game.lock);
                continue;
            }
            // No wait between prints and no limit on their number, as in the stock firmware: each print reads the head's temperature
            // band and shortens its pulses when warm, refusing at band 8 (printer_stock.c). The first build's 5 s wait and 16 prints per
            // launch (both from photo-print) were dropped (owner, 2026-12-21).
            game.shoot(&mut cam);
            game.band = 0;
            game.lock = 0;
            key_events(); // what was pressed during the shot and the print does not count
        }
    }
}

// The SDK's audio driver asks whether the microphone owns a buffer before it plays one; this image has no microphone driver.
#[unsafe(no_mangle)]
pub extern "C" fn apx_mic_buffer_busy(_p: *const core::ffi::c_void, _n: usize) -> i32 {
    0
}

#[panic_handler]
fn panic(info: &core::panic::PanicInfo) -> ! {
    println!("PD1000 PANIC: {}", info);
    flush_uart();
    unsafe { hw::pst_strobe_low() };
    loop {
        poll();
    }
}
