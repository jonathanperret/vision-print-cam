//! vpcemu-rs: headless command line for the emulator core, with the scripted options of the C emulator
//! (`emu/vpcemu doom --headless ...`). Its output on stderr has the same form, so the two can be compared.
use std::fs;
use std::io::{Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::time::Instant;
use vpc_core::{key_index, launch, Emu, Host, Keys, DDR_BASE, STOP_NAMES, VIEW_H, VIEW_W};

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
}

fn die(message: impl AsRef<str>) -> ! {
    eprintln!("vpcemu-rs: {}", message.as_ref());
    std::process::exit(2)
}
fn usage() -> ! {
    eprint!(
        "usage: vpcemu-rs doom [options]   launch the DOOM build as tools/doomlaunch.py does, headless\n\
         \x20      vpcemu-rs stock [options]  cold-boot the stock firmware: BootROM, then dumps/stock-flash.bin\n\
         \x20                                 (flash writes go to a copy in memory, logged; the file is never written)\n\
         \x20 --seconds N           emulated seconds to run (default 10)\n\
         \x20 --shot T:FILE.png     screenshot at emulated time T (repeatable)\n\
         \x20 --shot-every S:PREFIX a screenshot every S emulated seconds, PREFIX0000.png ...\n\
         \x20 --key T:NAME:D        press POWER/UP/SHUTTER/BACK/M/PRINT/DOWN at T for D seconds (repeatable)\n\
         \x20 --wav FILE            write the DAC's samples\n\
         \x20 --scale N             enlarge screenshots N times\n\
         \x20 --trace               after each screenshot, print cycle count, PC and hashes of picture, RAM and registers\n\
         \x20 --root DIR            the project folder (default: found from the program's own path, else the current folder)\n\
         \x20 --manifest FILE, --wad FILE, --no-wad, --flash FILE, --no-flash, --bootrom FILE, --no-bootrom,\n\
         \x20 --ram-zero, --headless (accepted, always on), -v, -vv\n\
         \x20 --profile             sample the PC (VPC_PROFILE_OUT=FILE writes \"pc count\" lines)\n\
         \x20 --dump ADDR:LEN:FILE  write LEN bytes of memory at ADDR (hex) to FILE, raw, at the end of the run\n\
         \x20 --watch LO:HI         log CPU stores in [LO, HI) (hex); needs a build with --features watch\n"
    );
    std::process::exit(2)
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
            match &mut self.profile {
                Some(profile) => self.emu.step_slice_sampled(50, |pc| *profile.entry(pc).or_insert(0) += 1),
                None => self.emu.step_slice(),
            }
        }
    }
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    if args.len() < 2 || (args[1] != "doom" && args[1] != "stock") {
        usage();
    }
    let stock = args[1] == "stock";
    let mut root: Option<PathBuf> = None;
    let (mut manifest, mut wad, mut flash, mut bootrom): (Option<String>, Option<String>, Option<String>, Option<String>) = (None, None, None, None);
    let (mut no_wad, mut no_flash, mut no_bootrom, mut ram_zero, mut trace, mut profile) = (false, false, false, false, false, false);
    let (mut seconds, mut verbose, mut scale) = (0.0f64, 0u8, 1usize);
    let mut wav_path: Option<String> = None;
    let mut keys = Keys::default();
    let mut shots = Vec::new();
    let mut dumps: Vec<(u32, u32, String)> = Vec::new();
    let mut watch = (0u32, 0u32);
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

    let mut emu = Emu::new(Cli::default());
    emu.verbose = verbose;
    emu.watch = watch;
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
        let mut run = Run { emu, keys, shots, shot_every, shot_prefix, shot_seq: 0, shot_next: shot_every, scale, trace, profile: if profile { Some(Default::default()) } else { None } };
        finish(&mut run, seconds);
        eprintln!("vpcemu-rs: interrupts by line {:?}, enabled lines {:08x}", run.emu.stock_irq_counts(), run.emu.stock_irq_enabled());
        for (a, n, file) in &dumps {
            match run.emu.mem(*a, *n) {
                Some(m) => fs::write(file, m).unwrap_or_else(|_| die(format!("cannot write {}", file))),
                None => die(format!("{:08x}+{:x} is not memory", a, n)),
            }
        }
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

    let mut run = Run { emu, keys, shots, shot_every, shot_prefix, shot_seq: 0, shot_next: shot_every, scale, trace, profile: None };
    finish(&mut run, seconds);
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
