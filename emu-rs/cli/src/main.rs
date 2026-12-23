//! vpcemu-rs: headless command line for the emulator core, with the scripted options of the retired C emulator
//! (`vpcemu doom --headless ...`; its output on stderr has the same form), the bench models of the experiments
//! (lab.rs; their C-era environment variables VPCEMU_* are accepted as aliases of the options) and the
//! BootROM-loader pipe that tools/run_lcdprobe.py drives.
use std::fs;
use std::io::{BufRead, BufWriter, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::time::Instant;
use vpc_core::lab::{LabOptions, Trace, DOTS};
use vpc_core::{key_index, launch, Emu, Host, Keys, DDR_BASE, STOP_NAMES, STOP_RETURN, VIEW_H, VIEW_W};

mod png;

struct Wav {
    file: fs::File,
    samples: u32,
    rate: u32,
}
impl Wav {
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
            if wav.samples == 0 {
                wav.rate = rate;
            }
            self.pending.clear();
            for s in samples {
                self.pending.extend_from_slice(&s.to_le_bytes());
            }
            let _ = wav.file.write_all(&self.pending);
            wav.samples += samples.len() as u32;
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
    eprintln!("vpcemu-rs: {}", message.as_ref());
    std::process::exit(2)
}
fn usage() -> ! {
    eprint!(
        "usage: vpcemu-rs doom [options]   launch the DOOM build as tools/doomlaunch.py does, headless\n\
         \x20      vpcemu-rs run MANIFEST [options]  launch any RAM image of ours (doom --manifest MANIFEST --no-wad)\n\
         \x20      vpcemu-rs loader [options] a BootROM-loader session driven over stdin (tools/run_lcdprobe.py):\n\
         \x20                                 w ADDR HEX, r ADDR LEN, call ENTRY PARAM, sleep MS (hex), shot FILE, quit\n\
         \x20      vpcemu-rs stock [options]  cold-boot the stock firmware: BootROM, then dumps/stock-flash.bin\n\
         \x20                                 (flash writes go to a copy in memory, logged; the file is never written)\n\
         \x20 --seconds N           emulated seconds to run (default 10)\n\
         \x20 --shot T:FILE.png     screenshot at emulated time T (repeatable)\n\
         \x20 --shot-every S:PREFIX a screenshot every S emulated seconds, PREFIX0000.png ...\n\
         \x20 --key T:NAME:D        press POWER/UP/SHUTTER/BACK/M/PRINT/DOWN at T for D seconds (repeatable)\n\
         \x20 --ladder KIND         keys held together read: own (each key its own resistor, as measured on the camera; default), last\n\
         \x20                                 (only the last one), chain (the lowest hides the others): neither is this camera (re/keys/README.md)\n\
         \x20 --key-noise N         the key ladder's value moves by up to N counts (invented)\n\
         \x20 --wav FILE            write the DAC's samples\n\
         \x20 --scale N             enlarge screenshots N times\n\
         \x20 --trace               after each screenshot, print cycle count, PC and hashes of picture, RAM and registers\n\
         \x20 --root DIR            the project folder (default: found from the program's own path, else the current folder)\n\
         \x20 --manifest FILE, --wad FILE, --no-wad, --flash FILE, --no-flash, --bootrom FILE, --no-bootrom,\n\
         \x20 --flash-id HEX        the flash chip's identity (default 5e4015, this project's camera; another 211646 has 856015)\n\
         \x20 --flash-out FILE      at the end, write the 2 MiB flash there if the firmware changed it (never over the image it came from)\n\
         \x20 --ram-zero, --headless (accepted, always on), -v, -vv\n\
         \x20 --profile             sample the PC (VPC_PROFILE_OUT=FILE writes \"pc count\" lines)\n\
         \x20 --dump ADDR:LEN:FILE  write LEN bytes of memory at ADDR (hex) to FILE, raw, at the end of the run\n\
         \x20 --pc-trace A,B,...   log each execution of these PCs (hex) with r3..r6, r9 (slow)\n\
         \x20 --watch LO:HI         log CPU stores in [LO, HI) (hex); needs a build with --features watch\n\
         bench models (lab.rs; all off by default; the environment variable in brackets is an alias):\n\
         \x20 --wtrace FILE         every register write: time pc register old new [VPCEMU_WTRACE]\n\
         \x20 --spr A=V,...         register start values, hex [VPCEMU_SPR]\n\
         \x20 --adc1 N              ADC channel 1 (head thermistor) reads N [VPCEMU_ADC1]\n\
         \x20 --adc1-at T:N         ... and N from emulated time T on [VPCEMU_ADC1_AT]\n\
         \x20 --timer3              timer 3 at 0x9830..0x9838 [VPCEMU_TIMER3=1]\n\
         \x20 --paper-sensor MODE   paper sensor on PA7 powered by PB6: present, none, out:T [VPCEMU_PAPER]\n\
         \x20 --head-log FILE       the invented thermal head's events (P M L S X lines) [VPCEMU_HEAD]\n\
         \x20 --paper FILE.png      the printed paper strip at the end of the run (dot 383 left, first line on top; --scale)\n\
         \x20 --i2c W:R:V           an invented I2C device at write address W answering V for register R [VPCEMU_I2C]\n\
         \x20 --sensors             two invented ID 39 sensors at I2C 42 [VPCEMU_SENSOR=1]\n\
         \x20 --sensor-log FILE     the register writes they receive [VPCEMU_SENSOR_LOG]\n\
         \x20 --dvp, --dvp-ms MS, --dvp-stall N  the invented capture block [VPCEMU_DVP=1, VPCEMU_DVP_MS, VPCEMU_DVP_STALL]\n\
         \x20 --te-ms MS            the panel's tearing-effect line, one event per MS (invented) [VPCEMU_TE_MS]\n\
         \x20 --sd FILE             an invented SD card holding this image (whole card, sector 0 first; SDHC, size rounded up to 512 KiB) [VPCEMU_SD]\n\
         \x20 --sd-out FILE         at the end, write the card image there if the image wrote to it [VPCEMU_SD_OUT]\n\
         \x20 --scene FILE          the capture block sends this 640 x 480 picture (binary PGM, raw luma, or colour PPM) instead of its test pattern\n\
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
            if dir.join("Action_Digital_Kids_Camera_DOOM").is_dir() {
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
    shots: Vec<Shot>,
    shot_every: f64,
    shot_prefix: String,
    shot_seq: u32,
    shot_next: f64,
    scale: usize,
    trace: bool,
    profile: Option<std::collections::HashMap<u32, u32>>,
    pc_trace: Vec<u32>,
}
impl Run {
    fn screenshot(&mut self, path: &str) {
        let mut image = vec![0u32; VIEW_W * VIEW_H];
        self.emu.render_argb(&mut image);
        match png::write(path, &image, VIEW_W, VIEW_H, self.scale) {
            Err(_) => eprintln!("vpcemu-rs: cannot write {}", path),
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
        self.emu.set_key_adc(self.keys.adc_at(t));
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
        while self.emu.stop_reason == 0 && self.emu.now_ps() < end {
            self.schedule(self.emu.now());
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
    if args.len() < 2 || !matches!(args[1].as_str(), "doom" | "stock" | "run" | "loader") {
        usage();
    }
    if args[1] == "run" {
        if args.len() < 3 {
            usage();
        }
        let manifest = args.remove(2);
        args.splice(2..2, ["--manifest".to_string(), manifest, "--no-wad".to_string()]);
    }
    let stock = args[1] == "stock";
    let loader = args[1] == "loader";
    let mut lab = LabOptions::default();
    let mut lab_on = false;
    let mut trace_files: [Option<String>; 3] = [None, None, None];
    let mut paper_png: Option<String> = None;
    let mut sd_out: Option<String> = None;
    let mut flash_out: Option<String> = None;
    let mut flash_id: Option<[u8; 3]> = None;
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
        if key != "DUMP" {
            lab.set(key, &value).unwrap_or_else(|e| die(format!("{}: {}", name, e)));
            lab_on = true;
        }
    }
    let mut root: Option<PathBuf> = None;
    let (mut manifest, mut wad, mut flash, mut bootrom): (Option<String>, Option<String>, Option<String>, Option<String>) = (None, None, None, None);
    let (mut no_wad, mut no_flash, mut no_bootrom, mut ram_zero, mut trace, mut profile) = (false, false, false, false, false, false);
    let (mut seconds, mut verbose, mut scale) = (0.0f64, 0u8, 1usize);
    let mut wav_path: Option<String> = None;
    let mut keys = Keys::default();
    let mut shots = Vec::new();
    let mut dumps: Vec<(u32, u32, String)> = Vec::new();
    let mut watch = (0u32, 0u32);
    let mut pc_trace: Vec<u32> = Vec::new();
    let (mut shot_every, mut shot_prefix) = (0.0f64, String::new());
    let mut i = 2;
    while i < args.len() {
        let a = args[i].as_str();
        let mut value = || {
            i += 1;
            args.get(i).cloned().unwrap_or_else(|| usage())
        };
        match a {
            "--headless" => {}
            "--seconds" => seconds = value().parse().unwrap_or_else(|_| usage()),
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
            "--key-noise" => keys.noise = value().parse().unwrap_or_else(|_| usage()),
            "--wav" => wav_path = Some(value()),
            "--scale" => {
                scale = value().parse().unwrap_or_else(|_| usage());
                if !(1..=8).contains(&scale) {
                    usage();
                }
            }
            "--root" => root = Some(PathBuf::from(value())),
            "--manifest" => manifest = Some(value()),
            "--wad" => wad = Some(value()),
            "--flash" => flash = Some(value()),
            "--bootrom" => bootrom = Some(value()),
            "--no-wad" => no_wad = true,
            "--no-flash" => no_flash = true,
            "--no-bootrom" => no_bootrom = true,
            "--ram-zero" => ram_zero = true,
            "--trace" => trace = true,
            "--profile" => profile = true,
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
            | "--dvp-stall" | "--te-ms" => {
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
            "--flash-out" => flash_out = Some(value()),
            "--flash-id" => {
                let v = value();
                let n = u32::from_str_radix(&v, 16).ok().filter(|_| v.len() == 6).unwrap_or_else(|| usage());
                flash_id = Some([(n >> 16) as u8, (n >> 8) as u8, n as u8]);
            }
            "--timer3" | "--sensors" | "--dvp" => {
                lab.set(if a == "--sensors" { "SENSOR" } else { &a[2..] }.to_ascii_uppercase().as_str(), "1").unwrap_or_else(|e| die(e));
                lab_on = true;
            }
            _ => usage(),
        }
        i += 1;
    }
    let root = root.unwrap_or_else(find_root);
    let path = |given: Option<String>, default: &str| given.unwrap_or_else(|| root.join(default).to_string_lossy().into_owned());
    let manifest = path(manifest, "Action_Digital_Kids_Camera_DOOM/firmware/build/vision-211646/doom.manifest.json");
    let wad = path(wad, "Action_Digital_Kids_Camera_DOOM/wad/doom1_e1m1.wad");
    let flash = path(flash, "dumps/stock-flash.bin");
    let bootrom = path(bootrom, "dumps/bootrom.bin");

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
    if let Some(id) = flash_id {
        emu.flash_id = id;
    }
    emu.verbose = verbose;
    emu.watch = watch;
    for (k, path) in trace_files.iter().enumerate() {
        if let Some(path) = path {
            let f = fs::File::create(path).unwrap_or_else(|_| die(format!("cannot write {}", path)));
            emu.host.traces[k] = Some(BufWriter::new(f));
        }
    }
    if lab_on {
        emu.set_lab(lab);
    }
    if !no_bootrom {
        match fs::read(&bootrom) {
            Ok(data) => emu.load_rom(&data),
            Err(_) => eprintln!("vpcemu-rs: no {}: the BootROM area reads zero", bootrom),
        }
    }
    if !no_flash {
        match fs::read(&flash) {
            Ok(data) if data.len() == vpc_core::FLASH_SIZE as usize => emu.load_flash(&data),
            _ => eprintln!("vpcemu-rs: no flash image at {}: the SPI flash reads ff", flash),
        }
    }
    if let Some(p) = &wav_path {
        let file = fs::File::create(p).unwrap_or_else(|_| die(format!("cannot write {}", p)));
        let mut wav = Wav { file, samples: 0, rate: 16000 };
        wav.header();
        emu.host.wav = Some(wav);
    }

    if stock {
        // The camera's own firmware, from the BootROM's SPI boot routine on. Needs both dumps.
        if no_bootrom || no_flash {
            die("stock mode needs the BootROM and the flash image");
        }
        emu.stock_reset();
        eprintln!("stock firmware from {}, BootROM {}", flash, bootrom);
        let mut run = Run { emu, keys, shots, shot_every, shot_prefix, shot_seq: 0, shot_next: shot_every, scale, trace, profile: if profile { Some(Default::default()) } else { None }, pc_trace: pc_trace.clone() };
        finish(&mut run, seconds);
        eprintln!("vpcemu-rs: interrupts by line {:?}, enabled lines {:08x}", run.emu.stock_irq_counts(), run.emu.stock_irq_enabled());
        end_of_run(&mut run, &dumps, paper_png.as_deref(), sd_out.as_deref(), flash_out.as_deref());
        return;
    }
    if loader {
        let mut run = Run { emu, keys, shots, shot_every, shot_prefix, shot_seq: 0, shot_next: shot_every, scale, trace, profile: None, pc_trace: Vec::new() };
        loader_pipe(&mut run);
        end_of_run(&mut run, &dumps, paper_png.as_deref(), sd_out.as_deref(), flash_out.as_deref());
        return;
    }
    eprintln!("launching {}", manifest);
    let text = fs::read_to_string(&manifest).unwrap_or_else(|_| die(format!("cannot open {}", manifest)));
    let dir = Path::new(&manifest).parent().map(Path::to_path_buf).unwrap_or_default();
    let wad_data = if no_wad { None } else { Some(fs::read(&wad).unwrap_or_else(|_| die(format!("cannot open {}", wad)))) };
    let entry = launch::load_doom(&mut emu, &text, &mut |name| fs::read(dir.join(name)).ok(), wad_data.as_deref(), ram_zero, &mut |line| eprintln!("{}", line))
        .unwrap_or_else(|e| die(e));
    debug_assert_eq!(emu.r[3], DDR_BASE);
    eprintln!("  entry 0x{:08x}", entry);

    let mut run = Run { emu, keys, shots, shot_every, shot_prefix, shot_seq: 0, shot_next: shot_every, scale, trace, profile: if profile { Some(Default::default()) } else { None }, pc_trace: pc_trace.clone() };
    finish(&mut run, seconds);
    end_of_run(&mut run, &dumps, paper_png.as_deref(), sd_out.as_deref(), flash_out.as_deref());
}

/// After the run: the bench models' closing lines and files, memory dumps.
fn end_of_run(run: &mut Run, dumps: &[(u32, u32, String)], paper_png: Option<&str>, sd_out: Option<&str>, flash_out: Option<&str>) {
    let e = &mut run.emu;
    e.lab_finish();
    if let Some((commands, read, written)) = e.sd_counts() {
        eprintln!("vpcemu-rs: SD card: {} commands, {} blocks read, {} blocks written", commands, read, written);
    }
    if let (Some(path), Some((image, written))) = (sd_out, e.sd_image()) {
        if written {
            fs::write(path, image).unwrap_or_else(|_| die(format!("cannot write {}", path)));
            eprintln!("vpcemu-rs: SD card image written to {}", path);
        } else {
            eprintln!("vpcemu-rs: SD card not written to: {} left alone", path);
        }
    }
    if let Some(path) = flash_out {
        match e.flash_image() {
            Some((image, true)) => {
                fs::write(path, image).unwrap_or_else(|_| die(format!("cannot write {}", path)));
                eprintln!("vpcemu-rs: flash image, changed by the firmware, written to {}", path);
            }
            _ => eprintln!("vpcemu-rs: flash not changed: {} left alone", path),
        }
    }
    for f in e.host.traces.iter_mut().flatten() {
        let _ = f.flush();
    }
    for (a, n, file) in dumps {
        match e.mem(*a, *n) {
            Some(m) => {
                fs::write(file, m).unwrap_or_else(|_| die(format!("cannot write {}", file)));
                eprintln!("vpcemu-rs: {} bytes at {:08x} written to {}", n, a, file);
            }
            None => die(format!("{:08x}+{:x} is not memory", a, n)),
        }
    }
    if let Some((s0, s1, frames)) = e.lab_sensor_counts() {
        eprintln!("vpcemu-rs: sensor register writes: sensor 0 {}, sensor 1 {} (since each last woke); {} frames sent", s0, s1, frames);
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
            Ok(()) => eprintln!("vpcemu-rs: paper: {} dot rows ({:.1} mm) written to {}", paper.rows, paper.rows as f64 / 8.0, path),
            Err(_) => eprintln!("vpcemu-rs: cannot write {}", path),
        }
    }
}

/// The host side of a BootROM-loader session, one command per line on stdin, one reply line on stdout (the C
/// emulator's `loader` mode, which tools/run_lcdprobe.py drives).
fn loader_pipe(run: &mut Run) {
    let stdin = std::io::stdin();
    let mut out = std::io::stdout();
    for line in stdin.lock().lines() {
        let Ok(line) = line else { break };
        let words: Vec<&str> = line.split_whitespace().collect();
        let hexarg = |k: usize| words.get(k).and_then(|w| u32::from_str_radix(w, 16).ok());
        let reply = match words.first().copied().unwrap_or("") {
            "w" => {
                // w ADDRESS HEXBYTES
                let (Some(mut address), Some(hex)) = (hexarg(1), words.get(2)) else {
                    let _ = writeln!(out, "error");
                    let _ = out.flush();
                    continue;
                };
                let mut ok = true;
                let bytes = hex.as_bytes();
                for pair in bytes.chunks(2) {
                    let Some(byte) = std::str::from_utf8(pair).ok().and_then(|t| u8::from_str_radix(t, 16).ok()) else { break };
                    match run.emu.mem_mut(address, 1) {
                        Some(p) => p[0] = byte,
                        None => {
                            ok = false;
                            break;
                        }
                    }
                    address = address.wrapping_add(1);
                }
                if ok { "ok".to_string() } else { "error".to_string() }
            }
            "r" => {
                // r ADDRESS LENGTH
                match (hexarg(1), hexarg(2)) {
                    (Some(a), Some(n)) => match run.emu.mem(a, n) {
                        Some(m) => m.iter().map(|b| format!("{:02x}", b)).collect(),
                        None => "error".to_string(),
                    },
                    _ => "error".to_string(),
                }
            }
            "call" => {
                // call ENTRY PARAMETER: until it returns to the loader, at most 60 emulated seconds
                run.emu.enter(hexarg(1).unwrap_or(0), hexarg(2).unwrap_or(0));
                run.advance(60.0);
                let r = run.emu.stop_reason;
                if r == STOP_RETURN {
                    run.emu.stop_reason = 0;
                }
                if r == STOP_RETURN { "ok".to_string() } else if r != 0 { STOP_NAMES[r as usize].to_string() } else { "timeout".to_string() }
            }
            "sleep" => {
                // sleep MILLISECONDS (hex): time passes, no code runs
                run.emu.cycles += hexarg(1).unwrap_or(0) as u64 * (run.emu.cpu_hz / 1000) as u64;
                run.emu.service();
                "ok".to_string()
            }
            "shot" => {
                let path = line[4..].trim().to_string();
                run.screenshot(&path);
                "ok".to_string()
            }
            "quit" => break,
            _ => "error".to_string(),
        };
        let _ = writeln!(out, "{}", reply);
        let _ = out.flush();
    }
}

fn finish(run: &mut Run, seconds: f64) {
    let t0 = Instant::now();
    run.advance(if seconds > 0.0 { seconds } else { 10.0 });
    run.schedule(run.emu.now());
    let host = t0.elapsed().as_secs_f64();
    let e = &run.emu;
    eprintln!(
        "vpcemu-rs: {:.3} emulated seconds in {:.3} s ({:.1}x), {}; {} DMA frames ({:.1} per emulated second), {} PIO bytes, {} panel pixels, pc={:08x}",
        e.now(), host, e.now() / host,
        if e.stop_reason != 0 { STOP_NAMES[e.stop_reason as usize] } else { "still running" },
        e.frames_dma, e.frames_dma as f64 / e.now(), e.bytes_pio, e.panel_pixels(), e.pc
    );
    eprintln!(
        "vpcemu-rs: {} bytes read from the BootROM area, {} bytes exchanged with the SPI flash, {} register reads, {} register writes, {} cycles",
        e.rom_reads, e.flash_bytes, e.spr_reads, e.spr_writes, e.cycles
    );
    if let Some(wav) = &mut run.emu.host.wav {
        wav.header();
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
