//! Bench models for the experiments (sensorid, preview, printer1 to printer4): peripherals the DOOM image never
//! touches, each off unless asked for, so that a run without them is exactly the plain emulator. They were first
//! written as additions to per-experiment copies of the C emulator (`*/emu-copy/src/soc.c`, retired 2026-12-21);
//! the behaviour and the text of every trace line are the same here, so the experiments' checking scripts read
//! them unchanged.
//!
//! What each model rests on:
//! * write trace, register presets: plain bookkeeping;
//! * ADC channel 1 (the head thermistor on this camera): a fixed value, optionally changing at a given time;
//! * paper sensor on PA7, powered by PB6, as step 2 measured it on the camera (logs/printer2-*.log): with PA7 an
//!   input (0x8040 bit 7), a read of 0x8000 gives bit 7 = 0 if PB6 is high (0x8004 bit 6) and there is paper;
//! * I2C controller and devices: INVENTED. The controller behaviour is a guess that fits the stock transfer code
//!   (0x0202b68c..0x0202b7d4); the simple device answers one register; the two "ID 39" sensors (page register fd,
//!   power-downs PD1 and 0x8868 bit 12 as re/sensor/notes.md reads them) only exercise an image's code paths;
//! * sensor input (0xb000..): INVENTED frames of a test pattern written as NV21 where the image asks, or of a scene picture
//!   given by the user (`scene`: 640 x 480 luma, box-averaged to the size the image asks, grey chroma, or the chroma of
//!   a colour PPM, `scene_vu`, nearest sample);
//! * panel TE (tearing-effect) line: INVENTED, a804 bit 4 raised once per period while a800 bit 5 is set;
//! * thermal head and paper: INVENTED. No datasheet of this head is known. It is the usual 384-dot interface as
//!   the stock driver (0x0204ab68) drives it: a 384-stage shift register clocked by PD13 (0x800c bit 13), data PD15
//!   (bit 15) taken at each rising clock edge, the new bit entering stage 0; a latch copying the shift register to
//!   the dot drivers while PB5 (0x8004 bit 5) is low; the latched dots heated while PA9 (0x8000 bit 9) is high, if
//!   PB6 (0x8004 bit 6) is high. The paper moves with the stepper phases PD0, PE10, PA3, PE11 through the stock
//!   half-step table (forward = paper out, seen on the camera, printer3), 4 half-steps per dot row (stock: 4 per
//!   printed line). The darkness of a dot is the heating time it received, black from PAPER_BLACK_PS on: that
//!   curve is invented, only "more heat, darker" is assumed;
//! * SD card on the SD0 controller (0x9880..0x98a4): INVENTED, both the controller's behaviour and the card. Written
//!   from the SDK driver alone (appotech-sdk/src/sd.c and research/sd.md, which decode the stock firmware's use of
//!   it), so it shows that the driver and FatFs work against what the driver expects, not that the hardware behaves
//!   so. See the "SD card" section below for the register reading. The card is an SDHC card (block addressing, CSD
//!   version 2) whatever the image size, which is rounded up to 512 KiB; everything completes at once (no clock
//!   timing, never busy); writes change the image in memory, which the front end may save.
use crate::{elog, Emu, Host};
use alloc::boxed::Box;
use alloc::format;
use alloc::string::String;
use alloc::vec;
use alloc::vec::Vec;
use core::fmt::Write;

/// Where a lab trace line goes (the C copies wrote them to the files named by these environment variables).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Trace {
    /// VPCEMU_WTRACE: every register write, `time pc register old new`.
    Writes,
    /// VPCEMU_HEAD: the head's events (P, M, L, S, X lines).
    Head,
    /// VPCEMU_SENSOR_LOG: every register write the invented sensors receive.
    Sensor,
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum PaperSensor {
    Present,
    Absent,
    /// Paper until this emulated time (seconds), none after: the paper runs out.
    OutAt(f64),
}

/// Which bench models are on. `Default` is all off.
#[derive(Clone, Debug)]
pub struct LabOptions {
    /// Register start values, applied on top of the loader state (VPCEMU_SPR=a=b,...).
    pub spr: Vec<(u16, u32)>,
    pub write_trace: bool,
    pub adc1: Option<u32>,
    /// (from time, value): ADC 1 reads value from that emulated time on (VPCEMU_ADC1_AT=T:n).
    pub adc1_at: Vec<(f64, u32)>,
    /// Accepted and without effect: timers 1 to 3 count for every program (irq.rs).
    pub timer3: bool,
    /// Interrupts for RAM images: the words of irq.rs, checked when set.
    pub irq: Option<String>,
    pub paper_sensor: Option<PaperSensor>,
    /// Switched on by the clock's alarm: marker `RTCA`, bits 0x21 of power register 0x58 set, the alarm pending (that it still is: **invented**).
    pub alarm_wake: bool,
    /// Write the head's event lines (Trace::Head).
    pub head_log: bool,
    /// Keep the printed strip (the head model runs whenever this or head_log is on).
    pub paper: bool,
    /// The simple I2C device: (write address, register, value).
    pub i2c: Option<(u32, u32, u32)>,
    /// The two invented ID 39 sensors at write address 42 (supersedes `i2c`).
    pub sensors: bool,
    pub sensor_log: bool,
    pub dvp: bool,
    pub dvp_ms: f64,
    pub dvp_stall: u64,
    /// TE period in milliseconds, 0 = no TE line (the plain emulator's behaviour).
    pub te_ms: f64,
    /// A 640 x 480 luma picture the capture model sends instead of its test pattern (None: the test pattern).
    pub scene: Option<Vec<u8>>,
    /// With a colour scene (PPM): its chroma as V, U pairs on a 320 x 240 grid (nearest sample per output pair).
    pub scene_vu: Option<Vec<u8>>,
    /// The same two for sensor 1, the selfie lens. None: it sees `scene` too.
    pub selfie: Option<Vec<u8>>,
    pub selfie_vu: Option<Vec<u8>>,
    /// The invented SD card: the whole card image (sector 0 first). None: no SD model (the plain emulator).
    pub sd_image: Option<Vec<u8>>,
    /// The card is taken out at this emulated time: from then on it answers nothing (VPCEMU_SD_EJECT).
    pub sd_eject: Option<f64>,
    /// A card of up to 1 GB as they were before SDHC: byte addresses, no CMD8 (VPCEMU_SD_OLD).
    pub sd_old: bool,
    /// Microseconds the card is busy after each sector it is given and after CMD12 (VPCEMU_SD_BUSY).
    pub sd_busy: f64,
    /// Milliseconds the card is busy after every 500th sector written (VPCEMU_SD_STALL): 347 and 183 were seen while filming on the camera.
    pub sd_stall: f64,
    /// Every so many sectors, one transfer ends with an error (VPCEMU_SD_FAIL); 0: never.
    pub sd_fail: u64,
    /// The program prints for longer than a page takes: `Guard::long_print` (LONG_PRINT).
    pub long_print: bool,
}
impl Default for LabOptions {
    fn default() -> Self {
        LabOptions {
            spr: Vec::new(),
            write_trace: false,
            adc1: None,
            adc1_at: Vec::new(),
            timer3: false,
            irq: None,
            paper_sensor: None,
            alarm_wake: false,
            head_log: false,
            paper: false,
            i2c: None,
            sensors: false,
            sensor_log: false,
            dvp: false,
            dvp_ms: 33.3,
            dvp_stall: 0,
            te_ms: 0.0,
            scene: None,
            scene_vu: None,
            selfie: None,
            selfie_vu: None,
            sd_image: None,
            sd_eject: None,
            sd_old: false,
            sd_busy: 0.0,
            sd_stall: 0.0,
            sd_fail: 0,
            long_print: false,
        }
    }
}

fn hex(s: &str) -> Result<u32, String> {
    u32::from_str_radix(s.trim().trim_start_matches("0x"), 16).map_err(|_| format!("not a hex number: {}", s))
}
fn num<T: core::str::FromStr>(s: &str) -> Result<T, String> {
    s.trim().parse().map_err(|_| format!("not a number: {}", s))
}

impl LabOptions {
    /// Set one option by the name of the C copies' environment variable without its `VPCEMU_` prefix (SPR, ADC1,
    /// ADC1_AT, TIMER3, PAPER, HEAD, I2C, SENSOR, SENSOR_LOG, DVP, DVP_MS, DVP_STALL, TE_MS, SD_EJECT, SD_OLD, SD_BUSY, SD_FAIL, WTRACE), plus
    /// PAPER_STRIP (keep the printed strip) and LONG_PRINT (vpcemu's `--long-print`). The values of HEAD, SENSOR_LOG and WTRACE (file names) are the front
    /// end's business: here they only switch the trace on.
    pub fn set(&mut self, name: &str, value: &str) -> Result<(), String> {
        match name {
            "SPR" => {
                for item in value.split(',').filter(|s| !s.trim().is_empty()) {
                    let (a, b) = item.split_once('=').ok_or_else(|| format!("SPR: {} is not a=b", item))?;
                    self.spr.push(((hex(a)? & 0xffff) as u16, hex(b)?));
                }
            }
            "ADC1" => self.adc1 = Some(num(value)?),
            "SD_EJECT" => self.sd_eject = Some(num(value)?),
            "ALARM_WAKE" => self.alarm_wake = value != "0",
            "SD_OLD" => self.sd_old = value != "0",
            "SD_BUSY" => self.sd_busy = num(value)?,
            "SD_STALL" => self.sd_stall = num(value)?,
            "SD_FAIL" => self.sd_fail = num(value)?,
            "ADC1_AT" => {
                let (t, n) = value.split_once(':').ok_or("ADC1_AT: T:n expected")?;
                self.adc1_at.push((num(t)?, num(n)?));
            }
            "TIMER3" => self.timer3 = value != "0",
            "IRQ" => {
                crate::irq::Irq::parse(value)?;
                self.irq = Some(value.into());
            }
            "PAPER" => {
                self.paper_sensor = Some(match value {
                    "present" => PaperSensor::Present,
                    "none" => PaperSensor::Absent,
                    _ => PaperSensor::OutAt(num(value.strip_prefix("out:").ok_or("PAPER: present, none or out:T")?)?),
                })
            }
            "HEAD" => self.head_log = true,
            "PAPER_STRIP" => self.paper = value != "0",
            "LONG_PRINT" => self.long_print = value != "0",
            "I2C" => {
                let p: Vec<&str> = value.split(':').collect();
                if p.len() != 3 {
                    return Err("I2C: w:r:v expected".into());
                }
                self.i2c = Some((hex(p[0])?, hex(p[1])?, hex(p[2])?));
            }
            "SENSOR" => self.sensors = true,
            "SENSOR_LOG" => self.sensor_log = true,
            "DVP" => self.dvp = true,
            "DVP_MS" => self.dvp_ms = num(value)?,
            "DVP_STALL" => self.dvp_stall = num(value)?,
            "TE_MS" => self.te_ms = num(value)?,
            "WTRACE" => self.write_trace = true,
            _ => return Err(format!("unknown bench option {}", name)),
        }
        Ok(())
    }
    /// `NAME=value;NAME=value...` (the page's way of giving options).
    pub fn parse_list(&mut self, text: &str) -> Result<(), String> {
        for item in text.split(';').map(str::trim).filter(|s| !s.is_empty()) {
            let (name, value) = item.split_once('=').unwrap_or((item, "1"));
            self.set(name.trim(), value.trim())?;
        }
        Ok(())
    }
    fn head(&self) -> bool {
        self.head_log || self.paper
    }
}

pub const DOTS: usize = 384;
/// Heating time that makes a dot fully black. INVENTED: about what printer4's darkest dots get (29 passes of
/// 133 to 167 us emulated).
pub const PAPER_BLACK_PS: u64 = 4_000_000_000;
/// The strip is kept up to this many dot rows (2.5 m of paper at 8 rows per mm); later rows are dropped.
pub const PAPER_MAX_ROWS: usize = 20_000;
/// The stock half-step table (0x0204a75c) as phase states, bit 0 PD0, 1 PE10, 2 PA3, 3 PE11; this order is forward.
const HALF_STEPS: [u32; 8] = [5, 4, 6, 2, 10, 8, 9, 1];

/// The printed paper: heating time per dot and row, row 0 printed first.
pub struct Paper {
    /// DOTS values per row, picoseconds of heating (dot index as the head counts it: stage n = dot n).
    pub heat: Vec<u64>,
    pub rows: usize,
    /// Lowest row changed since the last `take_dirty`.
    dirty: Option<usize>,
    /// Half-steps of paper motion since the start; `origin` is where the current strip began (after a tear-off).
    position: i64,
    origin: i64,
    phase_index: Option<usize>,
}
impl Paper {
    fn new() -> Self {
        Paper { heat: Vec::new(), rows: 0, dirty: None, position: 0, origin: 0, phase_index: None }
    }
    /// The row under the head: the n-th group of 4 half-steps since the strip began (half-steps 1 to 4 are row 0,
    /// as printer4/check_head.py counts lines), or None before the strip.
    fn row(&self) -> Option<usize> {
        let p = self.position - self.origin;
        if p < 1 {
            return if p == 0 { Some(0) } else { None };
        }
        Some(((p - 1) / 4) as usize)
    }
    fn touch(&mut self, row: usize) {
        if row >= PAPER_MAX_ROWS {
            return;
        }
        if row >= self.rows {
            self.heat.resize((row + 1) * DOTS, 0);
            self.dirty = Some(self.dirty.map_or(self.rows, |d| d.min(self.rows)));
            self.rows = row + 1;
        }
    }
    fn mark(&mut self, row: usize) {
        self.dirty = Some(self.dirty.map_or(row, |d| d.min(row)));
    }
    /// The lowest row that changed (or appeared) since the last call.
    pub fn take_dirty(&mut self) -> Option<usize> {
        self.dirty.take()
    }
    /// Tear the strip off: it is emptied, and the paper now at the head is row 0 of the next one.
    pub fn clear(&mut self) {
        self.heat.clear();
        self.rows = 0;
        self.origin = self.position;
        self.dirty = Some(0);
    }
    /// Darkness 0 (white) to 255 (black) of a dot, by the invented curve: linear in heating time up to PAPER_BLACK_PS.
    pub fn darkness(&self, row: usize, dot: usize) -> u8 {
        let h = self.heat[row * DOTS + dot];
        (h.min(PAPER_BLACK_PS) * 255 / PAPER_BLACK_PS) as u8
    }
    /// Row `row` as it lies on the paper, `DOTS` gray values 255 = white, dot 383 on the left: the orientation in
    /// which printer4's test pattern reads correctly, as the owner read it on the real print (2026-12-20).
    pub fn gray_row(&self, row: usize, out: &mut [u8]) {
        for x in 0..DOTS {
            out[x] = 255 - self.darkness(row, DOTS - 1 - x);
        }
    }
}

pub(crate) struct Lab {
    pub opt: LabOptions,
    // head
    sr: [u8; DOTS],
    latched: [u8; DOTS],
    clocks: u32,
    /// PD13's last rising edge, in cycles, and PD15 then.
    clock_rose: u64,
    clock_data: u8,
    pulse_clocks: u32,
    rise: Option<f64>,
    rise_ps: u64,
    rise_pb6: bool,
    rise_dots: [u8; DOTS],
    pub paper: Paper,
    // I2C
    i2c_selected: bool,
    i2c_reading: bool,
    i2c_pointer: u32,
    i2c_first: bool,
    i2c_count: u32,
    // sensors and capture
    sensor_reg: Box<[[[u8; 256]; 3]; 2]>,
    sensor_page: [usize; 2],
    pub sensor_writes: [u32; 2],
    sensor_awake: [bool; 2],
    pub dvp_frames: u64,
    dvp_next_start_ps: u64,
    dvp_end_ps: u64,
    /// 0xb030 and 0xb034 as last latched.
    dvp_window: (u32, u32),
    dvp_in_frame: bool,
    dvp_capturing: bool,
    te_epoch: u64,
    line: String,
    sd: Option<Box<Sd>>,
}

impl Lab {
    fn new(mut opt: LabOptions) -> Self {
        let sd = opt.sd_image.take().map(|image| Box::new(Sd::new(image, opt.sd_old)));
        Lab {
            opt,
            sr: [0; DOTS],
            latched: [0; DOTS],
            clocks: 0,
            clock_rose: 0,
            clock_data: 0,
            pulse_clocks: 0,
            rise: None,
            rise_ps: 0,
            rise_pb6: false,
            rise_dots: [0; DOTS],
            paper: Paper::new(),
            i2c_selected: false,
            i2c_reading: false,
            i2c_pointer: 0,
            i2c_first: false,
            i2c_count: 0,
            sensor_reg: Box::new([[[0; 256]; 3]; 2]),
            sensor_page: [0; 2],
            sensor_writes: [0; 2],
            sensor_awake: [false; 2],
            dvp_frames: 0,
            dvp_next_start_ps: 0,
            dvp_end_ps: 0,
            dvp_window: (0, 0),
            dvp_in_frame: false,
            dvp_capturing: false,
            te_epoch: 0,
            line: String::new(),
            sd,
        }
    }
}

/// Registers that are plain storage for the bench models (the C copies listed them as known, which only changes
/// which "unmodelled SPR" lines the log gets).
pub(crate) fn lab_storage(s: u32) -> bool {
    (0x9090..=0x90a4).contains(&s) || (0xb000..=0xb1e8).contains(&s)
}

impl<H: Host> Emu<H> {
    /// Switch bench models on (call right after `new`, before the launch): register presets are applied now.
    pub fn set_lab(&mut self, opt: LabOptions) {
        for &(a, b) in &opt.spr {
            self.sprv[a as usize] = b;
        }
        // a front end may have set it already (vpcemu's `--long-print`)
        self.guard.long_print |= opt.long_print;
        self.irq = opt.irq.as_deref().and_then(|w| crate::irq::Irq::parse(w).ok()).map(Box::new);
        self.lab = Some(Box::new(Lab::new(opt)));
    }
    /// Puts in a card holding this image, as `sd_image` does, with the bench models as they are (none but the card if there were none).
    pub fn insert_card(&mut self, image: Vec<u8>) {
        if self.lab.is_none() {
            self.set_lab(LabOptions::default());
        }
        if let Some(lab) = self.lab.as_mut() {
            lab.sd = Some(Box::new(Sd::new(image, lab.opt.sd_old)));
        }
    }
    /// Replaces the sensor input's scene picture (640 x 480 luma) while the image runs: the next frame is made from it.
    pub fn set_scene(&mut self, luma: &[u8]) {
        if let Some(lab) = self.lab.as_mut() {
            if luma.len() == 640 * 480 {
                match &mut lab.opt.scene {
                    Some(v) => v.copy_from_slice(luma),
                    None => lab.opt.scene = Some(luma.to_vec()),
                }
            }
        }
    }
    /// The same for the selfie lens (sensor 1) alone; an empty slice makes it see the other lens's scene again.
    pub fn set_selfie(&mut self, luma: &[u8]) {
        if let Some(lab) = self.lab.as_mut().filter(|_| luma.is_empty() || luma.len() == 640 * 480) {
            lab.opt.selfie = (!luma.is_empty()).then(|| luma.to_vec());
            lab.opt.selfie_vu = None;
        }
    }
    pub fn lab_options(&self) -> Option<&LabOptions> {
        self.lab.as_ref().map(|l| &l.opt)
    }
    /// The printed strip, if the paper model is on.
    pub fn paper(&self) -> Option<&Paper> {
        self.lab.as_ref().filter(|l| l.opt.paper).map(|l| &l.paper)
    }
    pub fn paper_mut(&mut self) -> Option<&mut Paper> {
        self.lab.as_mut().filter(|l| l.opt.paper).map(|l| &mut l.paper)
    }
    /// Sensor register writes since each last woke, and frames the capture model sent.
    pub fn lab_sensor_counts(&self) -> Option<(u32, u32, u64)> {
        self.lab.as_ref().filter(|l| l.opt.sensors || l.opt.dvp).map(|l| (l.sensor_writes[0], l.sensor_writes[1], l.dvp_frames))
    }

    fn lab_trace(&mut self, kind: Trace, lab: &mut Lab) {
        self.host.lab_line(kind, &lab.line);
        lab.line.clear();
    }

    /// ADC channel 1, if modelled.
    pub(crate) fn lab_adc1(&self) -> Option<u32> {
        let lab = self.lab.as_ref()?;
        let now = self.now();
        let step = lab.opt.adc1_at.iter().filter(|(from, _)| now >= *from).max_by(|a, b| a.0.total_cmp(&b.0));
        step.map(|&(_, value)| value).or(lab.opt.adc1)
    }

    fn paper_present(&self, lab: &Lab) -> bool {
        match lab.opt.paper_sensor {
            None | Some(PaperSensor::Present) => true,
            Some(PaperSensor::Absent) => false,
            Some(PaperSensor::OutAt(t)) => self.now() < t,
        }
    }

    /// A register read the bench models answer, or None.
    pub(crate) fn lab_spr_read(&mut self, s: u32) -> Option<u32> {
        let mut lab = self.lab.take()?;
        let i = s as usize;
        let result = match s {
            0x8000 if lab.opt.paper_sensor.is_some() => {
                let v = self.sprv[i];
                let v = self.pulled(s, v);
                if self.sprv[0x8040] & 0x80 == 0 {
                    Some(v)
                } else {
                    let paper = self.sprv[0x8004] & 0x40 != 0 && self.paper_present(&lab);
                    Some(if paper { v & !0x80 } else { v | 0x80 })
                }
            }
            0x9880..=0x98a4 if lab.sd.is_some() => {
                let now = self.now();
                let sd = lab.sd.as_mut().unwrap();
                let hidden = if now < sd.busy_until { SD_CARD_READY } else { 0 } | if now < sd.reply_at { SD_CMD_DONE } else { 0 };
                Some(if s == 0x9880 { sd.read(s) & !hidden } else { sd.read(s) })
            }
            0x9280 if lab.sd.is_some() => Some(self.sprv[i]),
            0xb008 | 0xb00c | 0xb018 if lab.opt.dvp => {
                self.dvp_poll(&mut lab);
                Some(self.sprv[i])
            }
            _ => None,
        };
        self.lab = Some(lab);
        result
    }

    /// The write trace line for a write that stock.rs handled itself (lab_spr_write is not reached for those).
    pub(crate) fn lab_trace_write(&mut self, s: u32, old: u32, v: u32) {
        let Some(mut lab) = self.lab.take() else { return };
        if lab.opt.write_trace {
            let _ = write!(lab.line, "{:.6} {:08x} {:04x} {:08x} {:08x}", self.now(), self.pc, s, old, v);
            self.lab_trace(Trace::Writes, &mut lab);
        }
        self.lab = Some(lab);
    }

    /// Called for every register write before the plain model. True when the write was fully handled here.
    pub(crate) fn lab_spr_write(&mut self, s: u32, old: u32, v: u32) -> bool {
        let Some(mut lab) = self.lab.take() else { return false };
        let i = s as usize;
        if s == 0x8868 && v & !old & 0x20 != 0 {
            let now = self.now();
            if let Some(stock) = self.stock.as_mut() {
                stock.supply0_at = now;
            }
        }
        if lab.opt.write_trace {
            let _ = write!(lab.line, "{:.6} {:08x} {:04x} {:08x} {:08x}", self.now(), self.pc, s, old, v);
            self.lab_trace(Trace::Writes, &mut lab);
        }
        if lab.opt.head() && matches!(s, 0x8000 | 0x8004 | 0x800c | 0x8010) {
            self.head_write(&mut lab, s, old, v);
        }
        let mut done = false;
        if lab.sd.is_some() && ((0x9880..=0x98a4).contains(&s) || s == 0x9280) {
            if s != 0x9280 {
                self.sd_write(&mut lab, s, v);
            }
            self.sprv[i] = v;
            self.lab = Some(lab);
            return true;
        }
        if s == 0x90a0 && (lab.opt.i2c.is_some() || lab.opt.sensors) {
            self.i2c_command(&mut lab, v);
            done = true;
        } else if lab.opt.dvp && (0xb000..=0xb1e8).contains(&s) {
            self.dvp_poll(&mut lab);
            if s == 0xb00c {
                self.sprv[i] &= !v; // write one to clear
                done = true;
            }
        }
        self.lab = Some(lab);
        done
    }

    /// TE line, from lcd_poll.
    pub(crate) fn lab_lcd_poll(&mut self) {
        let (now, on) = (self.now_ps(), self.te_on());
        let Some(lab) = self.lab.as_mut() else { return };
        if on && lab.opt.te_ms > 0.0 && self.sprv[0xa800] & 0x20 != 0 {
            let epoch = now / (lab.opt.te_ms * 1e9) as u64;
            if epoch != lab.te_epoch {
                lab.te_epoch = epoch;
                self.lcd_flags |= 0x10;
            }
        }
    }
    /// The TE event was acknowledged: the pulses up to now are done with.
    pub(crate) fn lab_te_seen(&mut self) {
        let now = self.now_ps();
        if let Some(lab) = self.lab.as_mut().filter(|l| l.opt.te_ms > 0.0) {
            lab.te_epoch = now / (lab.opt.te_ms * 1e9) as u64;
        }
    }
    /// From the regular service call (every emulated millisecond).
    pub(crate) fn lab_service(&mut self) {
        if self.lab.as_ref().is_some_and(|l| l.opt.dvp) {
            let mut lab = self.lab.take().unwrap();
            self.dvp_poll(&mut lab);
            self.lab = Some(lab);
        }
    }
    /// At the end of a run: the head's "PA9 still high" check.
    pub fn lab_finish(&mut self) {
        let Some(mut lab) = self.lab.take() else { return };
        if lab.opt.head_log && (self.sprv[0x8000] >> 9) & 1 != 0 {
            let _ = write!(lab.line, "X {:.6} PA9 high at the end of the run", self.now());
            self.lab_trace(Trace::Head, &mut lab);
        }
        self.lab = Some(lab);
    }

    // ---- thermal head and paper
    fn phases(&self) -> u32 {
        (if self.sprv[0x800c] & 1 != 0 { 1 } else { 0 })
            | (if self.sprv[0x8010] & 0x400 != 0 { 2 } else { 0 })
            | (if self.sprv[0x8000] & 8 != 0 { 4 } else { 0 })
            | (if self.sprv[0x8010] & 0x800 != 0 { 8 } else { 0 })
    }
    fn head_write(&mut self, lab: &mut Lab, s: u32, old: u32, v: u32) {
        let i = s as usize;
        let t = self.now();
        let log = lab.opt.head_log;
        let phases_before = self.phases();
        let pa9 = (self.sprv[0x8000] >> 9) & 1;
        let pb6 = (self.sprv[0x8004] >> 6) & 1;
        self.sprv[i] = v; // the caller stores it again: these are plain storage
        if s == 0x800c && v & 0x2000 != 0 && old & 0x2000 == 0 {
            // PD13 rising edge
            (lab.clock_rose, lab.clock_data) = (self.cycles, ((v >> 15) & 1) as u8);
            if pa9 != 0 {
                lab.pulse_clocks += 1;
                if log {
                    let _ = write!(lab.line, "X {:.6} clock edge while PA9 is high", t);
                    self.lab_trace(Trace::Head, lab);
                }
            }
        }
        if s == 0x800c && v & 0x2000 == 0 && old & 0x2000 != 0 {
            // PD13 falling edge: PD15 is shifted in, unless the pulse was too short. Measured at
            // 144 MHz: high and low in two instructions in a row, nothing was shifted; with one
            // l.nop between them all was. Which edge the head takes is not known.
            if self.cycles - lab.clock_rose > 1 {
                lab.sr.copy_within(0..DOTS - 1, 1);
                lab.sr[0] = lab.clock_data;
                lab.clocks += 1;
            } else if self.log_once(8, self.pc) {
                elog!(self, "print head: a clock pulse on PD13 of one instruction: not seen");
            }
        }
        if s == 0x8004 && old & 0x20 != 0 && v & 0x20 == 0 {
            // PB5 falling edge: latch
            lab.latched = lab.sr;
            if log {
                let _ = write!(lab.line, "L {:.6} {} {} {}", t, lab.clocks, pa9, pb6);
                self.lab_trace(Trace::Head, lab);
            }
            lab.clocks = 0;
            if pa9 != 0 && log {
                let _ = write!(lab.line, "X {:.6} latch while PA9 is high", t);
                self.lab_trace(Trace::Head, lab);
            }
        }
        if s == 0x8004 && v & 0x20 == 0 && (v ^ old) & !0x20 != 0 {
            lab.latched = lab.sr; // transparent while low
        }
        if s == 0x8004 && (v ^ old) & 0x40 != 0 {
            if log {
                let _ = write!(lab.line, "P {:.6} {} {}", t, (v >> 6) & 1, if v & 0x40 != 0 { lab.clocks } else { 0 });
                self.lab_trace(Trace::Head, lab);
            }
            if v & 0x40 != 0 {
                lab.clocks = 0;
            }
            if v & 0x40 == 0 && pa9 != 0 && log {
                let _ = write!(lab.line, "X {:.6} PB6 fell while PA9 is high", t);
                self.lab_trace(Trace::Head, lab);
            }
        }
        if s == 0x8000 && v & 0x200 != 0 && old & 0x200 == 0 {
            // PA9 rises
            lab.rise = Some(t);
            lab.rise_ps = self.now_ps();
            lab.rise_pb6 = pb6 != 0;
            lab.pulse_clocks = 0;
            lab.rise_dots = lab.latched;
            if pb6 == 0 && log {
                let _ = write!(lab.line, "X {:.6} PA9 rose while PB6 is low", t);
                self.lab_trace(Trace::Head, lab);
            }
        }
        if s == 0x8000 && v & 0x200 == 0 && old & 0x200 != 0 {
            if let Some(rise) = lab.rise.take() {
                // PA9 falls
                if log {
                    let _ = write!(lab.line, "S {:.6} {:.3} {} {} ", rise, (t - rise) * 1e6, lab.rise_pb6 as u32, lab.pulse_clocks);
                    for n in 0..96 {
                        let mut nib = 0;
                        for b in 0..4 {
                            nib = nib << 1 | lab.rise_dots[DOTS - 1 - (4 * n + b)] as u32;
                        }
                        lab.line.push(char::from_digit(nib, 16).unwrap_or('0'));
                    }
                    self.lab_trace(Trace::Head, lab);
                }
                if lab.opt.paper && lab.rise_pb6 && self.paper_present(lab) {
                    let duration = self.now_ps() - lab.rise_ps;
                    if let Some(row) = lab.paper.row() {
                        lab.paper.touch(row);
                        if row < lab.paper.rows {
                            let base = row * DOTS;
                            for k in 0..DOTS {
                                if lab.rise_dots[k] != 0 {
                                    lab.paper.heat[base + k] += duration;
                                }
                            }
                            lab.paper.mark(row);
                        }
                    }
                }
            }
        }
        let phases = self.phases();
        if phases != phases_before {
            if log {
                let _ = write!(lab.line, "M {:.6} {}", t, phases);
                self.lab_trace(Trace::Head, lab);
            }
            self.paper_step(lab, phases);
        }
        self.sprv[i] = old; // spr_write stores v itself
    }
    /// The rotor follows the energised phases: a move to the next state of the half-step table is one half-step
    /// forward, to the previous one back (two states apart: a full step). States outside the table (all off,
    /// three or more coils) leave it where it is.
    fn paper_step(&mut self, lab: &mut Lab, phases: u32) {
        let Some(j) = HALF_STEPS.iter().position(|&p| p == phases) else { return };
        if let Some(k) = lab.paper.phase_index {
            let delta = (j + 8 - k) % 8;
            let step: i64 = match delta {
                0 => 0,
                1..=3 => delta as i64,
                5..=7 => delta as i64 - 8,
                _ => {
                    if self.log_once(40, self.pc) {
                        elog!(self, "paper motor: phases jumped half a turn of the table ({} to {}): direction unknown, no motion", HALF_STEPS[k], phases);
                    }
                    0
                }
            };
            lab.paper.position += step;
            if step != 0 && self.paper_present(lab) && lab.opt.paper {
                if let Some(row) = lab.paper.row() {
                    lab.paper.touch(row);
                }
            }
        }
        lab.paper.phase_index = Some(j);
    }

    // ---- I2C controller (0x9090..0x90a4) and the invented devices
    /// The supply the stock firmware switches on first thing (0x0202af3c: PMIC 0x58 bit 3, then PMIC 0x40 bit 4). That the sensors hang on
    /// it is INFERRED: Julien Dorra's program found its sensors dead when started from the flash without it (2026-12-23), and worked in
    /// RAM, where the stock firmware has already switched it on. Which of the two bits feeds them is unknown: both are asked for.
    fn sensor_pmic_on(&self) -> bool {
        self.pmic[0x58] & 0x08 != 0 && self.pmic[0x40] & 0x10 != 0
    }
    /// In stock mode also require supply output 0 (re/sensor/sensorid.md, point 6). A flash image that passed
    /// the PMIC check in the emulator failed on a 211646 until it enabled supply output 0 and waited before probing.
    /// This is inferred. That program waits 525 ms, which works on the camera; that a sensor asked before 500 ms does not answer is
    /// **invented**, to catch a program that does not wait. RAM launches can omit the SPR preset.
    fn sensor_supply(&self) -> bool {
        self.sensor_pmic_on() && self.stock.as_ref().is_none_or(|s| self.sprv[0x8868] & 0x20 != 0 && self.now() - s.supply0_at >= 0.5)
    }
    /// Says so once when an image addresses a sensor (0x42) that has no supply.
    fn sensor_unsupplied(&mut self, byte: u32) {
        if byte & 0xfe == 0x42 && !self.sensor_supply() && self.log_once(62, 0) {
            if !self.sensor_pmic_on() {
                elog!(self, "sensor addressed before its supply is on (PMIC 0x58 bit 3 and 0x40 bit 4, apx_power_domain_enable): no answer");
            } else {
                elog!(self, "sensor addressed before supply output 0 (SPR PWR_CON0 (8868) bit 5) has been on for 500 ms: no answer");
            }
        }
    }
    fn sensors_update(&mut self, lab: &mut Lab) {
        let supply = self.sensor_supply();
        let awake = [supply && !((self.sprv[0x800c] & 2) != 0 && (self.sprv[0x804c] & 2) == 0), supply && self.sprv[0x8868] & 0x1000 == 0];
        for n in 0..2 {
            if awake[n] && !lab.sensor_awake[n] {
                lab.sensor_reg[n] = [[0; 256]; 3];
                lab.sensor_reg[n][0][1] = 0x39;
                lab.sensor_page[n] = 0;
                lab.sensor_writes[n] = 0;
            }
            lab.sensor_awake[n] = awake[n];
        }
    }
    /// The sensor that answers, if any.
    fn sensor_current(&mut self, lab: &mut Lab) -> Option<usize> {
        self.sensors_update(lab);
        if lab.sensor_awake[0] && lab.sensor_awake[1] && self.log_once(30, 0) {
            elog!(self, "both sensors are awake on the one bus: sensor 0 answers (a real bus would be in conflict)");
        }
        if lab.sensor_awake[0] {
            Some(0)
        } else if lab.sensor_awake[1] {
            Some(1)
        } else {
            None
        }
    }
    fn i2c_command(&mut self, lab: &mut Lab, v: u32) {
        let mut status = self.sprv[0x90a4];
        if v & 1 != 0 {
            status &= !1; // acknowledge "done"
        }
        if v == 0x80 {
            // START
            lab.i2c_first = true;
            lab.i2c_selected = false;
            lab.i2c_count = 0;
        } else if v == 0x40 {
            // STOP
            lab.i2c_selected = false;
            status |= 1;
            status &= !0x80;
        } else if v & 0x10 != 0 {
            // send the byte in 0x909c
            let byte = self.sprv[0x909c] & 255;
            let mut ack = false;
            if !self.routed_or_said(&crate::wiring::I2C_PINS) {
                // nothing hears the byte, so nothing acknowledges it
                lab.i2c_first = false;
                lab.i2c_selected = false;
            } else if lab.opt.sensors {
                let s = self.sensor_current(lab);
                if lab.i2c_first {
                    lab.i2c_first = false;
                    self.sensor_unsupplied(byte);
                    lab.i2c_selected = s.is_some() && (byte & 0xfe) == 0x42;
                    lab.i2c_reading = byte & 1 != 0;
                    ack = lab.i2c_selected;
                } else if let (true, false, Some(s)) = (lab.i2c_selected, lab.i2c_reading, s) {
                    let count = lab.i2c_count;
                    lab.i2c_count += 1;
                    if count == 0 {
                        lab.i2c_pointer = byte;
                    } else {
                        if lab.i2c_pointer == 0xfd {
                            lab.sensor_page[s] = (byte % 3) as usize;
                        } else {
                            lab.sensor_reg[s][lab.sensor_page[s]][lab.i2c_pointer as usize] = byte as u8;
                        }
                        lab.sensor_writes[s] += 1;
                        if lab.opt.sensor_log {
                            let _ = write!(lab.line, "{:.6} {} {:02x} {:02x}", self.now(), s, lab.i2c_pointer, byte);
                            self.lab_trace(Trace::Sensor, lab);
                        }
                        lab.i2c_pointer = (lab.i2c_pointer + 1) & 255;
                    }
                    ack = true;
                }
            } else if lab.i2c_first {
                let dev = lab.opt.i2c.map_or(0x100, |d| d.0);
                lab.i2c_first = false;
                lab.i2c_selected = (byte & 0xfe) == dev;
                lab.i2c_reading = byte & 1 != 0;
                ack = lab.i2c_selected;
            } else if lab.i2c_selected && !lab.i2c_reading {
                lab.i2c_pointer = byte;
                ack = true;
            }
            status = (status & !0x80) | if ack { 0 } else { 0x80 } | 1;
        } else if v & 0x20 != 0 {
            // receive one byte
            self.sprv[0x9098] = if !self.routed_or_said(&crate::wiring::I2C_PINS) {
                0xff
            } else if lab.opt.sensors {
                match self.sensor_current(lab) {
                    Some(s) if lab.i2c_selected && lab.i2c_reading => lab.sensor_reg[s][lab.sensor_page[s]][lab.i2c_pointer as usize] as u32,
                    _ => 0xff,
                }
            } else if lab.i2c_selected && lab.i2c_reading {
                let (_, reg, value) = lab.opt.i2c.unwrap_or((0, 0x100, 0));
                if lab.i2c_pointer == reg { value } else { 0 }
            } else {
                0xff
            };
            status = (status & !0x80) | 1 | if v & 8 != 0 { 0x80 } else { 0 }; // bit 3: the master does not acknowledge (guess)
        }
        self.sprv[0x90a4] = status;
        self.sprv[0x90a0] = 0; // command bits read back as zero (guess)
    }

    /// Does the sensor send pictures? **Invented** rule, from the little that is known: of its registers only the timing ones of page 0
    /// (08 to 29) are known to decide that, on another camera, where a write to any of them stopped the pictures (appotech-sdk's research/camera-controls.md);
    /// and a sensor that was not given the stock table sends nothing known. So: when the 17 of them that the stock table sets hold the
    /// table's values. They are 0 after the sensor wakes.
    fn sensor_sends(&mut self, lab: &Lab, s: usize) -> bool {
        const TIMING: [(usize, u8); 17] = [
            (0x09, 0x00), (0x0a, 0x80), (0x10, 0x07), (0x11, 0x04), (0x13, 0x37), (0x14, 0x01), (0x16, 0x01), (0x19, 0x22), (0x1c, 0x00), (0x1d, 0x25),
            (0x1e, 0x58), (0x1f, 0x77), (0x20, 0x07), (0x24, 0x10), (0x25, 0x01), (0x27, 0x01), (0x29, 0x48),
        ];
        // 0x1d is the table's second pair: a sensor that got none of the table is told from one whose table was changed
        let any = lab.sensor_reg[s][0][0x1d] != 0;
        let all = TIMING.iter().all(|&(register, value)| lab.sensor_reg[s][0][register] == value);
        if any && !all && self.log_once(74, s as u32) {
            elog!(self, "sensor {}: its timing registers (page 0, 08 to 29) are not the stock table's: no pictures", s);
        }
        all
    }
    /// The sensor input's clock (clock gate 27), the sensor's clock on PD10 (pin mux 15 = 2) and its data pins PD2..9, 11, 12, 14, the peripheral's and
    /// inputs, as the stock firmware (0x0202f3d8, 0x0202f3e8) and our driver set them.
    fn capture_wired(&mut self) -> bool {
        const PINS: u32 = 0x5bfc;
        if self.sprv[0xb000] & 1 != 0 && !self.clocked(crate::wiring::Peripheral::Capture) {
            return false;
        }
        let wired = self.clock_runs(crate::wiring::Peripheral::Capture) && self.sprv[0x8348] >> 10 & 3 == 2 && self.sprv[0x810c] & PINS == PINS && self.sprv[0x804c] & PINS == PINS;
        if !wired && self.sprv[0xb000] & 1 != 0 && self.log_once(75, 0) {
            elog!(self, "capture: on, but the sensor's clock or data pins are not set up (PMUX_CON2 (8348) bits 11:10 = {}, GPIOD_FEN (810c) = {:04x}, GPIOD_DIR (804c) = {:04x}; wanted 2, and {:04x} in both): no pictures",
                self.sprv[0x8348] >> 10 & 3, self.sprv[0x810c], self.sprv[0x804c], PINS);
        }
        wired
    }

    // ---- sensor input (0xb000..): frames of a test pattern
    fn dvp_frame_write(&mut self, lab: &Lab, s: usize) {
        let w = self.sprv[0xb180] & 0xffff;
        let h = self.sprv[0xb180] >> 16;
        let pitch = self.sprv[0xb068];
        if w == 0 || h == 0 || w > 640 || h > 480 || pitch < w {
            if self.log_once(31, self.sprv[0xb180]) {
                elog!(self, "capture: bad scaled size DVP_SCASIZE (b180)={:08x} DVP_STRIDE (b068)={:x}", self.sprv[0xb180], pitch);
            }
            return;
        }
        let (ya, ca) = (self.sprv[0xb060], self.sprv[0xb064]);
        if self.mem_mut(ya, pitch * h).is_none() || self.mem_mut(ca, pitch * (h / 2)).is_none() {
            if self.log_once(32, ya) {
                elog!(self, "capture: destination {:08x} / {:08x} outside memory", ya, ca);
            }
            return;
        }
        let mirror = lab.sensor_reg[s][0][0x31] & 4 == 0;
        // the part of the sensor's picture the scaler takes (stock 0x0202f9d4: end << 16 | start); nothing written: all of it
        let part = |v: u32, all: u32| if v >> 16 > (v & 0xffff) && v >> 16 <= all { (v & 0xffff, (v >> 16) - (v & 0xffff)) } else { (0, all) };
        let ((left, mut across), (top, mut down)) = (part(lab.dvp_window.0, 640), part(lab.dvp_window.1, 480));
        // The scale factors (0xb184/0xb188, source pixels per output pixel pair, 16.16) act at once, the window only once latched:
        // inferred from the camera, where changing the window without the latch zoomed on the top-left corner.
        let scaled = |reg: u32, out: u32, all: u32| (((reg as u64 * (out / 2) as u64 + 0xffff) >> 16) as u32).min(all);
        if self.sprv[0xb184] != 0 && self.sprv[0xb188] != 0 {
            (across, down) = (scaled(self.sprv[0xb184], w, 640 - left), scaled(self.sprv[0xb188], h, 480 - top));
        }
        let bar = (lab.dvp_frames * 4 % w as u64) as u32;
        let luma = self.mem_mut(ya, pitch * h).unwrap();
        let (scene, scene_vu) = match &lab.opt.selfie {
            Some(own) if s == 1 => (Some(own), &lab.opt.selfie_vu),
            _ => (lab.opt.scene.as_ref(), &lab.opt.scene_vu),
        };
        if let Some(scene) = scene {
            // the scene picture, box-averaged over the source pixels each output pixel covers, mirrored as the test pattern is
            for y in 0..h {
                let (y0, y1) = (top + y * down / h, top + ((y + 1) * down / h).max(y * down / h + 1));
                for x in 0..w {
                    let sx = if mirror { w - 1 - x } else { x };
                    let (x0, x1) = (left + sx * across / w, left + ((sx + 1) * across / w).max(sx * across / w + 1));
                    let (mut sum, mut n) = (0u32, 0u32);
                    for yy in y0..y1 {
                        for xx in x0..x1 {
                            sum += scene[(yy * 640 + xx) as usize] as u32;
                            n += 1;
                        }
                    }
                    luma[(y * pitch + x) as usize] = ((sum + n / 2) / n) as u8;
                }
            }
            let chroma = self.mem_mut(ca, pitch * (h / 2)).unwrap();
            for y in 0..h / 2 {
                let sy = (top + (y * 2 + 1) * down / h) / 2; // source chroma row (320 x 240 grid)
                let mut x = 0;
                while x < w {
                    let sx = if mirror { w - 1 - x } else { x };
                    let sx = ((left + sx * across / w) / 2).min(319);
                    let (v, u) = match scene_vu {
                        Some(vu) => (vu[((sy * 320 + sx) * 2) as usize], vu[((sy * 320 + sx) * 2 + 1) as usize]),
                        None => (128, 128),
                    };
                    chroma[(y * pitch + x) as usize] = v;
                    chroma[(y * pitch + x + 1) as usize] = u;
                    x += 2;
                }
            }
            return;
        }
        for y in 0..h {
            for x in 0..w {
                let sx = if mirror { w - 1 - x } else { x };
                let mut value = 40 + sx * 160 / w + (y * 40 / h); // a ramp: darker at the sensor's left
                if sx >= bar && sx < bar + 8 {
                    value = 255; // the moving bar
                }
                if y >= h / 2 - 20 && y < h / 2 + 20 && sx >= 20 && sx < 60 + 60 * s as u32 && (sx.wrapping_sub(20)) % 60 < 40 {
                    value = 255; // one block: sensor 0; two: sensor 1
                }
                if y >= h - 24 && sx < w / 8 {
                    value = 16; // a black corner at the sensor's bottom left
                }
                luma[(y * pitch + x) as usize] = value as u8;
            }
        }
        let chroma = self.mem_mut(ca, pitch * (h / 2)).unwrap();
        for y in 0..h / 2 {
            let mut x = 0;
            while x < w {
                chroma[(y * pitch + x) as usize] = if s != 0 { 100 } else { 160 }; // V: sensor 0 reddish, sensor 1 greenish-blue
                chroma[(y * pitch + x + 1) as usize] = if s != 0 { 160 } else { 110 }; // U
                x += 2;
            }
        }
    }
    fn dvp_poll(&mut self, lab: &mut Lab) {
        if !lab.opt.dvp {
            return;
        }
        let period = (lab.opt.dvp_ms * 1e9) as u64;
        let now = self.now_ps();
        loop {
            if lab.dvp_in_frame {
                if now < lab.dvp_end_ps {
                    return;
                }
                lab.dvp_in_frame = false;
                if lab.dvp_capturing {
                    lab.dvp_capturing = false;
                    if let Some(s) = self.sensor_current(lab) {
                        auto_exposure(lab, s);
                        self.dvp_frame_write(lab, s);
                    }
                    self.sprv[0xb00c] |= 2;
                    self.sprv[0xb018] &= !0x40000;
                }
                continue;
            }
            if now < lab.dvp_next_start_ps {
                return;
            }
            let mut start = lab.dvp_next_start_ps;
            lab.dvp_next_start_ps += period;
            if now - start > 10 * period {
                // after a long gap: do not replay it
                lab.dvp_next_start_ps = now + period;
                start = now;
            }
            let s = if lab.opt.sensors { self.sensor_current(lab) } else { None };
            let Some(s) = s else { continue };
            if !self.sensor_sends(lab, s) || !self.capture_wired() {
                continue; // nothing comes in
            }
            if self.sprv[0xb000] & 1 == 0 {
                continue;
            }
            if self.sprv[0xb008] & 0x80000 != 0 {
                // The window is taken at a frame's start, when 0xb008 bit 19 asks for it (stock
                // 0x0202fb84), and only while the peripheral runs (measured).
                lab.dvp_window = (self.sprv[0xb030], self.sprv[0xb034]);
                self.sprv[0xb008] &= !0x80000;
            }
            if lab.opt.dvp_stall != 0 && lab.dvp_frames >= lab.opt.dvp_stall {
                continue;
            }
            lab.dvp_frames += 1;
            self.sprv[0xb00c] |= 8;
            if (0xb18c..=0xb1e8).step_by(4).all(|s| self.sprv[s] == 0) && self.log_once(73, 0) {
                elog!(self, "capture: the scaler's 24 filter words (DVP_COEF0 (b18c)..DVP_COEF23 (b1e8)) are all 0: what the camera gives then is not known; the picture is made all the same");
            }
            lab.dvp_in_frame = true;
            lab.dvp_end_ps = start + period * 96 / 100;
            lab.dvp_capturing = self.sprv[0xb018] & 0x40000 != 0;
        }
    }
}

// ---- SD card on the SD0 controller (0x9880..0x98a4): INVENTED, read off appotech-sdk/src/sd.c and research/sd.md.
//
// The controller as the driver uses it:
// * CONTROL 0x9880: written bits 0 (on), 1 (clock DAT0 while waiting), 2 (four bits), 3 and 31 (high speed), 6;
//   read: those plus the status bits 11 (CRC error), 15 (DATA_DONE), 16 (transfer error), 17 (CMD_DONE),
//   19 (no response), 20 (DAT0 high: card not busy), 22:21 (the card's data-response token after a write:
//   10 = accepted; research/sd.md, stock 0x020750d0).
// * EVENT 0x9884: a write with a mode in bits 2:0 sends the command (1 short reply, 2 none, 3 long, 5 short + busy);
//   bits 15 and 17 written as one acknowledge DATA_DONE and CMD_DONE; bit 4 = receive, bits 4+5 = transmit. The mode
//   bits are not kept (they read back zero: the driver's acknowledge() writes back what it reads and must not send a
//   command again), nor are the acknowledge bits.
// * COMMAND 0x9898 = index | 0x40; ARGUMENT 0x989c: the argument when written, the short reply when read.
// * LONG_RESPONSE 0x988c: where a long reply goes (0x2000 SRAM), with the bytes of each 32-bit word reversed
//   (sd.c reads byte i at 0x2000 + (i ^ 3)).
// * DMA_ADDRESS 0x9890, DMA_LENGTH 0x9894: one block per arm. A nonzero length arms it; the transfer runs as soon as
//   the direction is known (EVENT bit 4 or 5, then or at the arm) and the card has a block to send or expects one.
//   So a receive armed before CMD17/CMD18 fills when the command completes, and one re-armed while a CMD18 stream is
//   open fills at once (the driver's read-ahead). DMA_LENGTH 0 disarms. Longer than 512: transfer error (research/sd.md).
// * CLOCK 0x9888 reads zero (research/sd.md: write-only).
// Not modelled: interrupts (the driver polls), clock rates, CRC errors, four-bit data timing.
const SD_CONTROL_STATUS: u32 = (1 << 11) | (1 << 15) | (1 << 16) | (1 << 17) | (1 << 19) | (1 << 20) | (3 << 21);
const SD_CMD_DONE: u32 = 1 << 17;
const SD_DATA_DONE: u32 = 1 << 15;
const SD_NO_REPLY: u32 = 1 << 19;
const SD_XFER_ERROR: u32 = 1 << 16;
const SD_CARD_READY: u32 = 1 << 20;
const SD_RCA: u32 = 0x4d45; // "ME", invented

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum SdState {
    Idle = 0,
    Ready = 1,
    Ident = 2,
    Stby = 3,
    Tran = 4,
    Data = 5,
    Rcv = 6,
}

/// What the card sends or takes next on the data lines.
enum SdData {
    None,
    /// A fixed block (CMD6 status, ACMD13 SD status, ACMD51 SCR).
    Fixed(Vec<u8>),
    /// Sector n, then n+1... while `stream` (CMD18/CMD25), else that one sector (CMD17/CMD24).
    Sectors { next: u32, stream: bool },
}

pub(crate) struct Sd {
    image: Vec<u8>,
    sectors: u32,
    pub written: bool,
    control: u32,
    status: u32,
    event: u32,
    command: u32,
    argument: u32,
    reply: u32,
    long_address: u32,
    dma_address: u32,
    dma_length: u32,
    armed: bool,
    /// None until known; Some(true) = transmit (to the card).
    transmit: Option<bool>,
    state: SdState,
    app: bool,
    rca: u32,
    four_bit: bool,
    sending: SdData,
    receiving: SdData,
    old: bool,
    busy_until: f64,
    /// When a command answered at the end of the card's work (mode 5) is done.
    reply_at: f64,
    /// When the last block ended.
    data_at: f64,
    /// Writings ended.
    ends: u64,
    transfers: u64,
    pub commands: u64,
    pub blocks_read: u64,
    pub blocks_written: u64,
}

impl Sd {
    fn new(mut image: Vec<u8>, old: bool) -> Self {
        // capacity in whole C_SIZE units of 512 KiB, at least one
        let unit = 512 * 1024;
        let size = image.len().max(1).div_ceil(unit) * unit;
        image.resize(size, 0);
        Sd {
            sectors: (size / 512) as u32,
            image,
            written: false,
            control: 0,
            status: SD_CARD_READY,
            event: 0,
            command: 0,
            argument: 0,
            reply: 0,
            long_address: 0x2000,
            dma_address: 0,
            dma_length: 0,
            armed: false,
            transmit: None,
            state: SdState::Idle,
            app: false,
            rca: 0,
            four_bit: false,
            sending: SdData::None,
            receiving: SdData::None,
            old,
            busy_until: 0.0,
            reply_at: 0.0,
            data_at: 0.0,
            ends: 0,
            transfers: 0,
            commands: 0,
            blocks_read: 0,
            blocks_written: 0,
        }
    }
    fn read(&mut self, s: u32) -> u32 {
        match s {
            0x9880 => self.control | self.status,
            0x9884 => self.event,
            0x9888 => 0,
            0x988c => self.long_address,
            0x9890 => self.dma_address,
            0x9894 => self.dma_length,
            0x9898 => self.command,
            0x989c => self.reply,
            _ => 0,
        }
    }
    /// The card status of an R1 reply: current state, READY_FOR_DATA, APP_CMD.
    fn r1(&self) -> u32 {
        (self.state as u32) << 9 | 1 << 8 | if self.app { 1 << 5 } else { 0 }
    }
    fn cid() -> [u8; 16] {
        // manufacturer 0x00, OEM "EM", product "VPCSD", revision 1.0, serial 1, made 2026-12; CRC not computed
        [0x00, b'E', b'M', b'V', b'P', b'C', b'S', b'D', 0x10, 0, 0, 0, 1, 0x01, 0xac, 0x01]
    }
    fn csd(&self) -> [u8; 16] {
        let mut c = [0u8; 16];
        let mut set = |high: u32, low: u32, value: u32| {
            for b in low..=high {
                if value >> (b - low) & 1 != 0 {
                    c[((127 - b) / 8) as usize] |= 1 << (b % 8);
                }
            }
        };
        set(127, 126, if self.old { 0 } else { 1 }); // CSD version 2.0 (SDHC/SDXC)
        set(119, 112, 0x0e); // TAAC
        set(103, 96, 0x32); // TRAN_SPEED 25 MHz
        set(95, 84, 0x5b5); // command classes 0, 2, 4, 5, 7, 8, 10 (10 = CMD6)
        set(83, 80, 9); // READ_BL_LEN 512
        if self.old {
            set(73, 62, self.sectors / 512 - 1); // C_SIZE
            set(49, 47, 7); // C_SIZE_MULT
        } else {
            set(69, 48, self.sectors / 1024 - 1); // C_SIZE
        }
        set(46, 46, 1); // ERASE_BLK_EN
        set(45, 39, 0x7f); // SECTOR_SIZE
        set(28, 26, 2); // R2W_FACTOR
        set(25, 22, 9); // WRITE_BL_LEN 512
        set(0, 0, 1);
        c
    }
}

impl<H: Host> Emu<H> {
    /// True when `--sensors` gave the bench's two sensors (stock mode then leaves the sensor I2C bus to them).
    pub(crate) fn lab_has_sensors(&self) -> bool {
        self.lab.as_ref().map_or(false, |l| l.opt.sensors)
    }
    /// True when `--dvp` gave the bench's sensor input.
    pub(crate) fn lab_has_dvp(&self) -> bool {
        self.lab.as_ref().map_or(false, |l| l.opt.dvp)
    }
    /// True when `--sd` gave a card model (stock mode then leaves the SD registers to it).
    pub(crate) fn lab_has_sd(&self) -> bool {
        self.lab.as_ref().map_or(false, |l| l.sd.is_some())
    }
    /// The SD card's image and whether anything was written to it (None: no SD model).
    pub fn sd_image(&self) -> Option<(&[u8], bool)> {
        self.lab.as_ref()?.sd.as_ref().map(|sd| (&sd.image[..], sd.written))
    }
    /// SD commands, blocks read, blocks written so far.
    pub fn sd_counts(&self) -> Option<(u64, u64, u64)> {
        self.lab.as_ref()?.sd.as_ref().map(|sd| (sd.commands, sd.blocks_read, sd.blocks_written))
    }

    fn sd_write(&mut self, lab: &mut Lab, s: u32, v: u32) {
        let now = self.now();
        let sd = lab.sd.as_mut().unwrap();
        match s {
            0x9880 => sd.control = v & !SD_CONTROL_STATUS,
            0x9884 => {
                // The BootROM starts a block and only then clears "data done" (0x00104f8c, 0x00104f98): a real block
                // takes longer than that. **Invented**: an end of block less than 2 us old is not cleared.
                let late = if now - sd.data_at < 2e-6 { SD_DATA_DONE } else { 0 };
                sd.status &= !(v & (SD_CMD_DONE | SD_DATA_DONE) & !late);
                sd.event = v & !(7 | SD_CMD_DONE | SD_DATA_DONE);
                if sd.armed && sd.transmit.is_none() && v & 0x30 != 0 {
                    sd.transmit = Some(v & 0x20 != 0);
                }
                if v & 7 != 0 {
                    self.sd_command(lab, v & 7);
                }
            }
            0x988c => sd.long_address = v,
            0x9890 => sd.dma_address = v,
            0x9894 => {
                sd.dma_length = v;
                sd.armed = v != 0;
                sd.transmit = if !sd.armed || sd.event & 0x30 == 0 { None } else { Some(sd.event & 0x20 != 0) };
                if sd.armed {
                    sd.status &= !(SD_XFER_ERROR | (3 << 21));
                }
            }
            0x9898 => sd.command = v,
            0x989c => sd.argument = v,
            _ => {}
        }
        self.sd_transfer(lab);
    }

    /// Whether the card has been taken out (`--sd-eject`).
    fn sd_out(&mut self, lab: &Lab) -> bool {
        let out = lab.opt.sd_eject.is_some_and(|at| self.now() >= at);
        if out && self.log_once(53, 0) {
            elog!(self, "sd: the card is out");
        }
        out
    }

    fn sd_command(&mut self, lab: &mut Lab, mode: u32) {
        let out = self.sd_out(lab);
        let (now, busy, stall) = (self.now(), lab.opt.sd_busy * 1e-6, lab.opt.sd_stall * 1e-3);
        // the controller's clock, and the card's three lines its own (wiring.rs)
        let connected = self.clocked(crate::wiring::Peripheral::Sd) && self.routed_or_said(&crate::wiring::SD_PINS);
        let sd = lab.sd.as_mut().unwrap();
        let index = sd.command & 0x3f;
        let arg = sd.argument;
        let app = sd.app;
        sd.app = false;
        sd.reply_at = now;
        sd.commands += 1;
        sd.status &= !(SD_CMD_DONE | SD_NO_REPLY);
        let mut unarmed = false;
        // Some(reply), or None: the card does not answer
        let mut long: Option<[u8; 16]> = None;
        let reply: Option<u32> = if out || !connected || sd.control & 1 == 0 {
            None
        } else if app {
            match index {
                6 => {
                    // ACMD6: bus width, 0 one bit, 2 four bits
                    if sd.state != SdState::Tran {
                        None
                    } else {
                        sd.four_bit = arg & 3 == 2;
                        Some(sd.r1() | 1 << 5)
                    }
                }
                13 => {
                    let mut b = vec![0u8; 64];
                    b[0] = if sd.four_bit { 0x80 } else { 0 };
                    b[8] = 2; // speed class 4 (invented)
                    b[10] = 0x90; // AU size
                    sd.sending = SdData::Fixed(b);
                    Some(sd.r1() | 1 << 5)
                }
                41 => {
                    if sd.state == SdState::Idle {
                        sd.state = SdState::Ready;
                    }
                    // powered up, high capacity if the host said it supports it (CMD8 sent), 2.7..3.6 V
                    Some(0x8000_0000 | if sd.old { 0 } else { arg & 0x4000_0000 } | 0x00ff_8000)
                }
                51 => {
                    sd.sending = SdData::Fixed(vec![0x02, 0x35, 0x80, 0x00, 0, 0, 0, 0]);
                    Some(sd.r1() | 1 << 5)
                }
                _ => None,
            }
        } else {
            match index {
                0 => {
                    sd.state = SdState::Idle;
                    sd.rca = 0;
                    sd.four_bit = false;
                    sd.sending = SdData::None;
                    sd.receiving = SdData::None;
                    Some(0)
                }
                2 if sd.state == SdState::Ready => {
                    sd.state = SdState::Ident;
                    long = Some(Sd::cid());
                    Some(0)
                }
                3 if matches!(sd.state, SdState::Ident | SdState::Stby) => {
                    sd.rca = SD_RCA << 16;
                    let r = sd.rca | (sd.state as u32) << 9 | 1 << 8; // R6: the state the command found
                    sd.state = SdState::Stby;
                    Some(r)
                }
                6 if sd.state == SdState::Tran => {
                    // SWITCH_FUNC, group 1: function 1 (high speed) is supported and gets selected
                    let mut b = vec![0u8; 64];
                    b[1] = 0x64; // 100 mA
                    b[12] = 0x80;
                    b[13] = 0x03; // group 1 supports functions 0 and 1
                    b[16] = if arg & 15 == 1 { 1 } else { 0 };
                    b[17] = 0x02; // data structure version 1
                    sd.sending = SdData::Fixed(b);
                    Some(sd.r1())
                }
                7 => {
                    if arg & 0xffff_0000 == sd.rca && sd.rca != 0 {
                        let r = sd.r1();
                        sd.state = SdState::Tran;
                        Some(r)
                    } else {
                        sd.state = SdState::Stby;
                        None // deselect: no reply
                    }
                }
                8 if !sd.old => Some(arg & 0xfff), // voltage accepted, check pattern echoed
                9 if sd.state == SdState::Stby && arg & 0xffff_0000 == sd.rca => {
                    long = Some(sd.csd());
                    Some(0)
                }
                12 => {
                    let r = sd.r1();
                    if sd.state == SdState::Rcv {
                        sd.ends += 1;
                        sd.busy_until = now + busy + if sd.ends % 50 == 0 { stall } else { 0.0 };
                        // seen on the camera: the controller has the reply when the card is no longer busy
                        sd.reply_at = if mode == 5 { sd.busy_until } else { now };
                    }
                    sd.sending = SdData::None;
                    sd.receiving = SdData::None;
                    if matches!(sd.state, SdState::Data | SdState::Rcv) {
                        sd.state = SdState::Tran;
                    }
                    Some(r)
                }
                13 if arg & 0xffff_0000 == sd.rca => Some(sd.r1()),
                16 => Some(sd.r1()),
                17 | 18 | 24 | 25 if sd.state == SdState::Tran => {
                    let r = sd.r1();
                    // docs/hardware/soc/sd.md, "Reading sectors": the receiving is armed before the command (the BootROM's order)
                    unarmed = index < 24 && !(sd.armed && sd.transmit == Some(false));
                    let misplaced = sd.old && arg % 512 != 0;
                    let arg = if sd.old { arg / 512 } else { arg };
                    if arg >= sd.sectors || misplaced {
                        Some(r | 1 << 31) // OUT_OF_RANGE
                    } else {
                        let data = SdData::Sectors { next: arg, stream: index == 18 || index == 25 };
                        if index < 24 {
                            sd.sending = data;
                            sd.state = SdState::Data;
                        } else {
                            sd.receiving = data;
                            sd.state = SdState::Rcv;
                        }
                        Some(r)
                    }
                }
                55 => {
                    sd.app = true;
                    Some(sd.r1() | 1 << 5)
                }
                _ => None,
            }
        };
        if unarmed && self.log_once(98, index) {
            elog!(self, "sd: command {} (read) is sent with no receiving armed: its data does not come until one is. Before the command: SD_DMAADR (9890), SD_DMALEN (9894), \
                then bit 4 of SD_EVENT (9884) in a write of its own", index);
        }
        if self.verbose > 1 {
            elog!(self, "sd: {}CMD{} {:08x} mode {} -> {}", if app { "A" } else { "" }, index, arg, mode,
                reply.map_or("no reply".into(), |r| format!("{:08x}", r)));
        }
        let sd = lab.sd.as_mut().unwrap();
        match reply {
            None => sd.status |= SD_NO_REPLY,
            Some(r) => {
                sd.reply = if mode == 2 { 0 } else { r };
                // The BootROM looks in the command register for the index the card sends back (0x00101b6c). **Invented**.
                if mode != 2 {
                    sd.command = sd.command & !0xff | index;
                }
            }
        }
        sd.status |= SD_CMD_DONE;
        if let (Some(reg), true) = (long, mode == 3) {
            let a = sd.long_address;
            match self.mem_mut(a, 16) {
                Some(m) => {
                    for i in 0..16 {
                        m[i ^ 3] = reg[i];
                    }
                }
                None => {
                    if self.log_once(50, a) {
                        elog!(self, "sd: long reply address {:08x} is not memory", a);
                    }
                }
            }
        }
    }

    /// Runs the armed DMA if the card is ready for it.
    fn sd_transfer(&mut self, lab: &mut Lab) {
        if self.sd_out(lab) {
            return;
        }
        let now = self.now();
        let sd = lab.sd.as_mut().unwrap();
        let Some(transmit) = sd.transmit else { return };
        if !sd.armed {
            return;
        }
        let ready = if transmit { !matches!(sd.receiving, SdData::None) } else { !matches!(sd.sending, SdData::None) };
        if !ready {
            return;
        }
        sd.armed = false;
        let (a, n) = (sd.dma_address, sd.dma_length);
        // docs/hardware/soc/sd.md, "Bit 1 of 0x9880 during a transfer": every transfer seen to work on the camera had it clear.
        if sd.control & 2 != 0 && self.log_once(95, 0) {
            elog!(self, "sd: a transfer is started with bit 1 of SD_CON (9880) still set: whether that works on the camera is not known (every transfer seen to work there had it clear); it does here");
        }
        if transmit && now < sd.busy_until {
            sd.status |= SD_XFER_ERROR | SD_DATA_DONE;
            elog!(self, "sd: a sector sent while the card is busy");
            return;
        }
        if n == 512 {
            sd.transfers += 1;
            if lab.opt.sd_fail != 0 && sd.transfers % lab.opt.sd_fail == 0 {
                sd.status |= SD_XFER_ERROR | SD_DATA_DONE;
                return;
            }
        }
        if n > 512 {
            sd.status |= SD_XFER_ERROR | SD_DATA_DONE;
            if self.log_once(51, n) {
                elog!(self, "sd: DMA length {} is more than one block: transfer error", n);
            }
            return;
        }
        self.dma_aligned("the card's sector", 0x9890, a, 16);
        if self.mem(a, n).is_none() {
            sd.status |= SD_XFER_ERROR | SD_DATA_DONE;
            if self.log_once(52, a) {
                elog!(self, "sd: DMA address {:08x}+{:x} is not memory", a, n);
            }
            return;
        }
        if transmit {
            let SdData::Sectors { next, stream } = sd.receiving else {
                sd.receiving = SdData::None;
                return;
            };
            let o = next as usize * 512;
            self.dma_reads("card", a, n);
            let data = self.mem(a, n).unwrap().to_vec();
            let sd = lab.sd.as_mut().unwrap();
            sd.image[o..o + n as usize].copy_from_slice(&data);
            sd.written = true;
            sd.blocks_written += 1;
            let stall = if sd.blocks_written % 500 == 0 { lab.opt.sd_stall * 1e-3 } else { 0.0 };
            sd.busy_until = now + lab.opt.sd_busy * 1e-6 + stall;
            sd.status |= 2 << 21; // data-response token "accepted"
            if stream && next + 1 < sd.sectors {
                sd.receiving = SdData::Sectors { next: next + 1, stream };
            } else {
                sd.receiving = SdData::None;
                sd.state = SdState::Tran;
            }
        } else {
            let mut block = vec![0u8; n as usize];
            match &sd.sending {
                SdData::Fixed(b) => {
                    let k = b.len().min(block.len());
                    block[..k].copy_from_slice(&b[..k]);
                    sd.sending = SdData::None;
                }
                &SdData::Sectors { next, stream } => {
                    let o = next as usize * 512;
                    block.copy_from_slice(&sd.image[o..o + n as usize]);
                    sd.blocks_read += 1;
                    if stream && next + 1 < sd.sectors {
                        sd.sending = SdData::Sectors { next: next + 1, stream };
                    } else {
                        sd.sending = SdData::None;
                        if !stream {
                            sd.state = SdState::Tran;
                        }
                    }
                }
                SdData::None => {}
            }
            self.mem_mut(a, n).unwrap().copy_from_slice(&block);
        }
        let now = self.now();
        let sd = lab.sd.as_mut().unwrap();
        sd.status |= SD_DATA_DONE;
        sd.data_at = now;
    }
}

#[test]
fn sensor_supply_on_flash_boot() {
    struct Silent;
    impl Host for Silent {
        fn log(&mut self, _: u64, _: u32, _: core::fmt::Arguments) {}
        fn uart_line(&mut self, _: u64, _: &[u8]) {}
        fn audio(&mut self, _: &[i16], _: u32) {}
    }
    // Probe register 1 through the lab I2C controller. Status bit 7 means no ACK.
    fn probe(e: &mut Emu<Silent>) -> Option<u32> {
        for byte in [0x42, 0x01, 0x43] {
            if byte != 0x01 {
                e.spr_write(0x90a0, 0x80);
            }
            e.spr_write(0x909c, byte);
            e.spr_write(0x90a0, 0x10);
            if e.spr_read(0x90a4) & 0x80 != 0 {
                e.spr_write(0x90a0, 0x40);
                return None;
            }
        }
        e.spr_write(0x90a0, 0x28);
        let id = e.spr_read(0x9098);
        e.spr_write(0x90a0, 0x40);
        Some(id)
    }
    let mut e = Emu::new(Silent);
    e.set_lab(LabOptions { sensors: true, ..LabOptions::default() });
    e.spr_write(0x8868, 0x1000); // sensor 1 asleep
    let route = |e: &mut Emu<Silent>| (e.spr_write(0x8348, 3), e.spr_write(0x810c, 0xa000)).0; // the bus on PD13 and PD15
    route(&mut e);
    assert_eq!(probe(&mut e), Some(0x39)); // RAM launch
    e.stock_reset();
    route(&mut e);
    e.spr_write(0x8868, 0x1030);
    assert_eq!(probe(&mut e), None); // supply output 0 alone is insufficient
    e.pmic[0x58] |= 0x08;
    e.pmic[0x40] |= 0x10;
    e.spr_write(0x8868, 0x1000);
    assert_eq!(probe(&mut e), None); // PMIC alone is insufficient
    e.spr_write(0x8868, 0x1030);
    assert_eq!(probe(&mut e), None); // not at once
    e.stock.as_mut().unwrap().supply0_at = -1.0;
    assert_eq!(probe(&mut e), Some(0x39));
    e.spr_write(0x804c, 0);
    e.spr_write(0x800c, 2); // sensor 0 asleep
    e.spr_write(0x8868, 0x2e); // sensor 1 awake, supply output 0 still on
    assert_eq!(probe(&mut e), Some(0x39));
    e.spr_write(0x8868, 0x0e);
    assert_eq!(probe(&mut e), None);
}

/// INVENTED automatic exposure: while page 1 register 32 bit 0 is set, the lines in page 0 registers 03/04 follow the
/// scene's mean (brighter, shorter), under the cap of page 1 register 02 (151 lines a step). The pictures do not change.
fn auto_exposure(lab: &mut Lab, s: usize) {
    if lab.sensor_reg[s][1][0x32] & 1 == 0 {
        return;
    }
    let scene = match &lab.opt.selfie {
        Some(own) if s == 1 => Some(own),
        _ => lab.opt.scene.as_ref(),
    };
    let mean = scene.map_or(100, |p| p.iter().step_by(97).map(|&v| v as u64).sum::<u64>() / p.len().div_ceil(97).max(1) as u64);
    let cap = lab.sensor_reg[s][1][0x02] as u64 * 151;
    let lines = (20_000 / mean.max(1)).min(cap).max(1);
    lab.sensor_reg[s][0][0x03] = (lines >> 8) as u8;
    lab.sensor_reg[s][0][0x04] = lines as u8;
}
