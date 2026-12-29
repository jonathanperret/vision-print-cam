//! Pocket Dimensional 1000 on the Vision Print Camera 211646: Julien Dorra's photographic hunt (github.com/juliendorra/
//! pocket-dimensional-1000), as its own version for this camera plays it (`camera/vision211646/landscape`, commit `409d040`).
//!
//! The viewfinder shows the scene in false blue, the dimensional resonance of the square in the middle, and two graphs of the detail,
//! by columns (bottom) and by rows (right); a pulse quickens as the resonance rises. A square that stands out from the rest for a second
//! is a presence: SHUTTER takes a 640 x 480 photograph, and one of 237 species grows between its real edges. The analysis shows its
//! name and four readings, never the being: that is on the receipt only.
//!
//! Keys: SHUTTER or PRINT  the shot, then the receipt      BACK  drops the shot, held 1 s the other lens (front / selfie)
//!       M  French / English, held 1 s sound on / off      UP  the lamp      POWER held 1 s  the end
//!
//! The game (`pd1000-core`) is the original C ported to Rust and compared with it output for output. The camera side is that of the C
//! program photo-print (`re/printer/photo-print.md`): `apx`'s printer, sensor and capture code, in the order of its main.c. Nothing here
//! touches the flash or the memory card: the original can keep the species met in the flash, this one does not.
#![no_std]
#![no_main]

use apx::display::raw::{self as display, State};
use apx::sensor::{self, ACK, IdRead, Phase, RESULT_NAMES, SKIPPED, TIMEOUT};
use apx::printhead::{self, Outcome};
use apx::hw::{audio::{self, speaker}, cache, gpio::{Bank, Pin}, keys::{self, Key}, service, usb};
use apx::{capture, println};
use core::sync::atomic::{AtomicBool, AtomicU32, Ordering::Relaxed};
use pd1000_core::{aim::Aim, hunt::Engine, lcd, receipt, sound, zone};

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
const HOLD_MS: u32 = 1000;
const OFFER_MS: u32 = 60_000; // the analysis waits this long for a decision
const LAMP_TICKS: u32 = 30 * TICKS_PER_S;
const VOLUME: u32 = 70; // the DOOM port's speaker level

const _: () = assert!(receipt::LINES <= printhead::MAX_LINES && receipt::DOTS == printhead::DOTS);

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

// The two capture destinations and the frame sent to the panel, as photo-print.
static mut FRAMES: Frames = Frames([[0; FRAME_BYTES]; 2]);
static mut PANEL: Panel = Panel([0; PANEL_BYTES]);
// The viewfinder picture, the frozen scene, the receipt, the sound.
static mut RGB: Rgb = Rgb([0; W * H]);
static mut SCENE: Scene = Scene([0; W * H]);
static mut TICKET: Ticket = Ticket([0; TICKET_BYTES]);
static mut PCM: Pcm = Pcm([0; sound::SAMPLES]);
// The 640 x 480 photograph, as photo-print.
static mut PHOTO: Photo = Photo([0; PHOTO_BYTES]);

static mut ENGINE: Engine = Engine::new();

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
    apx::time::ticks()
}
fn ms_now() -> u32 {
    let t = ticks();
    (t >> 12) * 125 + (((t & 4095) * 125) >> 12)
}
fn expired(deadline: u32) -> bool {
    ticks().wrapping_sub(deadline) as i32 >= 0
}
fn poll() {
    service::main();
    if LAMP_ON.load(Relaxed) && ticks().wrapping_sub(LAMP_SINCE.load(Relaxed)) >= LAMP_TICKS {
        lamp(false);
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

/// When a picture was last sent (ms).
static PRESENTED: AtomicU32 = AtomicU32::new(0);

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
    let (luma, chroma) = panel.split_at_mut(plane);
    apx::hold::draw_turned(luma, chroma);
    PRESENTED.store(ms_now(), Relaxed);
    unsafe { display::blit_nv21(0, 0, PANEL_W as u32, PANEL_H as u32, panel.as_ptr(), panel.as_ptr().add(plane), PANEL_PITCH as u32) }
}

/// One line on an empty screen.
fn notice(text: &str) {
    lcd::notice(rgb(), text);
    present();
    display_idle();
}

// While a photograph is developed: 1 to 3 dots after the banner, one more every quarter second; 0 at any other time.
static DOTS: AtomicU32 = AtomicU32::new(0);
static DOTS_SINCE: AtomicU32 = AtomicU32::new(0);
static FRENCH: AtomicBool = AtomicBool::new(true);

fn french() -> bool {
    FRENCH.load(Relaxed)
}
fn t(fr: &'static str, en: &'static str) -> &'static str {
    if french() { fr } else { en }
}
fn processing(dots: u32) {
    DOTS.store(dots, Relaxed);
    DOTS_SINCE.store(ticks(), Relaxed);
    lcd::processing(rgb(), dots as usize, french());
    present();
}
/// What the engine calls while it works.
fn engine_service() {
    poll();
    let dots = DOTS.load(Relaxed);
    if dots != 0 && ticks().wrapping_sub(DOTS_SINCE.load(Relaxed)) >= TICKS_PER_S / 4 {
        processing(dots % 3 + 1);
    }
}

// ------------------------------------------------------------------------------------------------------------------ the lamp
const LAMP: Pin = Pin::new(Bank::B, 0);
static LAMP_ON: AtomicBool = AtomicBool::new(false);
static LAMP_SINCE: AtomicU32 = AtomicU32::new(0);

fn lamp(on: bool) {
    if on != LAMP_ON.load(Relaxed) {
        LAMP_ON.store(on, Relaxed);
        LAMP.output(on);
        LAMP_SINCE.store(ticks(), Relaxed);
        println!("PD1000: lamp {}", if on { "on" } else { "off" });
    }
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
        speaker::stop();
        let pcm = &mut (*&raw mut PCM).0;
        let n = sound::render(pcm, cue, level);
        if let Err(e) = speaker::play(&pcm[..n], sound::RATE) {
            println!("PD1000: sound {} refused ({:?})", cue, e);
        }
    }
}
fn sound_quiet() {
    unsafe {
        if SOUND_READY {
            speaker::stop();
        }
    }
}
// ------------------------------------------------------------------------------------------------------------------ the camera
// photo-print's main.c, call for call: apx's ports of its sensor and capture functions, in the same order.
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

impl Camera {
    fn frame_prepare(&self, n: usize) {
        cache::flush(frame_ptr(n) as u32, FRAME_BYTES);
    }
    fn frame_free(&self, n: usize) -> bool {
        self.pending != n as i32
    }
    /// photo-print's capture_stop: the first steps of the stock sensor switch, and what stock does before a print.
    fn stop(&mut self) {
        capture::clock_on();
        capture::disable();
        capture::scaled_off();
        self.armed = -1;
        self.pending = -1;
    }
    /// photo-print's sensor_start (preview's): the stock sensor switch 0x02049570 for one sensor. Returns whether it is running.
    fn start(&mut self, index: u32) -> bool {
        self.lens = index;
        if sensor::printer_supply_high() {
            self.state = CamState::Aborted;
            println!("PD1000: ABORT: PB6 (print head supply) reads high; sensors not touched");
            return false;
        }
        println!("PD1000: sensor {} start", index);
        self.stop();
        let mut first_stop = Phase { result: SKIPPED, status: 0 };
        let mut reads = [IdRead::new(); 4];
        let (mut probed, mut matched) = (0usize, -1i32);
        let (mut table_result, mut table_pairs, mut orientation, mut effect) = (SKIPPED, 0u32, SKIPPED, SKIPPED);
        unsafe {
            sensor::select(index, &mut || {});
            sensor::bus_setup(&mut first_stop, &mut || {});
            while probed < 4 && matched < 0 {
                let p = &sensor::PROFILES[probed];
                sensor::id_read(p, &mut reads[probed], &mut || {});
                let r = &reads[probed];
                if r.address_w.result == ACK
                    && r.address_r.result == ACK
                    && r.data.result != TIMEOUT
                    && r.data.result != SKIPPED
                    && r.value == p.id
                {
                    matched = probed as i32;
                }
                probed += 1;
            }
            if matched >= 0 && sensor::PROFILES[matched as usize].id == 0x39 {
                (table_pairs, table_result) = sensor::program_id39(&mut || {});
                if table_result == ACK {
                    sensor::mclk_id39();
                    sensor::dvp_pins();
                    capture::dvp_setup_id39();
                    self.frame_prepare(0);
                    self.frame_prepare(1);
                    capture::scaled_start(frame_ptr(0), frame_ptr(0).add(PITCH * H), W as u32, H as u32, PITCH as u32);
                    orientation = sensor::orientation_id39(index);
                    apx::hw::time::delay_ms(400);
                    capture::enable();
                    capture::disable();
                    effect = sensor::effect_none_id39();
                    capture::enable();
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
        if table_result != ACK {
            println!("PD1000: sensor {}: register table stopped at pair {}: {}", index, table_pairs, RESULT_NAMES[(table_result & 3) as usize]);
            self.state = CamState::Failed;
            self.stop();
            return false;
        }
        if orientation != ACK || effect != ACK {
            println!("PD1000: sensor {}: a write after the table was not acknowledged; going on", index);
        }
        println!("PD1000: sensor {} running ({} pairs)", index, table_pairs);
        self.state = CamState::Running;
        self.frames = 0;
        true
    }
    /// photo-print's live_resume: the sensor input back at 320 x 240 and armed, the sensor untouched.
    fn resume(&mut self) {
        if self.state == CamState::Aborted {
            return;
        }
        if sensor::printer_supply_high() {
            println!("PD1000: live: PB6 reads high, capture not restarted");
            return;
        }
        self.stop();
        self.frame_prepare(0);
        self.frame_prepare(1);
        unsafe {
            capture::scaled_start(frame_ptr(0), frame_ptr(0).add(PITCH * H), W as u32, H as u32, PITCH as u32);
            capture::enable();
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
            let status = capture::status();
            if status & capture::STATUS_ERRORS != 0 {
                self.errors += 1;
                capture::recover(status);
                capture::ack(status & capture::STATUS_ERRORS);
                if self.errors <= 4 {
                    println!("PD1000: capture error event, b00c={:08x}", status);
                }
            }
            if status & capture::STATUS_SCALED_DONE != 0 && !capture::armed() {
                let done = self.armed as usize;
                let other = done ^ 1;
                capture::ack(status & !capture::STATUS_ERRORS);
                if self.frame_free(other) {
                    unsafe { capture::rearm(frame_ptr(other), frame_ptr(other).add(PITCH * H)) };
                    self.armed = other as i32;
                    self.armed_since = ticks();
                } else {
                    self.armed = -1;
                }
                cache::invalidate(frame_ptr(done) as u32, FRAME_BYTES);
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
                    unsafe { capture::rearm(frame_ptr(n), frame_ptr(n).add(PITCH * H)) };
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
                if !sensor::printer_supply_high() {
                    sensor::reg_write(0x42, 0xfd, 0x00);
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
            let status = capture::status();
            if status & capture::STATUS_ERRORS != 0 {
                self.errors += 1;
                capture::recover(status);
                capture::ack(status & capture::STATUS_ERRORS);
            }
            if status & capture::STATUS_SCALED_DONE != 0 && !capture::armed() {
                capture::ack(status & !capture::STATUS_ERRORS);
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
            cache::flush(photo as u32, PHOTO_BYTES);
            capture::scaled_start(photo, photo.add(PHOTO_W * PHOTO_H), PHOTO_W as u32, PHOTO_H as u32, PHOTO_W as u32);
            capture::enable();
        }
        let mut ok = self.wait_frame();
        if ok {
            unsafe { capture::rearm(photo, photo.add(PHOTO_W * PHOTO_H)) };
            ok = self.wait_frame();
        }
        self.stop(); // stock 0x0202feb0(0): nothing writes into RAM from here on
        cache::invalidate(photo as u32, PHOTO_BYTES);
        if !ok {
            println!("PD1000: photo: no frame came, b00c={:08x}", capture::status());
        }
        self.state = CamState::Frozen;
        ok
    }
}

// ------------------------------------------------------------------------------------------------------------------ the game
struct Game {
    lcd: lcd::Lcd,
    aim: Aim,
    profiles: lcd::Profiles,
    readings: receipt::Readings,
    /// When the analysis was shown.
    offered: u32,
    next_log: u32,
    prints: u32,
    printer_ok: bool,
}

impl Game {
    /// One live picture.
    fn frame(&mut self, cam: &mut Camera, n: usize) {
        let luma = unsafe { core::slice::from_raw_parts(frame_ptr(n) as *const u8, W * H) };
        scene().copy_from_slice(luma);
        cam.release(n);
        let now = ms_now();
        let held = self.aim.band != 0;
        if let Some(cue) = self.aim.frame(scene(), &mut self.profiles, now) {
            play(cue, self.aim.strength);
        }
        let aim = &self.aim;
        if held != (aim.band != 0) || now.wrapping_sub(self.next_log) as i32 >= 0 {
            self.next_log = now.wrapping_add(1000);
            println!("PD1000: resonance {}%, held {} ms, presence {}", aim.strength, aim.charge, aim.band);
        }
        let hud = lcd::Hud { profiles: &self.profiles, strength: aim.strength, locked: aim.band != 0, charge: aim.charge, lamp: LAMP_ON.load(Relaxed), fr: french() };
        self.lcd.draw(rgb(), scene(), &hud);
        present();
    }

    fn analysis(&self) {
        lcd::analysis(rgb(), &self.readings, &self.profiles, engine().species(), self.aim.strength, french());
        present();
        display_idle();
    }

    fn resume(&mut self, cam: &mut Camera) {
        self.aim.reset();
        cam.resume();
    }

    /// The shot. The picture that showed the presence gives the readings; the photograph, taken just after, is developed. The analysis
    /// is then on the screen and the camera frozen, or the hunt goes on.
    fn shoot(&mut self, cam: &mut Camera) {
        let band = self.aim.band as i32;
        let (edges, sum, squares) = receipt::measure(scene(), 160, 120);
        play(sound::SHUTTER, self.aim.strength);
        let taken = cam.take_photo();
        lamp(false);
        if !taken {
            return self.resume(cam);
        }
        processing(1);
        let start = ticks();
        let (photo, chroma) = unsafe { &mut (*&raw mut PHOTO).0 }.split_at_mut(PHOTO_W * PHOTO_H);
        let mut colors = [0; zone::COLOR_BYTES];
        zone::sample(chroma, &mut colors);
        let mut links = engine().encounter(photo, band, &colors);
        if links == 0 {
            // the camera moved and nothing in the photograph holds a being: the picture that showed the presence
            for (y, line) in photo.chunks_exact_mut(PHOTO_W).enumerate() {
                for (x, v) in line.iter_mut().enumerate() {
                    *v = scene()[y / 2 * W + x / 2];
                }
            }
            links = engine().encounter(photo, band, &colors);
        }
        DOTS.store(0, Relaxed);
        println!(
            "PD1000: shot: presence {}, form {}, species {}, {} links, developed in {} ms",
            band,
            engine().morphology(),
            engine().species(),
            links,
            ticks().wrapping_sub(start) * 1000 / TICKS_PER_S
        );
        if links == 0 {
            notice(t("AUCUN SIGNAL", "NO SIGNAL"));
            wait_ms(750);
            return self.resume(cam);
        }
        self.readings = receipt::readings(edges, sum, squares, links);
        self.analysis();
        self.offered = ms_now();
    }

    /// The receipt, then how it went.
    fn print(&mut self) {
        if !self.printer_ok {
            println!("PD1000: printer not ready: nothing printed");
            notice(t("IMPRIMANTE INDISPONIBLE", "PRINTER NOT READY"));
            return wait_ms(1500);
        }
        notice(t("IMPRESSION...", "PRINTING..."));
        let (ticket, photo) = unsafe { (&mut (*&raw mut TICKET).0, &(*&raw const PHOTO).0) };
        receipt::compose(ticket, &photo[..PHOTO_W * PHOTO_H], &self.profiles, &self.readings, engine().species(), french(), poll);
        println!("PD1000: receipt {} lines, {}% of dot-passes heated", receipt::LINES, printhead::heat_percent(ticket));
        sound_quiet(); // nothing of the speaker or the screen runs while PB6 is on
        display_idle();
        println!("PD1000: print {} now; UART silent until it ends", self.prints + 1);
        flush_uart();
        let (outcome, r) = printhead::job(Some(ticket), printhead::TEAR_OFF_LINES);
        self.prints += 1;
        println!(
            "PD1000: print {}: {:?}; printed {}/{}, fed {}; {} strobes, longest {} units; PB6 on {} ms; thermistor at start {}, lowest {}",
            self.prints, outcome, r.lines, receipt::LINES, r.fed, r.pulses, r.longest_pulse, r.supply_ms, r.thermistor_start, r.thermistor_lowest
        );
        notice(match outcome {
            Outcome::Done => t("TIRAGE TERMIN@", "PRINT COMPLETE"),
            Outcome::NoPaper => t("PAS DE PAPIER", "NO PAPER"),
            Outcome::TooHot => t("TROP CHAUD", "TOO HOT"),
            Outcome::Pins(_) => t("IMPRESSION REFUS@E", "PRINT REFUSED"),
            _ => t("IMPRESSION ARR@T@E", "PRINT STOPPED"),
        });
        wait_ms(1500);
    }
}

fn start_sensor(cam: &mut Camera, lens: u32) {
    cam.restarts = 0;
    if !cam.start(lens) {
        notice(t("ERREUR CAPTEUR", "SENSOR ERROR"));
    }
}

/// Drains the keys' event queue: the keys pressed and the keys released since the last call, a bit each.
fn key_events() -> (u32, u32) {
    let (mut pressed, mut released) = (0, 0);
    while let Some(e) = keys::next_event() {
        *if e.pressed { &mut pressed } else { &mut released } |= 1 << e.key as u32;
    }
    (pressed, released)
}

fn keys_state() -> u32 {
    keys::held().map_or(0, |k| 1 << k as u32)
}

const K_SHUTTER: u32 = 1 << Key::Shutter as u32;
const K_POWER: u32 = 1 << Key::Power as u32;
const K_M: u32 = 1 << Key::M as u32;
const K_PRINT: u32 = 1 << Key::Print as u32;
const K_BACK: u32 = 1 << Key::Back as u32;
const K_UP: u32 = 1 << Key::Up as u32;

#[unsafe(no_mangle)]
pub extern "C" fn main() -> i32 {
    let supply_found_high = printhead::supply_high();
    apx::hw::console::init();
    println!("PD1000: Pocket Dimensional 1000, build {}", apx::BUILD_ID);
    flush_uart();
    usb::start();
    keys::start();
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
    engine().set_service(engine_service);

    let mut cam = Camera { state: CamState::Idle, lens: 0, armed: -1, pending: -1, armed_since: 0, started_at: 0, frames: 0, restarts: 0, errors: 0 };
    let mut game = Game {
        lcd: lcd::Lcd::new(),
        aim: Aim::new(),
        profiles: lcd::Profiles::new(),
        readings: receipt::readings(0, 0, 0, 0),
        offered: 0,
        next_log: 0,
        prints: 0,
        printer_ok: false,
    };

    // photo-print's abort: PB6 high at start means something is wrong; PA9 low and nothing else
    printhead::strobe_low();
    if supply_found_high || printhead::supply_high() {
        cam.state = CamState::Aborted;
        notice(t("ERREUR MAT@RIELLE", "CHECK HARDWARE"));
    } else {
        printhead::cold_setup();
        let bad = printhead::check();
        game.printer_ok = bad == 0;
        if bad != 0 {
            println!("PD1000: printer not ready ({:#x}): nothing will be printed", bad);
        }
        // the speaker after the screen
        unsafe {
            if audio::start().is_ok() {
                speaker::set_volume(VOLUME);
                SOUND_READY = true;
            } else {
                println!("PD1000: speaker did not start");
            }
        }
        start_sensor(&mut cam, 0);
    }

    let mut closing = false;
    let (mut back, mut m) = (Hold::new(), Hold::new());
    loop {
        poll();
        if let Some(n) = cam.poll() {
            game.frame(&mut cam, n);
        }
        if cam.state != CamState::Running {
            lamp(false);
        }
        // presses and releases from the driver's queue, so that a short tap during a long frame is not lost
        let (pressed, released) = key_events();
        let state = keys_state();
        let now = ms_now();
        let asked = apx::hold::quit_asked(state & K_POWER != 0);
        // without live pictures: the last one again, closing as the library draws it, or once more whole
        let shown = apx::hold::shown().is_some();
        let last = PRESENTED.load(Relaxed);
        if (shown || closing) && now.wrapping_sub(last) >= 250 {
            present();
            PRESENTED.store(last, Relaxed); // it is not a new one
        }
        closing = shown;
        if asked {
            println!("PD1000: end");
            lamp(false);
            flush_uart();
            sound_quiet();
            apx::exit();
        }
        if cam.state == CamState::Aborted {
            continue;
        }
        for (key, hold) in [(K_M, &mut m), (K_BACK, &mut back)] {
            if pressed & key != 0 {
                hold.done = false;
            }
        }
        // M: the language when released; held, the sound
        if m.reached(state & K_M != 0, now) {
            let on = unsafe {
                SOUND_ON = !SOUND_ON;
                SOUND_ON
            };
            println!("PD1000: sound {}", if on { "on" } else { "off" });
            if !on {
                sound_quiet();
            }
            if cam.state == CamState::Running {
                notice(if on { t("SON ACTIV@", "SOUND ON") } else { t("SON COUP@", "SOUND OFF") });
                wait_ms(450);
                game.aim.reset();
            }
        }
        if released & K_M != 0 && !m.done {
            FRENCH.store(!french(), Relaxed);
            if cam.state == CamState::Frozen {
                game.analysis();
            }
        }
        let other_lens = back.reached(state & K_BACK != 0, now);
        match cam.state {
            CamState::Frozen => {
                let late = now.wrapping_sub(game.offered) >= OFFER_MS;
                let accepted = !late && pressed & (K_PRINT | K_SHUTTER) != 0;
                if accepted {
                    game.print();
                }
                if accepted || late || pressed & K_BACK != 0 {
                    println!("PD1000: back to the hunt");
                    // nothing of the shot stays in memory, as in the original
                    unsafe {
                        (*&raw mut TICKET).0.fill(255);
                        (*&raw mut PHOTO).0.fill(0);
                    }
                    game.resume(&mut cam);
                    back.done = true; // BACK does not count for the lens before its next press
                    key_events(); // nor does what was pressed during the print
                }
            }
            CamState::Running => {
                if pressed & K_UP != 0 {
                    lamp(!LAMP_ON.load(Relaxed));
                    game.aim.reset();
                } else if pressed & (K_SHUTTER | K_PRINT) != 0 {
                    if game.aim.ready(now) {
                        game.shoot(&mut cam);
                        key_events();
                    } else {
                        println!("PD1000: no presence held ({} ms): no shot", game.aim.charge);
                    }
                } else if other_lens {
                    lamp(false);
                    game.aim.reset();
                    let lens = cam.lens ^ 1;
                    start_sensor(&mut cam, lens);
                }
            }
            CamState::Failed if pressed & K_SHUTTER != 0 => {
                game.aim.reset();
                let lens = cam.lens;
                start_sensor(&mut cam, lens);
            }
            _ => {}
        }
    }
}

/// A key held for a second.
struct Hold {
    since: Option<u32>,
    /// This press has counted: neither the rest of it nor its release does.
    done: bool,
}
impl Hold {
    const fn new() -> Self {
        Hold { since: None, done: false }
    }
    /// True once, when it has been down for a second.
    fn reached(&mut self, down: bool, now: u32) -> bool {
        if !down {
            self.since = None;
            return false;
        }
        let since = *self.since.get_or_insert(now);
        let reached = !self.done && now.wrapping_sub(since) >= HOLD_MS;
        self.done |= reached;
        reached
    }
}

#[panic_handler]
fn panic(info: &core::panic::PanicInfo) -> ! {
    println!("PD1000 PANIC: {}", info);
    flush_uart();
    printhead::strobe_low();
    loop {
        poll();
    }
}
