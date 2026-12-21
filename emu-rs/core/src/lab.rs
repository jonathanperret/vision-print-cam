//! Bench models for the experiments (sensorid, preview, printer1 to printer4): peripherals the DOOM image never
//! touches, each off unless asked for, so that a run without them is exactly the plain emulator. They were first
//! written as additions to per-experiment copies of the C emulator (`*/emu-copy/src/soc.c`, retired 2026-12-21);
//! the behaviour and the text of every trace line are the same here, so the experiments' checking scripts read
//! them unchanged.
//!
//! What each model rests on:
//! * write trace, register presets: plain bookkeeping;
//! * ADC channel 1 (the head thermistor on this camera): a fixed value, optionally changing at a given time;
//! * timer 3 (0x9830..0x9838) as the stock set-up 0x020290b0 implies: control = prescaler << 11 | 9, the counter
//!   runs at the CPU clock >> prescaler and wraps after the reload value 0x9838. Only the free-running use, no
//!   interrupt. The real rate is what an image measures;
//! * paper sensor on PA7, powered by PB6, as step 2 measured it on the camera (logs/printer2-*.log): with PA7 an
//!   input (0x8040 bit 7), a read of 0x8000 gives bit 7 = 0 if PB6 is high (0x8004 bit 6) and there is paper;
//! * I2C controller and devices: INVENTED. The controller behaviour is a guess that fits the stock transfer code
//!   (0x0202b68c..0x0202b7d4); the simple device answers one register; the two "ID 39" sensors (page register fd,
//!   power-downs PD1 and 0x8868 bit 12 as re/sensor/notes.md reads them) only exercise an image's code paths;
//! * capture block (0xb000..): INVENTED frames of a test pattern written as NV21 where the image asks, or of a scene picture
//!   given by the user (`scene`: 640 x 480 luma, box-averaged to the size the image asks, grey chroma);
//! * panel tearing-effect line: INVENTED, a804 bit 4 raised once per period while a800 bit 5 is set;
//! * thermal head and paper: INVENTED. No datasheet of this head is known. It is the usual 384-dot interface as
//!   the stock driver (0x0204ab68) drives it: a 384-stage shift register clocked by PD13 (0x800c bit 13), data PD15
//!   (bit 15) taken at each rising clock edge, the new bit entering stage 0; a latch copying the shift register to
//!   the dot drivers while PB5 (0x8004 bit 5) is low; the latched dots heated while PA9 (0x8000 bit 9) is high, if
//!   PB6 (0x8004 bit 6) is high. The paper moves with the stepper phases PD0, PE10, PA3, PE11 through the stock
//!   half-step table (forward = paper out, seen on the camera, printer3), 4 half-steps per dot row (stock: 4 per
//!   printed line). The darkness of a dot is the heating time it received, black from PAPER_BLACK_PS on: that
//!   curve is invented, only "more heat, darker" is assumed.
use crate::{elog, Emu, Host};
use alloc::boxed::Box;
use alloc::format;
use alloc::string::String;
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
    pub adc1_at: Option<(f64, u32)>,
    pub timer3: bool,
    pub paper_sensor: Option<PaperSensor>,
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
    /// Tearing-effect period in milliseconds, 0 = no TE line (the plain emulator's behaviour).
    pub te_ms: f64,
    /// A 640 x 480 luma picture the capture model sends instead of its test pattern (None: the test pattern).
    pub scene: Option<Vec<u8>>,
}
impl Default for LabOptions {
    fn default() -> Self {
        LabOptions {
            spr: Vec::new(),
            write_trace: false,
            adc1: None,
            adc1_at: None,
            timer3: false,
            paper_sensor: None,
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
    /// ADC1_AT, TIMER3, PAPER, HEAD, I2C, SENSOR, SENSOR_LOG, DVP, DVP_MS, DVP_STALL, TE_MS, WTRACE), plus
    /// PAPER_STRIP (keep the printed strip). The values of HEAD, SENSOR_LOG and WTRACE (file names) are the front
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
            "ADC1_AT" => {
                let (t, n) = value.split_once(':').ok_or("ADC1_AT: T:n expected")?;
                self.adc1_at = Some((num(t)?, num(n)?));
            }
            "TIMER3" => self.timer3 = value != "0",
            "PAPER" => {
                self.paper_sensor = Some(match value {
                    "present" => PaperSensor::Present,
                    "none" => PaperSensor::Absent,
                    _ => PaperSensor::OutAt(num(value.strip_prefix("out:").ok_or("PAPER: present, none or out:T")?)?),
                })
            }
            "HEAD" => self.head_log = true,
            "PAPER_STRIP" => self.paper = value != "0",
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
    timer3_base_cycles: u64,
    timer3_base_count: u32,
    // head
    sr: [u8; DOTS],
    latched: [u8; DOTS],
    clocks: u32,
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
    dvp_in_frame: bool,
    dvp_capturing: bool,
    te_epoch: u64,
    line: String,
}

impl Lab {
    fn new(opt: LabOptions) -> Self {
        Lab {
            opt,
            timer3_base_cycles: 0,
            timer3_base_count: 0,
            sr: [0; DOTS],
            latched: [0; DOTS],
            clocks: 0,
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
            dvp_in_frame: false,
            dvp_capturing: false,
            te_epoch: 0,
            line: String::new(),
        }
    }
}

/// Registers that are plain storage for the bench models (the C copies listed them as known, which only changes
/// which "unmodelled SPR" lines the log gets).
pub(crate) fn lab_storage(s: u32) -> bool {
    (0x9830..=0x9838).contains(&s) || (0x9090..=0x90a4).contains(&s) || (0xb000..=0xb1e8).contains(&s)
}

impl<H: Host> Emu<H> {
    /// Switch bench models on (call right after `new`, before the launch): register presets are applied now.
    pub fn set_lab(&mut self, opt: LabOptions) {
        for &(a, b) in &opt.spr {
            self.sprv[a as usize] = b;
        }
        self.lab = Some(Box::new(Lab::new(opt)));
    }
    /// Replaces the capture block's scene picture (640 x 480 luma) while the image runs: the next frame is made from it.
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
        if let Some((from, value)) = lab.opt.adc1_at {
            if self.now() >= from {
                return Some(value);
            }
        }
        lab.opt.adc1
    }

    fn timer3_count(&self, lab: &Lab) -> u32 {
        let control = self.sprv[0x9830];
        let period = (self.sprv[0x9838] & 0xffff) + 1;
        if control & 1 == 0 {
            return lab.timer3_base_count;
        }
        ((lab.timer3_base_count as u64 + ((self.cycles - lab.timer3_base_cycles) >> ((control >> 11) & 7))) % period as u64) as u32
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
            0x9834 if lab.opt.timer3 => Some(self.timer3_count(&lab)),
            0x8000 if lab.opt.paper_sensor.is_some() => {
                let v = self.sprv[i];
                if self.sprv[0x8040] & 0x80 == 0 {
                    Some(v)
                } else {
                    let paper = self.sprv[0x8004] & 0x40 != 0 && self.paper_present(&lab);
                    Some(if paper { v & !0x80 } else { v | 0x80 })
                }
            }
            0xb008 | 0xb00c | 0xb018 if lab.opt.dvp => {
                self.dvp_poll(&mut lab);
                Some(self.sprv[i])
            }
            _ => None,
        };
        self.lab = Some(lab);
        result
    }

    /// Called for every register write before the plain model. True when the write was fully handled here.
    pub(crate) fn lab_spr_write(&mut self, s: u32, old: u32, v: u32) -> bool {
        let Some(mut lab) = self.lab.take() else { return false };
        let i = s as usize;
        if lab.opt.write_trace {
            let _ = write!(lab.line, "{:.6} {:08x} {:04x} {:08x} {:08x}", self.now(), self.pc, s, old, v);
            self.lab_trace(Trace::Writes, &mut lab);
        }
        if lab.opt.head() && matches!(s, 0x8000 | 0x8004 | 0x800c | 0x8010) {
            self.head_write(&mut lab, s, old, v);
        }
        let mut done = false;
        if s == 0x90a0 && (lab.opt.i2c.is_some() || lab.opt.sensors) {
            self.i2c_command(&mut lab, v);
            done = true;
        } else if lab.opt.dvp && (0xb000..=0xb1e8).contains(&s) {
            self.dvp_poll(&mut lab);
            if s == 0xb00c {
                self.sprv[i] &= !v; // write one to clear
                done = true;
            }
        } else if lab.opt.timer3 && matches!(s, 0x9830 | 0x9834 | 0x9838) {
            if s == 0x9834 {
                lab.timer3_base_count = v & 0xffff;
            } else {
                lab.timer3_base_count = self.timer3_count(&lab);
            }
            lab.timer3_base_cycles = self.cycles;
            self.sprv[i] = v;
            done = true;
        }
        self.lab = Some(lab);
        done
    }

    /// TE line, from lcd_poll.
    pub(crate) fn lab_lcd_poll(&mut self) {
        let now = self.now_ps();
        let Some(lab) = self.lab.as_mut() else { return };
        if lab.opt.te_ms > 0.0 && self.sprv[0xa800] & 0x20 != 0 {
            let epoch = now / (lab.opt.te_ms * 1e9) as u64;
            if epoch != lab.te_epoch {
                lab.te_epoch = epoch;
                self.lcd_flags |= 0x10;
            }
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
            // PD13 rising edge: shift PD15 in
            lab.sr.copy_within(0..DOTS - 1, 1);
            lab.sr[0] = ((v >> 15) & 1) as u8;
            lab.clocks += 1;
            if pa9 != 0 {
                lab.pulse_clocks += 1;
                if log {
                    let _ = write!(lab.line, "X {:.6} clock edge while PA9 is high", t);
                    self.lab_trace(Trace::Head, lab);
                }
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
    fn sensors_update(&mut self, lab: &mut Lab) {
        let awake = [!((self.sprv[0x800c] & 2) != 0 && (self.sprv[0x804c] & 2) == 0), self.sprv[0x8868] & 0x1000 == 0];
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
            if lab.opt.sensors {
                let s = self.sensor_current(lab);
                if lab.i2c_first {
                    lab.i2c_first = false;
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
            self.sprv[0x9098] = if lab.opt.sensors {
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

    // ---- capture block (0xb000..): frames of a test pattern
    fn dvp_frame_write(&mut self, lab: &Lab, s: usize) {
        let w = self.sprv[0xb180] & 0xffff;
        let h = self.sprv[0xb180] >> 16;
        let pitch = self.sprv[0xb068];
        if w == 0 || h == 0 || w > 640 || h > 480 || pitch < w {
            if self.log_once(31, self.sprv[0xb180]) {
                elog!(self, "capture: bad scaled size b180={:08x} b068={:x}", self.sprv[0xb180], pitch);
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
        let bar = (lab.dvp_frames * 4 % w as u64) as u32;
        let luma = self.mem_mut(ya, pitch * h).unwrap();
        if let Some(scene) = &lab.opt.scene {
            // the scene picture, box-averaged over the source pixels each output pixel covers, mirrored as the test pattern is
            for y in 0..h {
                let (y0, y1) = (y * 480 / h, ((y + 1) * 480 / h).max(y * 480 / h + 1));
                for x in 0..w {
                    let sx = if mirror { w - 1 - x } else { x };
                    let (x0, x1) = (sx * 640 / w, ((sx + 1) * 640 / w).max(sx * 640 / w + 1));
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
                for x in 0..w {
                    chroma[(y * pitch + x) as usize] = 128;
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
            if lab.sensor_writes[s] < 349 || self.sprv[0xb000] & 1 == 0 || self.sprv[0x8840] & 0x0800_0000 != 0 {
                continue; // nothing is sent
            }
            if lab.opt.dvp_stall != 0 && lab.dvp_frames >= lab.opt.dvp_stall {
                continue;
            }
            lab.dvp_frames += 1;
            self.sprv[0xb00c] |= 8;
            self.sprv[0xb008] &= !0x80000;
            lab.dvp_in_frame = true;
            lab.dvp_end_ps = start + period * 96 / 100;
            lab.dvp_capturing = self.sprv[0xb018] & 0x40000 != 0;
        }
    }
}
