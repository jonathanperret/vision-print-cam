//! vpcemu: headless command line for the emulator core, with scripted keys and screenshots, and the bench models of the experiments
//! (lab.rs; their C-era environment variables VPCEMU_* are accepted as aliases of the options).
use std::fs;
use std::io::{BufWriter, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::time::Instant;
use vpc_core::lab::{LabOptions, Trace, DOTS};
use vpc_core::{key_index, launch, Emu, Host, Keys, DDR_BASE, STOP_NAMES, STOP_WDT_RESET, VIEW_H, VIEW_W};

mod png;

/// `--wav`: one file at one rate, the one the program first plays sound at. Until a sample that is not 0 comes, only the time is counted: the
/// codec gives silence from the start, at a rate the program may not have set yet. If the rate changes later (another code, another CPU clock),
/// the file keeps its rate and what follows is brought to it by repeating or leaving out samples, so that times stay right; stderr says so once.
struct Wav {
    file: fs::File,
    samples: u32,
    rate: u32,
    /// Silence not yet written, in seconds, while no rate is settled.
    silence: Option<f64>,
    /// The part of a sample of the file left over by the samples brought to its rate.
    part: f64,
    told: bool,
}
impl Wav {
    fn take(&mut self, samples: &[i16], rate: u32, pending: &mut Vec<u8>) {
        pending.clear();
        if let Some(silence) = &mut self.silence {
            if samples.iter().all(|&s| s == 0) {
                *silence += samples.len() as f64 / rate as f64;
                self.rate = rate;
                return;
            }
            self.rate = rate;
            pending.resize((*silence * rate as f64).round() as usize * 2, 0);
            self.silence = None;
        }
        if rate == self.rate {
            pending.extend(samples.iter().flat_map(|s| s.to_le_bytes()));
        } else {
            if !self.told {
                self.told = true;
                eprintln!("vpcemu: --wav: the rate changes from {} to {} samples a second: the file stays at {}, and what follows is brought to it by repeating or leaving out samples", self.rate, rate, self.rate);
            }
            for s in samples {
                self.part += self.rate as f64 / rate as f64;
                while self.part >= 1.0 {
                    self.part -= 1.0;
                    pending.extend(s.to_le_bytes());
                }
            }
        }
        let _ = self.file.write_all(pending);
        self.samples += pending.len() as u32 / 2;
    }
    /// At the end of a run without a sound: the silence, at the last rate.
    fn end(&mut self) {
        if let Some(silence) = self.silence.take() {
            let zeros = vec![0u8; (silence * self.rate as f64).round() as usize * 2];
            let _ = self.file.write_all(&zeros);
            self.samples += zeros.len() as u32 / 2;
        }
        self.header();
    }
    fn header(&mut self) {
        let bytes = self.samples * 2;
        let h: [u32; 11] = [0x46464952, 36 + bytes, 0x45564157, 0x20746d66, 16, 0x00010001, self.rate, self.rate * 2, 0x00100002, 0x61746164, bytes];
        let mut raw = Vec::new();
        for w in h {
            raw.extend_from_slice(&w.to_le_bytes());
        }
        let _ = self.file.seek(SeekFrom::Start(0));
        let _ = self.file.write_all(&raw);
        let _ = self.file.seek(SeekFrom::End(0));
    }
}

#[derive(Default)]
struct Cli {
    wav: Option<Wav>,
    pending: Vec<u8>,
    /// Bench-model traces: register writes, head events, sensor writes (lab::Trace order).
    traces: [Option<BufWriter<fs::File>>; 3],
}
fn trace_slot(kind: Trace) -> usize {
    match kind {
        Trace::Writes => 0,
        Trace::Head => 1,
        Trace::Sensor => 2,
    }
}
impl Host for Cli {
    fn log(&mut self, now_ps: u64, pc: u32, message: std::fmt::Arguments) {
        eprintln!("[emu {:9.4}s pc={:08x}] {}", now_ps as f64 / 1e12, pc, message);
    }
    fn uart_line(&mut self, now_ps: u64, line: &[u8]) {
        let mut out = format!("[uart {:9.4}s] ", now_ps as f64 / 1e12).into_bytes();
        out.extend_from_slice(line);
        out.push(b'\n');
        let _ = std::io::stderr().write_all(&out);
    }
    fn audio(&mut self, samples: &[i16], rate: u32) {
        if let Some(wav) = &mut self.wav {
            wav.take(samples, rate, &mut self.pending);
        }
    }
    fn lab_line(&mut self, kind: Trace, line: &str) {
        if let Some(f) = &mut self.traces[trace_slot(kind)] {
            let _ = f.write_all(line.as_bytes());
            let _ = f.write_all(b"\n");
        }
    }
}

fn die(message: impl AsRef<str>) -> ! {
    eprintln!("vpcemu: {}", message.as_ref());
    std::process::exit(2)
}
fn usage() -> ! {
    eprint!(
        "usage: vpcemu [FILE.elf] [options]        (vpcemu --help prints this)\n\
         What the camera starts with:\n\
         \x20 FILE.elf              a program: its RAM contents and entry point, started as tools/ramlaunch.py does\n\
         \x20 --ram ADDR:FILE       initial RAM contents, address in hex (repeatable; after FILE.elf's)\n\
         \x20 --entry ADDR          where to start, in hex (default: FILE.elf's entry point)\n\
         \x20 --flash FILE          contents of the flash (default dumps/stock-flash.bin; the file is never written)\n\
         \x20 Without FILE.elf or --entry the camera is switched on: the BootROM starts what is in the flash, else on the card (--sd), else waits\n\
         \x20 in its USB loader.\n\
         Options:\n\
         \x20 --seconds N           emulated seconds to run (default 10)\n\
         \x20 --flash-skip          the time the flash takes to erase or program passes when the program asks whether it is ready\n\
         \x20 --skip FROM:TO        the program only waits meanwhile: time passes with a tenth of the CPU's work (repeatable)\n\
         \x20 --shot T:FILE.png     screenshot at emulated time T (repeatable)\n\
         \x20 --shot-every S:PREFIX a screenshot every S emulated seconds, PREFIX0000.png ...\n\
         \x20 --key T:NAME:D        press POWER/UP/SHUTTER/BACK/M/PRINT/DOWN at T for D seconds (repeatable)\n\
         \x20 --ladder KIND         keys held together read: own (each key its own resistor, as measured on the camera; default), last\n\
         \x20                                 (only the last one), chain (the lowest hides the others): neither is this camera (re/keys/README.md)\n\
         \x20 --key-value NAME=N    this key alone reads N: a camera with other resistors (repeatable; with --ladder own)\n\
         \x20 --key-camera NAME     the keys of the first camera measured (default) or the second\n\
         \x20 --key-bounce WHICH    presses whose contact opens once more within 0.3 ms: measured (1 in 27, default), always, never\n\
         \x20 --key-noise N         the key ladder's value moves by up to N counts (invented)\n\
         \x20 --wav FILE            write the loudspeaker's samples, at the rate the program first plays sound at\n\
         \x20 --scale N             enlarge screenshots N times\n\
         \x20 --trace               after each screenshot, print cycle count, PC and hashes of picture, RAM and registers\n\
         \x20 --root DIR            the project folder (default: found from the program's own path, else the current folder)\n\
         \x20 --ram-at T:ADDR:FILE   put a file in RAM at emulated time T, address in hex (as writing to a running program over USB)\n\
         \x20 --restart              on a watchdog reset a program asks for, start again from the BootROM (default: stop there)\n\
         \x20 --from-flash           start FILE.elf as the starter in the flash does, with r7 = 'SPIB'\n\
         \x20 --no-flash            the flash is erased\n\
         \x20 --bootrom FILE        another BootROM (default: the camera's, built in); --no-bootrom: none\n\
         \x20 --bootrom-hidden FILE what runs in the BootROM's first KiB, which reads as zeros (default: built in)\n\
         \x20 --flash-id HEX        the flash chip's identity (default 5e4015, this project's camera; another 211646 has 856015)\n\
         \x20 --cache-contents      the caches hold their contents: old code and data are seen where the camera would (core/src/cache.rs) [VPCEMU_CACHE_CONTENTS=1]\n\
         \x20 --after-stock T       the same, and FILE.elf is launched from the stock firmware, T seconds after its power-on\n\
         \x20 --flash-status HHHH   the flash chip's status registers 1 and 2; block protection bits stop programs and erases\n\
         \x20 --flash-locked        the flash chip ignores programs and erases without saying so\n\
         \x20 --flash-ms E,P        the flash chip is busy E ms after a sector erase, P ms after a page program (default 0)\n\
         \x20 --flash-fault A:B:HOW bit B of the flash byte at A (hex) is wont-clear, wont-set or weak\n\
         \x20 --boot-card           without a program: start in the BootROM's card routine (with --sd), whatever is in the flash\n\
         \x20 --sram-noise          without a program: the on-chip RAM starts with noise too\n\
         \x20 --panel-reset         FILE.elf or --entry: the panel is as after its reset (asleep, display off), not as the stock firmware leaves it\n\
         \x20 --uart-pin            show only the UART text that leaves the chip by a pin (PA7), as a cable on the camera would\n\
         \x20 --register-names      print every register's number and its name in the hardware reference, and end\n\
         \x20 --guard-boot          without a program: judge the writes as for a program (for our own flash images, not the stock one)\n\
         \x20 --flash-out FILE      at the end, write the 2 MiB flash there if the firmware changed it (never over the image it came from)\n\
         \x20 --ram-zero, -v, -vv\n\
         \x20 --no-watchdog         go on when the watchdog expires (default: stop there; the camera would restart)\n\
         \x20 --no-guard            carry out writes that could damage the camera (default: refuse them and stop; core/src/guard.rs)\n\
         \x20 --allow-flash-writes  let a program write the emulated SPI flash\n\
         \x20 --long-print          let the print head's supply stay on for more than 20 s, as long as it prints\n\
         \x20 --profile             sample the PC (VPC_PROFILE_OUT=FILE writes \"pc count\" lines)\n\
         \x20 --code-trace FROM:TO:FILE  the code lines the CPU goes through between two times (s), in order: for ../tools/code_order.py\n\
         \x20 --dump ADDR:LEN:FILE  write LEN bytes of memory at ADDR (hex) to FILE, raw, at the end of the run\n\
         \x20 --pc-trace A,B,...   log each execution of these PCs (hex) with r3..r6, r9 (slow)\n\
         \x20 --watch LO:HI         log CPU stores in [LO, HI) (hex); needs a build with --features watch\n\
         bench models (lab.rs; all off by default; the environment variable in brackets is an alias):\n\
         \x20 --wtrace FILE         every register write: time pc register old new [VPCEMU_WTRACE]\n\
         \x20 --spr A=V,...         register start values, hex [VPCEMU_SPR]\n\
         \x20 --adc1 N              ADC channel 1 (head thermistor) reads N [VPCEMU_ADC1]\n\
         \x20 --adc1-at T:N         ... and N from emulated time T on; several steps may be given [VPCEMU_ADC1_AT]\n\
         \x20 --clock DATE          the clock reads DATE at the start, 2026-12-31T23:59:00 (else 2026-12-24T12:00:00)\n\
         \x20 --alarm-wake          without a program: switched on by the clock's alarm instead of a key [VPCEMU_ALARM_WAKE=1]\n\
         \x20 --timer3              nothing any more: timers 1 to 3 always count [VPCEMU_TIMER3=1]\n\
         \x20 --paper-sensor MODE   paper sensor on PA7 powered by PB6: present, none, out:T [VPCEMU_PAPER]\n\
         \x20 --head-log FILE       the invented thermal head's events (P M L S X lines) [VPCEMU_HEAD]\n\
         \x20 --paper FILE.png      the printed paper strip at the end of the run (dot 383 left, first line on top; --scale)\n\
         \x20 --i2c W:R:V           an invented I2C device at write address W answering V for register R [VPCEMU_I2C]\n\
         \x20 --sensors             two invented ID 39 sensors at I2C 42 [VPCEMU_SENSOR=1]\n\
         \x20 --sensor-log FILE     the register writes they receive [VPCEMU_SENSOR_LOG]\n\
         \x20 --dvp, --dvp-ms MS, --dvp-stall N  the invented sensor input [VPCEMU_DVP=1, VPCEMU_DVP_MS, VPCEMU_DVP_STALL]\n\
         \x20 --te-ms MS            the panel's TE (tearing-effect) line, one event per MS (invented) [VPCEMU_TE_MS]\n\
         \x20 --sd FILE             an invented SD card holding this image (whole card, sector 0 first; SDHC, size rounded up to 512 KiB) [VPCEMU_SD]\n\
         \x20 --sd-out FILE         at the end, write the card image there if the image wrote to it [VPCEMU_SD_OUT]\n\
         \x20 --sd-eject T          the card is taken out at emulated time T: it answers nothing from then on [VPCEMU_SD_EJECT]\n\
         \x20 --sd-old 1            a card from before SDHC, up to 1 GB [VPCEMU_SD_OLD]\n\
         \x20 --sd-busy N           the card is busy N microseconds after each sector written [VPCEMU_SD_BUSY]\n\
         \x20 --sd-stall N          the card is busy N milliseconds after every 500th sector and every 50th writing [VPCEMU_SD_STALL]\n\
         \x20 --sd-fail N           one transfer in N fails [VPCEMU_SD_FAIL]\n\
         \x20 --usb DIR             a USB host on the cable (core/src/usbhost.rs); what it receives is written to DIR\n\
         \x20 --usb-reader          ... which reads a write-protected disk again and again, and asks for the log by vendor requests\n\
         \x20 --usb-reader-blocks N ... only its first N blocks\n\
         \x20 --usb-video T         ... and at T opens the video of a camera that is a disk and a webcam at once\n\
         \x20 --usb-keep            ... which does not eject the disk it may write\n\
         \x20 --usb-leave T:HOW     ... and at T sends the camera to its loader: vendor (request) or scsi (command 0xDA)\n\
         \x20 --scene FILE          the sensor input sends this 640 x 480 picture (binary PGM, raw luma, or colour PPM) instead of its test pattern\n\
         \x20 --scene-at T:FILE     ... and this one (grey) from emulated time T on; several steps may be given\n\
         \x20 --selfie-scene FILE   the same for the selfie lens (sensor 1) alone; without it both lenses see --scene\n\
         \x20 (VPCEMU_DUMP=ADDR:LEN:FILE is --dump with LEN in decimal, as in the C copies)\n"
    );
    std::process::exit(2)
}
/// A 640 x 480 grey picture: a binary PGM (P5, maxval 255) or 307200 raw bytes.
/// A 640 x 480 colour picture: a binary PPM (P6, maxval 255) as full-range BT.601 luma and V, U pairs on a 320 x 240
/// grid (the average of each 2 x 2 block), the way the camera's NV21 frames carry it.
fn scene_ppm(data: &[u8]) -> Result<(Vec<u8>, Vec<u8>), String> {
    let (mut fields, mut i) = (Vec::new(), 2);
    while fields.len() < 3 && i < data.len() {
        while i < data.len() && data[i].is_ascii_whitespace() {
            i += 1;
        }
        let start = i;
        while i < data.len() && data[i].is_ascii_digit() {
            i += 1;
        }
        fields.push(std::str::from_utf8(&data[start..i]).ok().and_then(|t| t.parse::<usize>().ok()).ok_or("bad PPM header")?);
    }
    i += 1;
    if fields.len() != 3 || fields[0] != 640 || fields[1] != 480 || fields[2] != 255 || data.len() < i + 640 * 480 * 3 {
        return Err("expected a 640 x 480 binary PPM with maxval 255".into());
    }
    let px = &data[i..];
    let rgb = |x: usize, y: usize| {
        let o = (y * 640 + x) * 3;
        (px[o] as f32, px[o + 1] as f32, px[o + 2] as f32)
    };
    let mut luma = vec![0u8; 640 * 480];
    let mut vu = vec![0u8; 320 * 240 * 2];
    for y in 0..480 {
        for x in 0..640 {
            let (r, g, b) = rgb(x, y);
            luma[y * 640 + x] = (0.299 * r + 0.587 * g + 0.114 * b + 0.5).clamp(0.0, 255.0) as u8;
        }
    }
    for y in 0..240 {
        for x in 0..320 {
            let (mut r, mut g, mut b) = (0.0, 0.0, 0.0);
            for (dx, dy) in [(0, 0), (1, 0), (0, 1), (1, 1)] {
                let p = rgb(x * 2 + dx, y * 2 + dy);
                r += p.0 / 4.0;
                g += p.1 / 4.0;
                b += p.2 / 4.0;
            }
            let v = 0.5 * r - 0.4187 * g - 0.0813 * b + 128.0;
            let u = -0.1687 * r - 0.3313 * g + 0.5 * b + 128.0;
            vu[(y * 320 + x) * 2] = (v + 0.5).clamp(0.0, 255.0) as u8;
            vu[(y * 320 + x) * 2 + 1] = (u + 0.5).clamp(0.0, 255.0) as u8;
        }
    }
    Ok((luma, vu))
}
fn scene_luma(data: &[u8]) -> Result<Vec<u8>, String> {
    const N: usize = 640 * 480;
    if data.len() == N {
        return Ok(data.to_vec());
    }
    if !data.starts_with(b"P5") {
        return Err("not a binary PGM (P5) nor 640 x 480 raw luma".into());
    }
    // header: P5, width, height, maxval, separated by whitespace (comments allowed), then one whitespace byte
    let (mut fields, mut i) = (Vec::new(), 2);
    while fields.len() < 3 && i < data.len() {
        while i < data.len() && (data[i].is_ascii_whitespace() || data[i] == b'#') {
            if data[i] == b'#' {
                while i < data.len() && data[i] != b'\n' {
                    i += 1;
                }
            } else {
                i += 1;
            }
        }
        let start = i;
        while i < data.len() && data[i].is_ascii_digit() {
            i += 1;
        }
        fields.push(std::str::from_utf8(&data[start..i]).ok().and_then(|t| t.parse::<usize>().ok()).ok_or("bad PGM header")?);
    }
    if fields != [640, 480, 255] {
        return Err(format!("the picture must be 640 x 480 with maxval 255, not {:?}", fields));
    }
    let pixels = &data[i + 1..];
    if pixels.len() < N {
        return Err("the PGM is short".into());
    }
    Ok(pixels[..N].to_vec())
}
/// The project folder: the first ancestor of the program (or of the current folder) that holds the firmware tree.
fn find_root() -> PathBuf {
    let starts = [std::env::current_exe().ok().and_then(|p| p.canonicalize().ok()), std::env::current_dir().ok()];
    for start in starts.into_iter().flatten() {
        for dir in start.ancestors() {
            if dir.join("dumps").is_dir() {
                return dir.to_path_buf();
            }
        }
    }
    PathBuf::from(".")
}

struct Shot {
    at: f64,
    path: String,
    done: bool,
}
struct Run {
    emu: Emu<Cli>,
    keys: Keys,
    /// Files to put in RAM: time, address, contents.
    loads: Vec<(f64, u32, Vec<u8>)>,
    /// The sensor input's later pictures.
    scenes: Vec<(f64, Vec<u8>)>,
    shots: Vec<Shot>,
    shot_every: f64,
    shot_prefix: String,
    shot_seq: u32,
    shot_next: f64,
    scale: usize,
    trace: bool,
    profile: Option<std::collections::HashMap<u32, u32>>,
    pc_trace: Vec<u32>,
    code_trace: Option<(f64, f64, String)>,
    /// `--restart`.
    restart: bool,
    /// `--skip`.
    skip: Vec<(f64, f64)>,
}
impl Run {
    /// Writes what `--code-trace` recorded, 32-bit little-endian addresses, and stops recording.
    fn save_code_trace(&mut self) {
        if let (Some((_, _, path)), Some(lines)) = (self.code_trace.take(), self.emu.code_trace.take()) {
            let bytes: Vec<u8> = lines.iter().flat_map(|pc| pc.to_le_bytes()).collect();
            match fs::write(&path, bytes) {
                Ok(()) => eprintln!("[code-trace] {} lines in {}", lines.len(), path),
                Err(e) => eprintln!("[code-trace] {}: {}", path, e),
            }
        }
    }
    fn screenshot(&mut self, path: &str) {
        let mut image = vec![0u32; VIEW_W * VIEW_H];
        self.emu.render_argb(&mut image);
        match png::write(path, &image, VIEW_W, VIEW_H, self.scale) {
            Err(_) => eprintln!("vpcemu: cannot write {}", path),
            Ok(()) => eprintln!("[shot {:9.4}s] {}", self.emu.now(), path),
        }
        if self.trace {
            let e = &self.emu;
            eprintln!(
                "[trace] t_ps={} cycles={} pc={:08x} fb={:016x} ram={:016x} regs={:016x} frames={} pixels={}",
                e.now_ps(), e.cycles, e.pc, e.hash_picture(), e.hash_ram(), e.hash_regs(), e.frames_dma, e.panel_pixels()
            );
        }
    }
    fn schedule(&mut self, t: f64) {
        self.keys.drive(&mut self.emu);
        let emu = &mut self.emu;
        self.loads.retain(|(at, address, data)| {
            if t < *at {
                return true;
            }
            match emu.mem_mut(*address, data.len() as u32) {
                Some(memory) => memory.copy_from_slice(data),
                None => die(format!("--ram-at: {:08x} + {} is outside memory", address, data.len())),
            }
            false
        });
        self.scenes.retain(|(at, luma)| {
            if t >= *at {
                emu.set_scene(luma);
            }
            t < *at
        });
        for i in 0..self.shots.len() {
            if !self.shots[i].done && t >= self.shots[i].at {
                self.shots[i].done = true;
                let path = self.shots[i].path.clone();
                self.screenshot(&path);
            }
        }
        if self.shot_every > 0.0 && t >= self.shot_next {
            let path = format!("{}{:04}.png", self.shot_prefix, self.shot_seq);
            self.shot_seq += 1;
            self.screenshot(&path);
            self.shot_next += self.shot_every;
        }
    }
    /// Run the CPU for the given emulated time, in one-millisecond slices.
    fn advance(&mut self, seconds: f64) {
        let end = self.emu.now_ps() + (seconds * 1e12) as u64;
        while self.emu.now_ps() < end {
            if self.restart && self.emu.stop_reason == STOP_WDT_RESET {
                eprintln!("vpcemu: [{:.4} s] restarting from the flash", self.emu.now());
                self.emu.watchdog_restart();
            }
            if self.emu.stop_reason != 0 {
                break;
            }
            self.schedule(self.emu.now());
            // in steps of 10 ms with a millisecond of CPU between them: a program extends short counters, feeds its watchdog and does what falls due
            let now = self.emu.now();
            if let Some((_, to)) = self.skip.iter().find(|(from, to)| (*from..*to).contains(&now)) {
                self.emu.pass(((to - now).min(0.01) * 1e12) as u64);
            }
            if let Some((from, to, _)) = &self.code_trace {
                if self.emu.code_trace.is_none() && self.emu.now() >= *from && self.emu.now() < *to {
                    self.emu.code_trace = Some(Vec::new());
                } else if self.emu.code_trace.is_some() && self.emu.now() >= *to {
                    self.save_code_trace();
                }
            }
            if !self.pc_trace.is_empty() {
                let list = self.pc_trace.clone();
                self.emu.step_slice_hooked(|e| {
                    if list.contains(&e.pc) {
                        eprintln!("[pc {:9.4}s] {:08x} r2={:08x} r3={:08x} r4={:08x} r5={:08x} r6={:08x} r9={:08x} r12={:08x} r15={:08x} r18={:08x} r20={:08x} [r3]={:08x} [r3+4]={:08x}", e.now(), e.pc, e.r[2], e.r[3], e.r[4], e.r[5], e.r[6], e.r[9], e.r[12], e.r[15], e.r[18], e.r[20], e.peek32(e.r[3]), e.peek32(e.r[3].wrapping_add(4)));
                    }
                });
                continue;
            }
            match &mut self.profile {
                Some(profile) => {
                    // VPC_PROFILE_FROM / VPC_PROFILE_TO (seconds) limit the sampled window
                    let t = self.emu.now();
                    let from: f64 = std::env::var("VPC_PROFILE_FROM").ok().and_then(|v| v.parse().ok()).unwrap_or(0.0);
                    let to: f64 = std::env::var("VPC_PROFILE_TO").ok().and_then(|v| v.parse().ok()).unwrap_or(1e9);
                    if t >= from && t < to {
                        self.emu.step_slice_sampled(50, |pc| *profile.entry(pc).or_insert(0) += 1)
                    } else {
                        self.emu.step_slice()
                    }
                }
                None => self.emu.step_slice(),
            }
        }
    }
}

fn main() {
    let mut args: Vec<String> = std::env::args().collect();
    let program = match args.get(1).map(String::as_str) {
        Some(a) if !a.starts_with('-') => Some(args.remove(1)),
        _ => None,
    };
    let mut lab = LabOptions::default();
    let mut clock = None;
    let mut lab_on = false;
    let mut trace_files: [Option<String>; 3] = [None, None, None];
    let mut paper_png: Option<String> = None;
    let mut sd_out: Option<String> = None;
    let mut usb_out: Option<String> = None;
    let mut usb_reader = false;
    let mut usb_reader_blocks = None;
    let mut usb_keep = false;
    let mut usb_video = None;
    let mut usb_pipe = false;
    let (mut restart, mut from_flash) = (false, false);
    let mut usb_leave: Option<(u64, vpc_core::UsbLeave)> = None;
    let mut flash_out: Option<String> = None;
    let mut flash_id: Option<[u8; 3]> = None;
    let mut flash_times = (0, 0);
    let (mut flash_status, mut flash_locked, mut flash_fault) = (None::<[u8; 2]>, false, None);
    // the C copies' environment variables
    for (name, value) in std::env::vars() {
        let Some(key) = name.strip_prefix("VPCEMU_") else { continue };
        match key {
            "DUMP" => {}
            "WTRACE" => trace_files[0] = Some(value.clone()),
            "HEAD" => trace_files[1] = Some(value.clone()),
            "SENSOR_LOG" => trace_files[2] = Some(value.clone()),
            "SD" => {
                lab.sd_image = Some(fs::read(&value).unwrap_or_else(|_| die(format!("cannot open {}", value))));
                lab_on = true;
                continue;
            }
            "SD_OUT" => {
                sd_out = Some(value.clone());
                continue;
            }
            _ => {}
        }
        if !matches!(key, "DUMP" | "CACHE_CONTENTS") {
            lab.set(key, &value).unwrap_or_else(|e| die(format!("{}: {}", name, e)));
            lab_on = true;
        }
    }
    let mut root: Option<PathBuf> = None;
    let (mut flash, mut bootrom, mut hidden): (Option<String>, Option<String>, Option<String>) = (None, None, None);
    let (mut no_flash, mut no_bootrom, mut ram_zero, mut trace, mut profile, mut no_watchdog, mut no_guard, mut flash_writes) =
        (false, false, false, false, false, false, false, false);
    let (mut from_card, mut sram_noise, mut judge) = (false, false, false);
    let (mut uart_pin, mut panel_reset, mut long_print) = (false, false, false);
    let (mut cache_contents, mut after_stock) = (std::env::var_os("VPCEMU_CACHE_CONTENTS").is_some_and(|v| v != "0" && !v.is_empty()), None::<f64>);
    let (mut seconds, mut verbose, mut scale) = (0.0f64, 0u8, 1usize);
    let mut wav_path: Option<String> = None;
    let mut code_trace = None;
    let mut skip = Vec::new();
    let mut flash_skip = false;
    let mut keys = Keys::default();
    let mut shots = Vec::new();
    let mut dumps: Vec<(u32, u32, String)> = Vec::new();
    let mut scenes: Vec<(f64, Vec<u8>)> = Vec::new();
    let (mut ram, mut loads): (Vec<(u32, Vec<u8>)>, Vec<(f64, u32, Vec<u8>)>) = (Vec::new(), Vec::new());
    let mut entry_at: Option<u32> = None;
    let mut watch = (0u32, 0u32);
    let mut pc_trace: Vec<u32> = Vec::new();
    let (mut shot_every, mut shot_prefix) = (0.0f64, String::new());
    let mut i = 1;
    while i < args.len() {
        let a = args[i].as_str();
        let mut value = || {
            i += 1;
            args.get(i).cloned().unwrap_or_else(|| usage())
        };
        match a {
            "--seconds" => seconds = value().parse().unwrap_or_else(|_| usage()),
            "--flash-skip" => flash_skip = true,
            "--skip" => {
                let v = value();
                let window = v.split_once(':').and_then(|(from, to)| Some((from.parse().ok()?, to.parse().ok()?)));
                skip.push(window.unwrap_or_else(|| usage()));
            }
            "--shot" => {
                let v = value();
                let (t, path) = v.split_once(':').unwrap_or_else(|| usage());
                shots.push(Shot { at: t.parse().unwrap_or_else(|_| usage()), path: path.to_string(), done: false });
            }
            "--shot-every" => {
                let v = value();
                let (t, prefix) = v.split_once(':').unwrap_or_else(|| usage());
                shot_every = t.parse().unwrap_or_else(|_| usage());
                shot_prefix = prefix.to_string();
            }
            "--key" => {
                let v = value();
                let parts: Vec<&str> = v.split(':').collect();
                if parts.len() != 3 {
                    usage();
                }
                let at: f64 = parts[0].parse().unwrap_or_else(|_| usage());
                let d: f64 = parts[2].parse().unwrap_or_else(|_| usage());
                keys.script.push((at, at + d, key_index(parts[1]).unwrap_or_else(|| usage())));
            }
            "--ladder" => keys.ladder = vpc_core::Ladder::from_name(&value()).unwrap_or_else(|| usage()),
            "--key-value" => {
                let v = value();
                let (name, n) = v.split_once('=').unwrap_or_else(|| usage());
                let n = n.parse().ok().filter(|n| (1.0..1023.0).contains(n)).unwrap_or_else(|| usage());
                keys.set_value(key_index(name).unwrap_or_else(|| usage()), n);
            }
            "--key-camera" => {
                if !keys.set_camera(&value()) {
                    usage()
                }
            }
            "--key-bounce" => keys.bounce = vpc_core::Bounce::from_name(&value()).unwrap_or_else(|| usage()),
            "--key-noise" => keys.noise = value().parse().unwrap_or_else(|_| usage()),
            "--wav" => wav_path = Some(value()),
            "--scale" => {
                scale = value().parse().unwrap_or_else(|_| usage());
                if !(1..=8).contains(&scale) {
                    usage();
                }
            }
            "--root" => root = Some(PathBuf::from(value())),
            "--flash" => flash = Some(value()),
            "--bootrom" => bootrom = Some(value()),
            "--bootrom-hidden" => hidden = Some(value()),
            "--no-flash" => no_flash = true,
            "--restart" => restart = true,
            "--from-flash" => from_flash = true,
            "--no-bootrom" => no_bootrom = true,
            "--cache-contents" => cache_contents = true,
            "--after-stock" => after_stock = Some(value().parse().unwrap_or_else(|_| usage())),
            "--boot-card" => from_card = true,
            "--uart-pin" => uart_pin = true,
            "--register-names" => {
                for (number, name) in vpc_core::regnames::NAMES {
                    println!("{number:04x} {name}");
                }
                std::process::exit(0);
            }
            "--panel-reset" => panel_reset = true,
            "--sram-noise" => sram_noise = true,
            "--guard-boot" => judge = true,
            "--ram-zero" => ram_zero = true,
            "--no-watchdog" => no_watchdog = true,
            "--no-guard" => no_guard = true,
            "--long-print" => long_print = true,
            "--allow-flash-writes" => flash_writes = true,
            "--trace" => trace = true,
            "--profile" => profile = true,
            "--code-trace" => {
                let v = value();
                let part: Vec<&str> = v.splitn(3, ':').collect();
                match (part.first().and_then(|t| t.parse().ok()), part.get(1).and_then(|t| t.parse().ok()), part.get(2)) {
                    (Some(from), Some(to), Some(file)) => code_trace = Some((from, to, file.to_string())),
                    _ => usage(),
                }
            }
            "--pc-trace" => {
                // ADDR,ADDR,...: log every execution of these instructions with r3..r6, r9 (slow; debugging)
                pc_trace = value().split(',').map(|t| u32::from_str_radix(t.trim_start_matches("0x"), 16).unwrap_or_else(|_| usage())).collect();
            }
            "--watch" => {
                // LO:HI, hex: log the first store from each PC into [LO, HI) (needs the `watch` feature)
                let v = value();
                let (lo, hi) = v.split_once(':').unwrap_or_else(|| usage());
                let p = |t: &str| u32::from_str_radix(t.trim_start_matches("0x"), 16).unwrap_or_else(|_| usage());
                watch = (p(lo), p(hi));
            }
            "--ram" => {
                let v = value();
                let (a, file) = v.split_once(':').unwrap_or_else(|| usage());
                let a = u32::from_str_radix(a.trim_start_matches("0x"), 16).unwrap_or_else(|_| usage());
                ram.push((a, fs::read(file).unwrap_or_else(|_| die(format!("cannot open {}", file)))));
            }
            "--entry" => entry_at = Some(u32::from_str_radix(value().trim_start_matches("0x"), 16).unwrap_or_else(|_| usage())),
            "--ram-at" => {
                let v = value();
                let parts: Vec<&str> = v.splitn(3, ':').collect();
                if parts.len() != 3 {
                    usage();
                }
                let at: f64 = parts[0].parse().unwrap_or_else(|_| usage());
                let a = u32::from_str_radix(parts[1].trim_start_matches("0x"), 16).unwrap_or_else(|_| usage());
                loads.push((at, a, fs::read(parts[2]).unwrap_or_else(|_| die(format!("cannot open {}", parts[2])))));
            }
            "--dump" => {
                // ADDR:LEN:FILE, hex, written at the end of the run (stock-mode debugging)
                let v = value();
                let parts: Vec<&str> = v.splitn(3, ':').collect();
                if parts.len() != 3 {
                    usage();
                }
                let a = u32::from_str_radix(parts[0].trim_start_matches("0x"), 16).unwrap_or_else(|_| usage());
                let n = u32::from_str_radix(parts[1].trim_start_matches("0x"), 16).unwrap_or_else(|_| usage());
                dumps.push((a, n, parts[2].to_string()));
            }
            "-v" => verbose = 1,
            "-vv" => verbose = 2,
            "--paper" => {
                paper_png = Some(value());
                lab.paper = true;
                lab_on = true;
            }
            "--wtrace" | "--spr" | "--adc1" | "--adc1-at" | "--paper-sensor" | "--head-log" | "--i2c" | "--sensor-log" | "--dvp-ms"
            | "--dvp-stall" | "--te-ms" | "--sd-eject" | "--sd-old" | "--sd-busy" | "--sd-stall" | "--sd-fail" => {
                let v = value();
                let key = match a {
                    "--paper-sensor" => "PAPER".to_string(),
                    "--head-log" => "HEAD".to_string(),
                    _ => a[2..].replace('-', "_").to_ascii_uppercase(),
                };
                match key.as_str() {
                    "WTRACE" => trace_files[0] = Some(v.clone()),
                    "HEAD" => trace_files[1] = Some(v.clone()),
                    "SENSOR_LOG" => trace_files[2] = Some(v.clone()),
                    _ => {}
                }
                lab.set(&key, &v).unwrap_or_else(|e| die(format!("{}: {}", a, e)));
                lab_on = true;
            }
            "--sd" => {
                let file = value();
                lab.sd_image = Some(fs::read(&file).unwrap_or_else(|_| die(format!("cannot open {}", file))));
                lab_on = true;
            }
            "--sd-out" => sd_out = Some(value()),
            "--usb" => usb_out = Some(value()),
            "--usb-reader" => usb_reader = true,
            "--usb-reader-blocks" => usb_reader_blocks = Some(value().parse().unwrap_or_else(|_| usage())),
            "--usb-keep" => usb_keep = true,
            "--usb-video" => usb_video = Some((value().parse::<f64>().unwrap_or_else(|_| usage()) * 1000.0) as u64),
            "--usb-pipe" => usb_pipe = true,
            "--usb-leave" => {
                let v = value();
                let (at, how) = v.split_once(':').unwrap_or_else(|| usage());
                let how = match how {
                    "vendor" => vpc_core::UsbLeave::Vendor,
                    "scsi" => vpc_core::UsbLeave::Scsi,
                    _ => usage(),
                };
                usb_leave = Some(((at.parse::<f64>().unwrap_or_else(|_| usage()) * 1000.0) as u64, how));
            }
            "--scene" | "--selfie-scene" => {
                let file = value();
                let data = fs::read(&file).unwrap_or_else(|_| die(format!("cannot open {}", file)));
                let (y, vu) = if data.starts_with(b"P6") {
                    scene_ppm(&data).map(|(y, vu)| (y, Some(vu)))
                } else {
                    scene_luma(&data).map(|y| (y, None))
                }
                .unwrap_or_else(|e| die(format!("{}: {}", file, e)));
                if a == "--scene" {
                    (lab.scene, lab.scene_vu) = (Some(y), vu);
                } else {
                    (lab.selfie, lab.selfie_vu) = (Some(y), vu);
                }
                lab_on = true;
            }
            "--scene-at" => {
                let v = value();
                let (at, file) = v.split_once(':').unwrap_or_else(|| usage());
                let data = fs::read(file).unwrap_or_else(|_| die(format!("cannot open {}", file)));
                let luma = scene_luma(&data).unwrap_or_else(|e| die(format!("{}: {}", file, e)));
                scenes.push((at.parse().unwrap_or_else(|_| usage()), luma));
                lab_on = true;
            }
            "--clock" => clock = Some(clock_seconds(&value()).unwrap_or_else(|| usage())),
            "--flash-out" => flash_out = Some(value()),
            "--flash-status" => {
                let v = value();
                let n = u16::from_str_radix(&v, 16).ok().filter(|_| v.len() == 4).unwrap_or_else(|| usage());
                flash_status = Some(n.to_be_bytes());
            }
            "--flash-locked" => flash_locked = true,
            "--flash-ms" => {
                let v = value();
                let ps = |s: &str| s.parse::<f64>().ok().filter(|&ms| (0.0..10_000.0).contains(&ms)).map(|ms| (ms * 1e9) as u64);
                let Some((Some(erase), Some(page))) = v.split_once(',').map(|(e, p)| (ps(e), ps(p))) else { usage() };
                flash_times = (erase, page);
            }
            "--flash-fault" => {
                let v = value();
                let mut part = v.split(':');
                let at = part.next().and_then(|s| u32::from_str_radix(s, 16).ok()).filter(|&a| a < 0x20_0000);
                let bit = part.next().and_then(|s| s.parse::<u8>().ok()).filter(|&b| b < 8);
                let how = match part.next() {
                    Some("wont-clear") => Some(vpc_core::FlashFault::WontClear),
                    Some("wont-set") => Some(vpc_core::FlashFault::WontSet),
                    Some("weak") => Some(vpc_core::FlashFault::Weak),
                    _ => None,
                };
                let (Some(at), Some(bit), Some(how)) = (at, bit, how) else { usage() };
                flash_fault = Some((at, bit, how));
            }
            "--flash-id" => {
                let v = value();
                let n = u32::from_str_radix(&v, 16).ok().filter(|_| v.len() == 6).unwrap_or_else(|| usage());
                flash_id = Some([(n >> 16) as u8, (n >> 8) as u8, n as u8]);
            }
            "--timer3" | "--alarm-wake" | "--sensors" | "--dvp" => {
                lab.set(if a == "--sensors" { "SENSOR" } else { &a[2..] }.replace('-', "_").to_ascii_uppercase().as_str(), "1").unwrap_or_else(|e| die(e));
                lab_on = true;
            }
            _ => usage(),
        }
        i += 1;
    }
    let root = root.unwrap_or_else(find_root);
    let path = |given: Option<String>, default: &str| given.unwrap_or_else(|| root.join(default).to_string_lossy().into_owned());
    let flash = path(flash, "dumps/stock-flash.bin");
    // the built-in BootROM, or the files given in place of its parts
    let given = |p: &Option<String>| p.as_ref().map(|p| fs::read(p).unwrap_or_else(|e| die(format!("{}: {}", p, e))));
    let (rom, rom_hidden) = (given(&bootrom), given(&hidden));
    let set_rom = |emu: &mut Emu<Cli>| {
        if rom.is_some() || rom_hidden.is_some() {
            emu.load_rom(rom.as_deref().unwrap_or(vpc_core::BOOTROM), rom_hidden.as_deref().unwrap_or(vpc_core::BOOTROM_HIDDEN));
        }
    };
    let bootrom = bootrom.as_deref().unwrap_or("built in");

    if let Ok(spec) = std::env::var("VPCEMU_DUMP") {
        // ADDR(hex):LEN(decimal):FILE, as the preview copy of the C emulator took it
        let parts: Vec<&str> = spec.splitn(3, ':').collect();
        if parts.len() == 3 {
            if let (Ok(a), Ok(n)) = (u32::from_str_radix(parts[0], 16), parts[1].parse::<u32>()) {
                dumps.push((a, n, parts[2].to_string()));
            }
        }
    }
    if let Some(out) = &flash_out {
        // the dump in the repository is the camera's restore image
        let same = |p: &Path| matches!((fs::canonicalize(out), fs::canonicalize(p)), (Ok(a), Ok(b)) if a == b);
        if same(Path::new(&flash)) || same(&root.join("dumps/stock-flash.bin")) {
            die(format!("--flash-out {}: this is the flash image itself; choose another file", out));
        }
    }
    let mut emu = Emu::new(Cli::default());
    emu.watchdog = !no_watchdog;
    (emu.guard.on, emu.guard.flash_writes) = (!no_guard, flash_writes);
    emu.guard.long_print |= long_print;
    if let Some(id) = flash_id {
        emu.flash_id = id;
    }
    if let Some(status) = flash_status {
        emu.flash_status = status;
    }
    (emu.flash_locked, emu.flash_fault, emu.flash_times) = (flash_locked, flash_fault, flash_times);
    emu.flash_skip = flash_skip;
    emu.verbose = verbose;
    emu.uart_pin_only = uart_pin;
    emu.watch = watch;
    for (k, path) in trace_files.iter().enumerate() {
        if let Some(path) = path {
            let f = fs::File::create(path).unwrap_or_else(|_| die(format!("cannot write {}", path)));
            emu.host.traces[k] = Some(BufWriter::new(f));
        }
    }
    if usb_out.is_some() {
        emu.usb_attach();
        if let Some(ms) = usb_video {
            emu.usb_video_at(ms);
        }
        if usb_keep {
            emu.usb_keep();
        }
        if usb_reader {
            emu.usb_reader(usb_leave);
            if let Some(blocks) = usb_reader_blocks {
                emu.usb_reader_blocks(blocks);
            }
        }
    }
    if lab_on {
        emu.set_lab(lab);
    }
    set_rom(&mut emu);
    if no_bootrom {
        emu.remove_rom();
    }
    if !no_flash {
        match fs::read(&flash) {
            Ok(data) if data.len() == vpc_core::FLASH_SIZE as usize => emu.load_flash(&data),
            _ => eprintln!("vpcemu: no flash image at {}: the SPI flash reads ff", flash),
        }
    }
    if let Some(p) = &wav_path {
        let file = fs::File::create(p).unwrap_or_else(|_| die(format!("cannot write {}", p)));
        let mut wav = Wav { file, samples: 0, rate: 16000, silence: Some(0.0), part: 0.0, told: false };
        wav.header();
        emu.host.wav = Some(wav);
    }

    if !ram_zero {
        launch::fill_noise(&mut emu);
    }
    if cache_contents {
        emu.enable_cache_contents();
    }
    if let Some(seconds) = after_stock {
        let mut before = Emu::new(Cli::default());
        set_rom(&mut before);
        match fs::read(root.join("dumps/stock-flash.bin")) {
            Ok(image) => before.load_flash(&image),
            _ => die("--after-stock needs the stock flash image"),
        }
        before.enable_cache_contents();
        launch::fill_noise(&mut before);
        before.stock_reset();
        while before.now() < seconds {
            before.step_slice();
            if before.stop_reason != 0 {
                die("--after-stock: the stock firmware stopped");
            }
        }
        emu.launched_from(&before);
    }
    let mut entry = entry_at;
    if let Some(program) = &program {
        eprintln!("launching {}", program);
        let file = fs::read(program).unwrap_or_else(|_| die(format!("cannot open {}", program)));
        let own = launch::load(&mut emu, &file, &mut |line| eprintln!("{}", line)).unwrap_or_else(|e| die(format!("{}: {}", program, e)));
        entry = entry.or(Some(own));
    } else if entry.is_some() {
        launch::stock_leaves(&mut emu); // a start in RAM finds the same whatever put the program there
    }
    for (address, data) in &ram {
        emu.mem_mut(*address, data.len() as u32).unwrap_or_else(|| die(format!("--ram: {:08x} + {} is outside memory", address, data.len()))).copy_from_slice(data);
        eprintln!("  RAM 0x{:08x} {} bytes", address, data.len());
    }
    match entry {
        Some(entry) => {
            emu.enter(entry, DDR_BASE);
            if panel_reset {
                emu.panel_not_set_up();
            }
            if from_flash {
                emu.r[7] = u32::from_be_bytes(*b"SPIB");
            }
            eprintln!("  entry 0x{:08x}", entry);
        }
        None => {
            if no_bootrom {
                die("without a program the camera starts in its BootROM: it cannot do without");
            }
            let flash = if no_flash { "erased" } else { flash.as_str() };
            emu.stock_reset();
            if sram_noise {
                launch::fill_sram_noise(&mut emu);
            }
            emu.guard.judge_boot = judge;
            if from_card {
                emu.start_at_card();
                eprintln!("power-on: BootROM {}, started in its card routine; flash {}", bootrom, flash);
            } else {
                eprintln!("power-on: BootROM {}, flash {}", bootrom, flash);
            }
        }
    }

    if let Some(seconds) = clock {
        emu.set_clock(seconds);
    }

    let mut run = Run { emu, keys, loads, scenes, shots, shot_every, shot_prefix, shot_seq: 0, shot_next: shot_every, scale, trace, profile: if profile { Some(Default::default()) } else { None }, pc_trace: pc_trace.clone(), code_trace, restart, skip };
    if usb_pipe {
        pipe(&mut run);
    }
    finish(&mut run, if usb_pipe { 0.001 } else { seconds });
    run.save_code_trace();
    if entry.is_none() {
        eprintln!("vpcemu: interrupts by line {:?}, enabled lines {:08x}", run.emu.stock_irq_counts(), run.emu.stock_irq_enabled());
    }
    end_of_run(&mut run, &dumps, paper_png.as_deref(), sd_out.as_deref(), flash_out.as_deref(), usb_out.as_deref());
}

/// The clock chip's count for `2026-12-31T23:59:00`: seconds since the start of 2000, good to 2099.
fn clock_seconds(date: &str) -> Option<u32> {
    let n: Vec<u32> = date.split(['-', 'T', ':']).map(|s| s.parse().ok()).collect::<Option<_>>()?;
    let [year @ 2000..=2099, month @ 1..=12, day, hour @ 0..=23, minute @ 0..=59, second @ 0..=59] = n[..] else { return None };
    let leap = year % 4 == 0;
    let length = |m: u32| match m { 2 => 28 + leap as u32, 4 | 6 | 9 | 11 => 30, _ => 31 };
    if day < 1 || day > length(month) {
        return None;
    }
    let days = (year - 2000) * 365 + (year - 2000).div_ceil(4) + (1..month).map(length).sum::<u32>() + day - 1;
    Some(days * 86_400 + hour * 3600 + minute * 60 + second)
}

/// After the run: the bench models' closing lines and files, memory dumps.
fn end_of_run(run: &mut Run, dumps: &[(u32, u32, String)], paper_png: Option<&str>, sd_out: Option<&str>, flash_out: Option<&str>, usb_out: Option<&str>) {
    let e = &mut run.emu;
    e.uart_flush();
    e.lab_finish();
    if let Some((commands, read, written)) = e.sd_counts() {
        eprintln!("vpcemu: SD card: {} commands, {} blocks read, {} blocks written", commands, read, written);
    }
    if let (Some(path), Some((image, written))) = (sd_out, e.sd_image()) {
        if written {
            fs::write(path, image).unwrap_or_else(|_| die(format!("cannot write {}", path)));
            eprintln!("vpcemu: SD card image written to {}", path);
        } else {
            eprintln!("vpcemu: SD card not written to: {} left alone", path);
        }
    }
    if let Some(path) = flash_out {
        match e.flash_image() {
            Some((image, true)) => {
                fs::write(path, image).unwrap_or_else(|_| die(format!("cannot write {}", path)));
                eprintln!("vpcemu: flash image, changed by the firmware, written to {}", path);
            }
            _ => eprintln!("vpcemu: flash not changed: {} left alone", path),
        }
    }
    if let (Some(dir), Some(got)) = (usb_out, e.usb_results()) {
        let write = |name: String, data: &[u8]| {
            let path = format!("{dir}/{name}");
            fs::write(&path, data).unwrap_or_else(|_| die(format!("cannot write {}", path)));
        };
        let _ = fs::create_dir_all(dir);
        for (i, (w, h, jpeg)) in got.frames.iter().enumerate() {
            write(format!("frame{:02}-{w}x{h}.jpg", i + 1), jpeg);
        }
        if !got.audio.is_empty() {
            write("audio.raw".into(), &got.audio);
        }
        if !got.block0.is_empty() {
            write("block0.bin".into(), &got.block0);
        }
        if got.passes != 0 {
            write("disk.img".into(), &got.image);
        }
        if !got.log.is_empty() {
            write("device-log.txt".into(), &got.log);
        }
        eprintln!("vpcemu: USB host: {} video frames, {} audio bytes, written to {dir}", got.frames.len(), got.audio.len());
    }
    for f in e.host.traces.iter_mut().flatten() {
        let _ = f.flush();
    }
    for (a, n, file) in dumps {
        match e.mem(*a, *n) {
            Some(m) => {
                fs::write(file, m).unwrap_or_else(|_| die(format!("cannot write {}", file)));
                eprintln!("vpcemu: {} bytes at {:08x} written to {}", n, a, file);
            }
            None => die(format!("{:08x}+{:x} is not memory", a, n)),
        }
    }
    if let Some((s0, s1, frames)) = e.lab_sensor_counts() {
        eprintln!("vpcemu: sensor register writes: sensor 0 {}, sensor 1 {} (since each last woke); {} frames sent", s0, s1, frames);
    }
    if let (Some(path), Some(paper)) = (paper_png, e.paper()) {
        let rows = paper.rows.max(1);
        let mut image = vec![0xffff_ffffu32; DOTS * rows];
        let mut gray = [0u8; DOTS];
        for r in 0..paper.rows {
            paper.gray_row(r, &mut gray);
            for x in 0..DOTS {
                let g = gray[x] as u32;
                image[r * DOTS + x] = 0xff00_0000 | g << 16 | g << 8 | g;
            }
        }
        match png::write(path, &image, DOTS, rows, run.scale) {
            Ok(()) => eprintln!("vpcemu: paper: {} dot rows ({:.1} mm) written to {}", paper.rows, paper.rows as f64 / 8.0, path),
            Err(_) => eprintln!("vpcemu: cannot write {}", path),
        }
    }
}

/// `--usb-pipe`, for tools/camtest.py: time passes only as standard input says, as fast as this computer goes. A line is either `wait SECONDS`, emulated,
/// or an APXD request in hex, which runs until it is answered or for 8 s. Answers are `@R` lines on standard output; `@T NOW` ends the reply to each line.
fn pipe(run: &mut Run) {
    use std::io::{BufRead, Write};
    for line in std::io::stdin().lock().lines().map_while(Result::ok) {
        let wait = line.strip_prefix("wait ").and_then(|s| s.parse::<f64>().ok());
        if wait.is_none() {
            run.emu.usb_request((0..line.len() / 2).filter_map(|i| u8::from_str_radix(line.get(2 * i..2 * i + 2)?, 16).ok()).collect());
        }
        let (end, mut answered) = (run.emu.now() + wait.unwrap_or(8.0), false);
        while run.emu.stop_reason == 0 && run.emu.now() < end && !(answered && wait.is_none()) {
            run.advance(0.002);
            for answer in run.emu.usb_answers() {
                println!("@R {}", answer.iter().map(|b| format!("{b:02x}")).collect::<String>());
                answered = true;
            }
        }
        if run.emu.stop_reason != 0 {
            break;
        }
        println!("@T {:.6}", run.emu.now());
        let _ = std::io::stdout().flush();
    }
}

fn finish(run: &mut Run, seconds: f64) {
    let t0 = Instant::now();
    run.advance(if seconds > 0.0 { seconds } else { 10.0 });
    run.schedule(run.emu.now());
    let host = t0.elapsed().as_secs_f64();
    let e = &run.emu;
    eprintln!(
        "vpcemu: {:.3} emulated seconds in {:.3} s ({:.1}x), {}; {} DMA frames ({:.1} per emulated second), {} PIO bytes, {} panel pixels, pc={:08x}",
        e.now(), host, e.now() / host,
        if e.stop_reason != 0 { STOP_NAMES[e.stop_reason as usize] } else { "still running" },
        e.frames_dma, e.frames_dma as f64 / e.now(), e.bytes_pio, e.panel_pixels(), e.pc
    );
    eprintln!(
        "vpcemu: {} bytes read from the BootROM area, {} bytes exchanged with the SPI flash, {} register reads, {} register writes, {} cycles",
        e.rom_reads, e.flash_bytes, e.spr_reads, e.spr_writes, e.cycles
    );
    if let Some(wav) = &mut run.emu.host.wav {
        wav.end();
        eprintln!("vpcemu: --wav: {} samples at {} a second", wav.samples, wav.rate);
    }
    if let Some(profile) = &run.profile {
        // where the CPU was at each emulated millisecond, most frequent first
        if let Ok(path) = std::env::var("VPC_PROFILE_OUT") {
            let text: String = profile.iter().map(|(pc, n)| format!("{:08x} {}\n", pc, n)).collect();
            let _ = fs::write(path, text);
        }
        let mut top: Vec<(&u32, &u32)> = profile.iter().collect();
        top.sort_by(|a, b| b.1.cmp(a.1));
        for (pc, n) in top.iter().take(25) {
            eprintln!("[profile] pc={:08x} {} samples (50 per ms)", pc, n);
        }
        let e = &run.emu;
        // likely return addresses on the stack (words pointing into the loaded application's code)
        let mut ra = Vec::new();
        for k in 0..256u32 {
            if let Some(m) = e.mem(e.r[1].wrapping_add(k * 4), 4) {
                let w = u32::from_le_bytes([m[0], m[1], m[2], m[3]]);
                if (0x0200_0000..0x0207_c000).contains(&w) && w & 3 == 0 {
                    ra.push(format!("{:08x}", w));
                }
            }
        }
        eprintln!("[stack] {}", ra.join(" "));
        eprintln!("[regs] r1={:08x} r2={:08x} r3={:08x} r4={:08x} r5={:08x} r9={:08x} r11={:08x}", e.r[1], e.r[2], e.r[3], e.r[4], e.r[5], e.r[9], e.r[11]);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The file has the rate of the first sound: the silence before it is written at that rate, and what comes at another rate afterwards is
    /// brought to it, so that a second stays a second.
    #[test]
    fn the_wav_has_the_rate_first_played_and_keeps_time() {
        let path = std::env::temp_dir().join(format!("vpcemu-wav-test-{}.wav", std::process::id()));
        let mut wav = Wav { file: fs::File::create(&path).unwrap(), samples: 0, rate: 16000, silence: Some(0.0), part: 0.0, told: false };
        let mut pending = Vec::new();
        wav.header();
        wav.take(&[0; 8000], 16000, &mut pending); // half a second of silence at the launch's rate
        wav.take(&[100; 10667], 10667, &mut pending); // a second of sound, code 6 at 96 MHz
        wav.take(&[200; 16000], 16000, &mut pending); // a second more, the clock at 144 MHz
        wav.end();
        let bytes = fs::read(&path).unwrap();
        let _ = fs::remove_file(&path);
        let word = |at: usize| u32::from_le_bytes(bytes[at..at + 4].try_into().unwrap());
        let sample = |n: usize| i16::from_le_bytes(bytes[44 + 2 * n..][..2].try_into().unwrap());
        assert_eq!((word(24), word(28)), (10667, 21334));
        let total = (bytes.len() - 44) / 2;
        assert_eq!((word(40) as usize, wav.samples as usize), (total * 2, total));
        assert!(total.abs_diff(5334 + 10667 + 10667) <= 2, "{total}");
        assert_eq!((sample(0), sample(5333), sample(5334), sample(16000), sample(16002), sample(total - 1)), (0, 0, 100, 100, 200, 200));
    }
}
