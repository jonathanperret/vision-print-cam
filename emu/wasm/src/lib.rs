//! WebAssembly front end of the emulator core. Plain exports with the C ABI, no imports: the page (web/vpc.js)
//! and the node check (tools/node-run.mjs) drive it through the same few functions.
//! Single-threaded by construction (wasm32-unknown-unknown without threads).
mod card;

use std::cell::UnsafeCell;
use std::fmt::Write;
use vpc_core::lab::{LabOptions, DOTS};
use vpc_core::{launch, Emu, Host, Keys, KEYS, VIEW_H, VIEW_W};

/// At most this much audio and log text is kept if the page does not collect it.
const AUDIO_CAP: usize = 16000;
const LOG_CAP: usize = 256 * 1024;

#[derive(Default)]
struct Web {
    audio: Vec<i16>,
    audio_rate: u32,
    log: String,
}
impl Web {
    fn trim(&mut self) {
        if self.log.len() > LOG_CAP {
            self.log.clear();
            self.log.push_str("[... log dropped: not collected ...]\n");
        }
    }
}
impl Host for Web {
    fn log(&mut self, now_ps: u64, pc: u32, message: std::fmt::Arguments) {
        let _ = writeln!(self.log, "[emu {:9.4}s pc={:08x}] {}", now_ps as f64 / 1e12, pc, message);
        self.trim();
    }
    fn uart_line(&mut self, now_ps: u64, line: &[u8]) {
        let _ = writeln!(self.log, "[uart {:9.4}s] {}", now_ps as f64 / 1e12, String::from_utf8_lossy(line));
        self.trim();
    }
    fn audio(&mut self, samples: &[i16], rate: u32) {
        if rate != self.audio_rate || self.audio.len() + samples.len() > AUDIO_CAP {
            self.audio.clear(); // the page did not collect in time (or the rate changed): drop, do not grow
        }
        self.audio_rate = rate;
        self.audio.extend_from_slice(samples);
    }
}

struct State {
    emu: Emu<Web>,
    keys: Keys,
    files: Vec<(String, Vec<u8>)>,
    card: Vec<(String, Vec<u8>)>,
    picture: Vec<u8>,
    paper: Vec<u8>,
    message: String,
}
impl State {
    fn new() -> Self {
        State { emu: Emu::new(Web::default()), keys: Keys::default(), files: Vec::new(), card: Vec::new(), picture: vec![0; VIEW_W * VIEW_H * 4], paper: Vec::new(), message: String::new() }
    }
}
struct Global(UnsafeCell<Option<State>>);
unsafe impl Sync for Global {}
static STATE: Global = Global(UnsafeCell::new(None));
fn state() -> &'static mut State {
    // One thread, and no export calls another export: there is never a second live reference.
    unsafe { (*STATE.0.get()).get_or_insert_with(State::new) }
}
unsafe fn bytes<'a>(pointer: *const u8, length: usize) -> &'a [u8] {
    if length == 0 { &[] } else { std::slice::from_raw_parts(pointer, length) }
}

/// A buffer for the page to copy a file into before `vpc_add_file`.
#[no_mangle]
pub extern "C" fn vpc_alloc(length: usize) -> *mut u8 {
    let mut v = Vec::<u8>::with_capacity(length.max(1));
    let p = v.as_mut_ptr();
    std::mem::forget(v);
    p
}
#[no_mangle]
pub unsafe extern "C" fn vpc_free(pointer: *mut u8, length: usize) {
    drop(Vec::from_raw_parts(pointer, 0, length.max(1)));
}
/// A fresh emulator; the files given so far are kept.
#[no_mangle]
pub extern "C" fn vpc_reset() {
    let s = state();
    s.emu = Emu::new(Web::default());
    s.keys = Keys::default();
    s.message.clear();
}
/// Forget the files given so far, the card's too (before giving another image's).
#[no_mangle]
pub extern "C" fn vpc_clear_files() {
    let s = state();
    s.files.clear();
    s.card.clear();
}
/// Give a file by name: see `vpc_launch`.
#[no_mangle]
pub unsafe extern "C" fn vpc_add_file(name: *const u8, name_length: usize, data: *const u8, data_length: usize) {
    let s = state();
    let name = String::from_utf8_lossy(bytes(name, name_length)).into_owned();
    s.files.retain(|(n, _)| *n != name);
    s.files.push((name, bytes(data, data_length).to_vec()));
}
/// Give a file for the memory card, by its path there (`APPS/hello.elf`). With one or more, `vpc_launch` starts the camera with a card
/// that holds them, new each time; with none there is no card.
#[no_mangle]
pub unsafe extern "C" fn vpc_add_card_file(path: *const u8, path_length: usize, data: *const u8, data_length: usize) {
    let path = String::from_utf8_lossy(bytes(path, path_length)).into_owned();
    state().card.push((path, bytes(data, data_length).to_vec()));
}
/// Start the camera with the files given. With a program (known by its contents, an ELF file, whatever its name): its RAM contents and entry point. Without one: switched
/// on, the BootROM (`bootrom.bin`, 64 KiB, and `bootrom-hidden.bin`, what runs in its first KiB) boots the flash (a name ending in `flash.bin`, 2 MiB; what is written to it stays in memory).
/// Call after `vpc_reset`. 0 when done, 1 on an error (text through `vpc_message_*`).
#[no_mangle]
pub extern "C" fn vpc_launch() -> i32 {
    let s = state();
    s.message.clear();
    let find = |suffix: &str| s.files.iter().find(|(n, _)| n.to_ascii_lowercase().ends_with(suffix)).map(|(_, d)| d.as_slice());
    if let Some(rom) = find("bootrom.bin") {
        s.emu.load_rom(rom, find("bootrom-hidden.bin").unwrap_or(&[]));
    }
    let flash = find("flash.bin").filter(|d| d.len() == vpc_core::FLASH_SIZE as usize);
    if let Some(flash) = flash {
        s.emu.load_flash(flash);
    }
    launch::fill_noise(&mut s.emu);
    let message = &mut s.message;
    if !s.card.is_empty() {
        match card::make(&s.card) {
            Ok(image) => s.emu.insert_card(image),
            Err(e) => {
                let _ = writeln!(message, "started without its memory card, which cannot be made: {:?}", e);
            }
        }
    }
    let Some((_, program)) = s.files.iter().find(|(_, d)| d.starts_with(b"\x7fELF")) else {
        let lacks = |name, size| find(name).map_or(true, |d| d.len() != size);
        if flash.is_none() || lacks("bootrom.bin", 0x1_0000) || lacks("bootrom-hidden.bin", 0x400) {
            message.push_str("no program, and no BootROM (64 KiB), its hidden first KiB and flash image (2 MiB) to boot from");
            return 1;
        }
        s.emu.stock_reset();
        message.push_str("power-on: booting from the flash\n");
        return 0;
    };
    match launch::load(&mut s.emu, program, &mut |line| {
        message.push_str(&line);
        message.push('\n');
    }) {
        Ok(entry) => {
            s.emu.enter(entry, vpc_core::DDR_BASE);
            let _ = writeln!(message, "  entry 0x{:08x}", entry);
            0
        }
        Err(e) => {
            message.clear();
            message.push_str(e);
            1
        }
    }
}
#[no_mangle]
pub extern "C" fn vpc_message_ptr() -> *const u8 {
    state().message.as_ptr()
}
#[no_mangle]
pub extern "C" fn vpc_message_len() -> usize {
    state().message.len()
}

/// Key down (pressed != 0) or up, by index into POWER, UP, SHUTTER, BACK, M, PRINT, DOWN. The key pressed last wins.
#[no_mangle]
pub extern "C" fn vpc_key(key: u32, pressed: i32) {
    if (key as usize) < KEYS.len() {
        let keys = &mut state().keys;
        if pressed != 0 { keys.press(key as usize) } else { keys.release(key as usize) }
    }
}
/// What several keys at once read: 0 the last one only, 1 own resistors, 2 chain (core `Ladder`; own resistors is what the camera does).
#[no_mangle]
pub extern "C" fn vpc_set_ladder(kind: u32) {
    use vpc_core::Ladder;
    state().keys.ladder = [Ladder::LastKey, Ladder::OwnResistors, Ladder::Chain][kind.min(2) as usize];
}
/// The keys' values of one of the cameras measured: 0 the first, 1 the second (core `Keys::set_camera`).
#[no_mangle]
pub extern "C" fn vpc_set_key_camera(which: u32) {
    state().keys.set_camera(if which == 1 { "second" } else { "first" });
}
/// What this key alone reads (as `--key-value` of the command line).
#[no_mangle]
pub extern "C" fn vpc_set_key_value(key: u32, value: f64) {
    if (key as usize) < KEYS.len() && value > 1.0 && value < 1023.0 {
        state().keys.set_value(key as usize, value);
    }
}
#[no_mangle]
pub extern "C" fn vpc_release_all() {
    state().keys.held.clear();
}
/// A scripted press at emulated time `at` for `duration` seconds (as `--key` of the command line).
#[no_mangle]
pub extern "C" fn vpc_script_key(at: f64, duration: f64, key: u32) {
    if (key as usize) < KEYS.len() {
        state().keys.script.push((at, at + duration, key as usize));
    }
}
/// Run the given emulated time in one-millisecond slices. Returns the stop reason (0 = still running).
#[no_mangle]
pub extern "C" fn vpc_advance(seconds: f64) -> u32 {
    let s = state();
    let end = s.emu.now_ps() + (seconds * 1e12) as u64;
    while s.emu.stop_reason == 0 && s.emu.now_ps() < end {
        s.keys.drive(&mut s.emu);
        s.emu.step_slice();
    }
    s.emu.stop_reason as u32
}
/// Render the picture; returns a pointer to 320 x 240 x 4 bytes R, G, B, A.
#[no_mangle]
pub extern "C" fn vpc_render() -> *const u8 {
    let s = state();
    s.emu.render_rgba(&mut s.picture);
    s.picture.as_ptr()
}

#[no_mangle]
pub extern "C" fn vpc_audio_ptr() -> *const i16 {
    state().emu.host.audio.as_ptr()
}
#[no_mangle]
pub extern "C" fn vpc_audio_len() -> usize {
    state().emu.host.audio.len()
}
#[no_mangle]
pub extern "C" fn vpc_audio_rate() -> u32 {
    state().emu.host.audio_rate
}
#[no_mangle]
pub extern "C" fn vpc_audio_clear() {
    state().emu.host.audio.clear();
}
#[no_mangle]
pub extern "C" fn vpc_log_ptr() -> *const u8 {
    state().emu.host.log.as_ptr()
}
#[no_mangle]
pub extern "C" fn vpc_log_len() -> usize {
    state().emu.host.log.len()
}
#[no_mangle]
pub extern "C" fn vpc_log_clear() {
    state().emu.host.log.clear();
}

#[no_mangle]
pub extern "C" fn vpc_now() -> f64 {
    state().emu.now()
}
#[no_mangle]
pub extern "C" fn vpc_now_ps() -> u64 {
    state().emu.now_ps()
}
#[no_mangle]
pub extern "C" fn vpc_cycles() -> u64 {
    state().emu.cycles
}
#[no_mangle]
pub extern "C" fn vpc_pc() -> u32 {
    state().emu.pc
}
#[no_mangle]
pub extern "C" fn vpc_cpu_hz() -> u32 {
    state().emu.cpu_hz
}
#[no_mangle]
pub extern "C" fn vpc_stop_reason() -> u32 {
    state().emu.stop_reason as u32
}
#[no_mangle]
pub extern "C" fn vpc_frames() -> u64 {
    state().emu.frames_dma
}
#[no_mangle]
pub extern "C" fn vpc_panel_pixels() -> u64 {
    state().emu.panel_pixels()
}
/// 0: the picture, 1: the DDR RAM, 2: the registers (FNV-1a, the same figures `vpcemu --trace` prints).
#[no_mangle]
pub extern "C" fn vpc_hash(what: u32) -> u64 {
    let e = &state().emu;
    match what {
        0 => e.hash_picture(),
        1 => e.hash_ram(),
        _ => e.hash_regs(),
    }
}
/// Bytes the image read from the BootROM area (0) or exchanged with the SPI flash (1); neither is present here.
#[no_mangle]
pub extern "C" fn vpc_counter(what: u32) -> u64 {
    let e = &state().emu;
    if what == 0 { e.rom_reads } else { e.flash_bytes }
}

/// Bench models for the next image (lab.rs), as `NAME=value;...` with the names of the C-era environment variables
/// (SPR, ADC1, PAPER, TIMER3, PAPER_STRIP...). Call after `vpc_reset`, before `vpc_launch`. 0 when done, 1 on an error
/// (text through `vpc_message_*`).
#[no_mangle]
pub unsafe extern "C" fn vpc_set_lab(text: *const u8, length: usize) -> i32 {
    let s = state();
    let mut options = LabOptions::default();
    match options.parse_list(&String::from_utf8_lossy(bytes(text, length))) {
        Ok(()) => {
            s.emu.set_lab(options);
            0
        }
        Err(e) => {
            s.message = e;
            1
        }
    }
}
/// The sensor input's scene (lab.rs, with DVP on): 640 x 480 bytes of luma, replacing the previous one; the page feeds
/// it from the computer's camera or a still picture. 0 when taken, 1 without the bench models or with another size.
#[no_mangle]
pub unsafe extern "C" fn vpc_set_scene(pointer: *const u8, length: usize) -> i32 {
    let e = &mut state().emu;
    if e.lab_options().is_none() || length != 640 * 480 { return 1; }
    e.set_scene(bytes(pointer, length));
    0
}
/// The same for the selfie lens (sensor 1) alone; length 0: it sees the other lens's scene again.
#[no_mangle]
pub unsafe extern "C" fn vpc_set_selfie(pointer: *const u8, length: usize) -> i32 {
    let e = &mut state().emu;
    if e.lab_options().is_none() || (length != 0 && length != 640 * 480) { return 1; }
    e.set_selfie(if length == 0 { &[] } else { bytes(pointer, length) });
    0
}
/// Dot rows of printed paper so far (0 without the paper model).
#[no_mangle]
pub extern "C" fn vpc_paper_rows() -> u32 {
    state().emu.paper().map_or(0, |p| p.rows as u32)
}
/// The lowest row that changed since the last call, or -1.
#[no_mangle]
pub extern "C" fn vpc_paper_dirty() -> i32 {
    state().emu.paper_mut().and_then(|p| p.take_dirty()).map_or(-1, |r| r as i32)
}
/// Rows [first, first + count) of the paper as 384 x count x 4 bytes R, G, B, A, as the paper lies: dot 383 on the
/// left, row 0 (printed first) on top; thermal-paper white to dark gray by the model's (invented) darkness.
#[no_mangle]
pub extern "C" fn vpc_paper_rgba(first: u32, count: u32) -> *const u8 {
    let s = state();
    s.paper.clear();
    if let Some(p) = s.emu.paper() {
        let (first, end) = (first as usize, (first as usize + count as usize).min(p.rows));
        let mut gray = [0u8; DOTS];
        for r in first..end.max(first) {
            p.gray_row(r, &mut gray);
            for &g in gray.iter() {
                let d = 255 - g as u32; // darkness
                let mix = |paper: u32, ink: u32| ((paper * (255 - d) + ink * d) / 255) as u8;
                s.paper.extend_from_slice(&[mix(246, 28), mix(244, 28), mix(236, 36), 255]);
            }
        }
    }
    s.paper.as_ptr()
}
/// Tear the paper off: the strip is emptied; what prints next starts a new one.
#[no_mangle]
pub extern "C" fn vpc_paper_clear() {
    if let Some(p) = state().emu.paper_mut() {
        p.clear();
    }
}
