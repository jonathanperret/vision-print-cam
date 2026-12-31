//! The print head and the paper motor, register write by register write as the stock firmware drives them: its job 0x0204ae8c, print loop
//! 0x0204ab68, strobe 0x02049a00 and motor 0x0204a4e8 / 0x0204a75c (`re/printer/`). [`crate::printer`] puts a page and the rest of the
//! board around it; use this directly only for a program with its own buffer.
//!
//! Pins: PB6 head supply, PA9 strobe (high heats), PB5 latch, PD13 clock, PD15 data (both shared with the sensors' I2C), motor PD0 PE10 PA3
//! PE11, PA7 paper sensor (also the status LED), PA6 thermistor. Interrupts must be off, as they are in our programs: one during a pulse would
//! lengthen it.
//!
//! The functions that write registers keep the names of the C they were ported from, and stay out of line: their timing on the camera was
//! measured that way.
use jt5295::spr::{clear, number, read, set, write};
use jt5295::{adc, service, time::ticks, watchdog};
use core::hint::black_box;
#[cfg(feature = "print-modes")]
use core::sync::atomic::AtomicBool;
use core::sync::atomic::{AtomicU8, Ordering::Relaxed};

/// Dots of the head.
pub const DOTS: usize = 384;
/// Lines of the longest print: a photo's, or with `long-page` 736.
pub const MAX_LINES: usize = if cfg!(feature = "long-page") { 736 } else { PHOTO_LINES };
/// Lines of a photo.
const PHOTO_LINES: usize = 512;
/// Lines of the longest print whose lines are made one by one ([`job_rows`]), about 1.1 m of paper:
/// that of Julien Dorra's Panorama, 20 shots 200 dots high enlarged to the head's 384. It takes three
/// minutes or more: 20 to 22 ms a line.
#[cfg(feature = "print-rows")]
pub const MAX_ROWS: u32 = 8786;
/// Lines of the longest feed.
pub const MAX_FEED: u32 = 200;
/// Lines the stock firmware feeds after a print.
pub const TEAR_OFF_LINES: u32 = 80;

const PASSES: u32 = 32;
/// The longest pulse, in units of 1.67 us: the stock firmware's for this head's coolest band, 192 dots and density 0.
#[cfg(not(feature = "print-modes"))]
const MAX_PULSE: u32 = 120;
/// The same at the stock firmware's density High (its factory reset chooses Normal; this camera was set to High): 81 units more.
#[cfg(feature = "print-modes")]
const MAX_PULSE: u32 = 201;
/// How long the supply may stay on in a job, in ticks: 18 s. At density High a nearly black page takes about 18 s: 19.5 s with `print-modes`. 24 s
/// with `long-page`. Not stock, which has no limit. A line takes 20 to 22 ms.
const MAX_TICKS: u32 = if cfg!(feature = "long-page") {
    24 * 32768
} else if cfg!(feature = "print-modes") {
    39 * 32768 / 2
} else {
    18 * 32768
};

const PA3: u32 = 1 << 3;
const PA6: u32 = 1 << 6;
const PA7: u32 = 1 << 7;
const PA9: u32 = 1 << 9;
const PB5: u32 = 1 << 5;
const PB6: u32 = 1 << 6;
const PD0: u32 = 1 << 0;
const PD13: u32 = 1 << 13;
const PD15: u32 = 1 << 15;
const PE10: u32 = 1 << 10;
const PE11: u32 = 1 << 11;
// level registers; the others of a bank are at these offsets
const A: u32 = 0x8000;
const B: u32 = 0x8004;
const D: u32 = 0x800c;
const E: u32 = 0x8010;
const DIR: u32 = 0x40;
const PULL_UP: u32 = 0x80;
const PULL_DOWN: u32 = 0xc0;
const R100: u32 = 0x100;
const R140: u32 = 0x140;
const FORCE_HIGH: u32 = 0x1c0;
const FORCE_LOW: u32 = 0x200;
const R380: u32 = 0x380;

core::arch::global_asm!(include_str!("stock_loops.S"), options(raw));
unsafe extern "C" {
    fn pst_stock_delay20(units: u32); // units of 1.67 us
    fn pst_stock_delay500(units: u32); // units of 42 us
}

fn delay20(units: u32) {
    unsafe { pst_stock_delay20(units) }
}
fn delay500(units: u32) {
    unsafe { pst_stock_delay500(units) }
}

/// One write, whether the bit goes up or down.
#[inline(always)]
fn assign(reg: u32, bit: u32, up: bool) {
    let v = read(reg);
    write(reg, if up { v | bit } else { v & !bit });
}
/// Stock gpio_configure, 0x0203300c.
#[inline(always)]
fn configure(level: u32, bit: u32, input: bool, pull_up: bool) {
    set(level + R380, bit);
    clear(level + R100, bit);
    clear(level + R140, bit);
    if input { set(level + DIR, bit) } else { clear(level + DIR, bit) }
    clear(level + FORCE_HIGH, bit);
    clear(level + FORCE_LOW, bit);
    if pull_up { set(level + PULL_UP, bit) } else { clear(level + PULL_UP, bit) }
    clear(level + PULL_DOWN, bit);
}

/// The registers of the shared pins as a job finds them, to be put back after it.
struct Entry {
    a: [u32; 9],
    d: [u32; 9],
    route: u32,
    i2c: u32,
}
const KINDS: [u32; 9] = [0, DIR, PULL_UP, PULL_DOWN, R100, R140, FORCE_HIGH, FORCE_LOW, R380];
impl Entry {
    fn read() -> Entry {
        Entry { a: KINDS.map(|k| read(A + k)), d: KINDS.map(|k| read(D + k)), route: read(0x8348), i2c: read(0x9094) }
    }
}
/// Puts one bit of register `level + KINDS[kind]` back.
#[inline(always)]
fn put_back(level: u32, kind: usize, bit: u32, entry: &[u32; 9]) {
    assign(level + KINDS[kind], bit, entry[kind] & bit != 0);
}

/// Whether the head's supply (PB6) is on. It never should be between jobs.
pub fn supply_high() -> bool {
    read(B) & PB6 != 0
}

/// PA9 low, an output: once before the first job, since the stock firmware leaves it high.
#[inline(never)]
pub fn strobe_low() {
    pst_strobe_low()
}
#[unsafe(no_mangle)]
#[inline(never)]
fn pst_strobe_low() {
    clear(A, PA9); // 0x02049a30
    configure(A, PA9, false, false); // 0x0204ab20
    clear(A, PA9); // 0x0204ab30
}

/// After [`strobe_low`]: the other printer pins as the stock boot sets them (0x0204a9dc), if it has not run: a program started from the
/// flash. Started from RAM, or with the supply reading on, this writes nothing. The head is put to rest when the program ends.
#[inline(never)]
pub fn cold_setup() {
    service::on_stop(stop);
    pst_cold_setup()
}
/// At the end of the program: strobe low, motor and supply off, in this order.
fn stop() {
    clear(A, PA9);
    motor_all_off();
    clear(B, PB6);
}
/// Unlike the stock boot, the levels go before the directions, and the supply is not raised for a moment first (0x0204aa28).
#[unsafe(no_mangle)]
#[inline(never)]
fn pst_cold_setup() {
    if output(B, PB5, true) || supply_high() {
        return;
    }
    configure(B, PB6, false, false); // its level is low: just read
    set(B, PB5); // 0x0204ab0c
    configure(B, PB5, false, false); // 0x0204aafc
    motor_all_off();
    configure(D, PD0, false, false); // 0x0204aa6c
    configure(E, PE10, false, false); // 0x0204aa90
    configure(A, PA3, false, false); // 0x0204aab4
    configure(E, PE11, false, false); // 0x0204aad8
}

/// Whether a pin is a plain output at this level.
fn output(level: u32, bit: u32, high: bool) -> bool {
    (read(level) & bit != 0) == high && [DIR, FORCE_HIGH, FORCE_LOW, R100, R140].iter().all(|k| read(level + k) & bit == 0)
}
/// Whether the printer's pins are as the stock firmware leaves them and [`strobe_low`] made them. 0, or bits: 1 supply, 2 strobe, 4 motor, 8 latch.
pub fn check() -> u32 {
    let motor = output(D, PD0, false) && output(E, PE10, false) && output(A, PA3, false) && output(E, PE11, false);
    !output(B, PB6, false) as u32 | (!output(A, PA9, false) as u32) << 1 | (!motor as u32) << 2 | (!output(B, PB5, true) as u32) << 3
}

/// The only place that heats: stock 0x02049a00. Does nothing, and returns false, unless the supply is on and PA9 an output.
#[unsafe(no_mangle)]
#[inline(never)]
fn strobe_pulse(units: u32) -> bool {
    // capped for good before the pulse starts, not somewhere inside it
    let units = black_box(black_box(units).min(MAX_PULSE));
    if read(B) & PB6 == 0 || (read(A + DIR) | read(A + FORCE_HIGH) | read(A + R100)) & PA9 != 0 {
        return false;
    }
    set(A, PA9);
    delay20(units);
    clear(number::<A>(), PA9);
    true
}

/// Stock 0x0204ad38..0x0204adc0: one pass, dot 383 first. Half-line 0 heats the even dots, 1 the odd ones, where the byte is at most the
/// threshold. Returns the number of dots on.
#[unsafe(no_mangle)]
#[inline(never)]
fn head_shift_pass(buffer: &[u8], lines: usize, line: usize, threshold: u32, half: usize) -> u32 {
    let (mut dots, mut at) = (0, DOTS * lines + line);
    for k in (0..DOTS).rev() {
        at -= lines;
        // SAFETY: pst_job checked that the buffer has DOTS rows of `lines` bytes, and line < lines. Checked or
        // divided here, a print takes a fifth longer than the stock firmware's.
        if k & 1 == half && unsafe { *buffer.get_unchecked(at) } as u32 <= threshold {
            set(D, PD15);
            dots += 1;
        } else {
            clear(D, PD15);
        }
        set(D, PD13);
        clear(D, PD13);
    }
    dots
}
/// Stock 0x0204adc4.
#[unsafe(no_mangle)]
#[inline(never)]
fn head_latch() {
    clear(B, PB5);
    set(B, PB5);
}
/// Stock 0x0204af04..0x0204af48.
#[unsafe(no_mangle)]
#[inline(never)]
fn head_pins_setup() {
    configure(D, PD15, false, false);
    clear(D, PD15);
    configure(D, PD13, false, false);
    clear(D, PD13);
}
#[unsafe(no_mangle)]
#[inline(never)]
fn head_pins_restore(e: &Entry) {
    macro_rules! back {
        ($($kind:literal)*) => { $(put_back(D, $kind, PD13, &e.d); put_back(D, $kind, PD15, &e.d);)* };
    }
    back!(8 4 5 0 1 6 7 2 3);
}
/// Stock 0x0202b648: the I2C controller gives its two pins up.
#[unsafe(no_mangle)]
#[inline(never)]
fn i2c_off() {
    clear(0x8348, 7);
    clear(0x9094, 0x80);
}
#[unsafe(no_mangle)]
#[inline(never)]
fn i2c_route_restore(e: &Entry) {
    clear(0x8348, 7);
    set(0x8348, e.route & 7);
}
#[unsafe(no_mangle)]
#[inline(never)]
fn i2c_controller_restore(e: &Entry) {
    assign(0x9094, 0x80, e.i2c & 0x80 != 0);
}

/// Stock 0x02049a48: PA6 an input with pull-up.
#[unsafe(no_mangle)]
#[inline(never)]
fn thermistor_pin_setup() {
    configure(A, PA6, true, true);
}
#[unsafe(no_mangle)]
#[inline(never)]
fn thermistor_pin_restore(e: &Entry) {
    macro_rules! back {
        ($($kind:literal)*) => { $(put_back(A, $kind, PA6, &e.a);)* };
    }
    back!(2 3 6 7 1 5 4 8);
}
/// Stock 0x0204aee0: PA7 an input.
#[unsafe(no_mangle)]
#[inline(never)]
fn paper_pin_setup() {
    configure(A, PA7, true, false);
}
#[unsafe(no_mangle)]
#[inline(never)]
fn paper_pin_restore(e: &Entry) {
    macro_rules! back {
        ($($kind:literal)*) => { $(put_back(A, $kind, PA7, &e.a);)* };
    }
    back!(2 3 6 7 1 5 4 8);
}
/// Stock 0x02049aec. Valid only with the supply on.
fn no_paper() -> bool {
    read(A) & PA7 != 0
}

/// Why a reading of the head's temperature was not taken.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Refusal {
    /// The conversion did not end.
    NoResult,
    /// A value no thermistor gives (only 51 to 999 are believed).
    Value(u16),
}

/// ADC channel 1; lower is hotter. A refused reading is taken again, up to five times within 20 ms (the strobe is low between
/// two lines, so nothing heats meanwhile); `None` when none of them is good. No value is ever taken from an earlier line.
fn thermistor(report: &mut Report) -> Option<u16> {
    let from = ticks();
    for _ in 0..5 {
        match reading() {
            Ok(value) => return Some(value),
            Err(why) => {
                report.refusals += 1;
                report.refusal = Some(why);
            }
        }
        watchdog::feed();
        if ticks().wrapping_sub(from) >= 655 {
            break;
        }
        // 4 ms apart: a disturbance has time to pass
        let tried = ticks();
        while ticks().wrapping_sub(tried) < 131 {}
    }
    None
}
fn reading() -> Result<u16, Refusal> {
    let value = adc::read(1).ok_or(Refusal::NoResult)?;
    if (51..1000).contains(&value) { Ok(value) } else { Err(Refusal::Value(value)) }
}
/// Stock 0x02049a74: 0 the coolest; 8 is too hot to print.
fn band(adc: u16) -> usize {
    [404, 449, 499, 549, 599, 649, 699, 749].iter().position(|&limit| adc <= limit).map_or(0, |i| 8 - i)
}
/// Stock 0x0204abe8..0x0204acc4, by band, for a full battery and density 0.
const BASE_PULSE: [u32; 8] = [96, 84, 84, 72, 48, 36, 0, 0];

// The stock density, 1 (low) to 3 (high), 0 for this library's own heating, and whether the page is in dots.
#[cfg(feature = "print-modes")]
static DENSITY: AtomicU8 = AtomicU8::new(0);
#[cfg(feature = "print-modes")]
static DOTS_MODE: AtomicBool = AtomicBool::new(false);
/// Stock 0x0204b054, the print of its dots mode: by band, before the 18 units, the battery and the density.
#[cfg(feature = "print-modes")]
const DOTS_PULSE: [u32; 8] = [60, 54, 48, 42, 36, 30, 24, 24];

/// How the next jobs heat: the stock firmware's density (1 low, 2 normal, 3 high; 0 as without this feature) and its dots mode, for a
/// page dithered to black and white.
#[cfg(feature = "print-modes")]
pub fn set_style(density: u8, dots: bool) {
    DENSITY.store(density.min(3), Relaxed);
    DOTS_MODE.store(dots, Relaxed);
}
/// The heating of a band: units before the dots' share, and whether that is the dots mode's.
fn heating(band: usize) -> Option<(u32, bool)> {
    let grey = *BASE_PULSE.get(band)?;
    #[cfg(feature = "print-modes")]
    {
        let density = DENSITY.load(Relaxed) as u32;
        return Some(match DOTS_MODE.load(Relaxed) {
            false => (grey + 27 * density, false),
            true => (DOTS_PULSE[band] + 18 + 30 * density, true),
        });
    }
    #[cfg(not(feature = "print-modes"))]
    Some((grey, false))
}

/// Bit 0 PD0, 1 PE10, 2 PA3, 3 PE11.
const HALF_STEPS: [u8; 8] = [0x5, 0x4, 0x6, 0x2, 0xa, 0x8, 0x9, 0x1];
// where the feed and the print routines are in the cycle, as two bytes of the stock firmware
static FEED_HALF: AtomicU8 = AtomicU8::new(0);
static PRINT_HALF: AtomicU8 = AtomicU8::new(0);

#[unsafe(no_mangle)]
#[inline(never)]
fn motor_half_step(pattern: u8) {
    assign(D, PD0, pattern & 1 != 0);
    assign(E, PE10, pattern & 2 != 0);
    assign(A, PA3, pattern & 4 != 0);
    assign(E, PE11, pattern & 8 != 0);
}
#[unsafe(no_mangle)]
#[inline(never)]
fn motor_all_off() {
    clear(D, PD0);
    clear(E, PE10);
    clear(A, PA3);
    clear(E, PE11);
}
/// Stock 0x0204a75c: one line of a feed.
fn feed_line() {
    let half = FEED_HALF.load(Relaxed);
    for i in 0..4 {
        motor_half_step(HALF_STEPS[(4 * half + i) as usize & 7]);
        delay500(50);
    }
    FEED_HALF.store(half ^ 1, Relaxed);
}
/// Stock 0x0204a4e8: a half-step at passes 0 and 16 of each half-line.
fn print_step(pass: u32, half_line: u32) {
    if pass & 15 != 0 {
        return;
    }
    let (half, step) = (PRINT_HALF.load(Relaxed), 2 * half_line + pass / 16);
    motor_half_step(HALF_STEPS[(4 * half as u32 + step) as usize & 7]);
    delay500(20);
    if step == 3 {
        PRINT_HALF.store(half ^ 1, Relaxed);
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Outcome {
    Done,
    /// Not started: [`check`]'s bits.
    Pins(u32),
    /// Not started, or stopped.
    NoPaper,
    /// Not started, or stopped.
    TooHot,
    /// The head's temperature could not be read.
    Thermistor,
    /// Stopped after 18 s: 19.5 with the feature `print-modes`, 24 with `long-page`. Not [`job_rows`].
    TooLong,
    /// The supply went off, or PA9 was no longer an output.
    Strobe,
    /// The program's hook said to stop: the paper was still fed out.
    #[cfg(feature = "print-hook")]
    Stopped,
}

/// What a program gives [`job_with`]: called after each line with the lines done and whether there is time to draw. It returns false
/// to stop the job. The head is cold then (strobe low) and stays so until it returns.
///
/// - Interrupts stay off and [`crate::service`] must not be called: it serves USB and starts the speaker. The keys are read for it
///   (their events are in [`crate::Keys`]'s queue).
/// - About a millisecond at most: the job has 18 s for all of it (19.5 with `print-modes`), and the second argument
///   is false when it is heading past one second less.
#[cfg(feature = "print-hook")]
pub type Hook<'a> = &'a mut dyn FnMut(u32, bool) -> bool;
#[cfg(not(feature = "print-hook"))]
pub type Hook<'a> = core::marker::PhantomData<&'a ()>;
/// A job this far along that would take longer than this leaves the hook no time to draw: a second under the limit.
#[cfg(feature = "print-hook")]
const DRAWING_TICKS: u64 = MAX_TICKS as u64 - 32768;

/// What makes the lines of [`job_rows`]: called once for each, in order from 0, just before it is
/// printed, with the [`DOTS`] bytes to fill (0 black to 255 white; they hold the line before).
///
/// - The head is cold then (strobe low) and stays so until it returns, however long it takes; the paper
///   waits. A few milliseconds at most, or the lines show it. After 0.4 s the watchdog restarts the
///   camera, which switches the head's supply off.
/// - Interrupts stay off and [`crate::service`] must not be called: it serves USB and starts the
///   speaker.
#[cfg(feature = "print-rows")]
pub type Rows<'a> = &'a mut dyn FnMut(u32, &mut [u8; DOTS]);
#[cfg(feature = "print-rows")]
type Maker<'a> = Option<Rows<'a>>;
#[cfg(not(feature = "print-rows"))]
type Maker<'a> = core::marker::PhantomData<&'a ()>;
/// The same with the number of lines.
#[cfg(feature = "print-rows")]
pub(crate) type Given<'a> = Option<(u32, Rows<'a>)>;
#[cfg(not(feature = "print-rows"))]
pub(crate) type Given<'a> = Maker<'a>;

/// Has the program make a line, the head cold.
#[cfg(feature = "print-rows")]
fn make_row(make: &mut Rows, line: usize, row: &mut [u8; DOTS], report: &mut Report) {
    clear(A, PA9); // it is low already: whatever the program does now, nothing heats
    watchdog::feed();
    let from = ticks();
    make(line as u32, row);
    let us = (ticks().wrapping_sub(from) as u64 * 1_000_000 / 32768) as u32;
    report.row_us = report.row_us.max(us);
    watchdog::feed();
}

/// What a job did, whether it went to its end or not.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Report {
    /// Lines printed.
    pub lines: u32,
    /// Lines the paper moved without printing.
    pub fed: u32,
    /// How long the head's supply was on.
    pub supply_ms: u32,
    /// Heating pulses, and the longest one in units of 1.67 us (120 at most; 201 with the feature `print-modes`).
    pub pulses: u32,
    pub longest_pulse: u32,
    /// The head's thermistor at the start and at its lowest during the print: raw ADC values, lower is hotter. 0 if not read.
    pub thermistor_start: u16,
    pub thermistor_lowest: u16,
    /// Readings of it that were refused and taken again, and why the last of them was.
    pub refusals: u32,
    pub refusal: Option<Refusal>,
    /// The same after the last line printed.
    #[cfg(feature = "print-rows")]
    pub thermistor_last: u16,
    /// Dots heated, each counted once a pulse.
    #[cfg(feature = "print-rows")]
    pub heated: u32,
    /// The longest a line took to be made by the program, in microseconds.
    #[cfg(feature = "print-rows")]
    pub row_us: u32,
    /// The longest the hook took, in microseconds.
    #[cfg(feature = "print-hook")]
    pub hook_us: u32,
}

/// Stock 0x0204ab68. With a maker the buffer is not looked at.
fn print_lines(buffer: &[u8], lines: usize, _make: &mut Maker, late: &impl Fn() -> bool, report: &mut Report, hook: &mut Option<Hook>) -> Result<(), Outcome> {
    #[cfg(feature = "print-rows")]
    let mut row = [255; DOTS];
    #[cfg(feature = "print-hook")]
    let from = ticks();
    #[cfg(not(feature = "print-hook"))]
    let _ = hook;
    let start = thermistor(report).ok_or(Outcome::Thermistor)?;
    let (mut base, binary) = heating(band(start)).ok_or(Outcome::TooHot)?;
    report.thermistor_lowest = start;
    for line in 0..lines {
        // a line by itself is a buffer of one
        #[cfg(feature = "print-rows")]
        let (buffer, width, at) = match _make {
            Some(make) => {
                make_row(make, line, &mut row, report);
                (&row[..], 1, 0)
            }
            None => (buffer, lines, line),
        };
        #[cfg(not(feature = "print-rows"))]
        let (width, at) = (lines, line);
        for half in 0..2 {
            if late() {
                return Err(Outcome::TooLong);
            }
            for pass in 0..PASSES {
                print_step(pass, half);
                let dots = head_shift_pass(buffer, width, at, if binary { 128 } else { 8 * pass }, half as usize);
                head_latch();
                let units = (if binary { base } else { (dots >> 3) + base }).min(MAX_PULSE);
                if !strobe_pulse(units) {
                    return Err(Outcome::Strobe);
                }
                report.pulses += 1;
                #[cfg(feature = "print-rows")]
                {
                    report.heated += dots;
                }
                report.longest_pulse = report.longest_pulse.max(units);
            }
            watchdog::feed();
            if no_paper() {
                return Err(Outcome::NoPaper);
            }
        }
        report.lines += 1;
        // not stock, which reads it once a print
        let now = thermistor(report).ok_or(Outcome::Thermistor)?;
        report.thermistor_lowest = report.thermistor_lowest.min(now);
        #[cfg(feature = "print-rows")]
        {
            report.thermistor_last = now;
        }
        if band(now) == 8 {
            return Err(Outcome::TooHot);
        }
        // Not stock, whose longest page is a photo: as the head warms up, a longer one is heated less, never more (Julien Dorra's way, in
        // Pocket Dimensional 1000).
        if cfg!(any(feature = "long-page", feature = "print-rows")) && lines > PHOTO_LINES && let Some((cooler, _)) = heating(band(now)) {
            base = base.min(cooler);
        }
        #[cfg(feature = "print-hook")]
        if let Some(hook) = hook.as_mut() {
            let done = line as u32 + 1;
            // the pace so far, carried to the last line: the first lines are too few to tell
            let may_draw = done < 16 || (ticks().wrapping_sub(from) as u64 * lines as u64) < DRAWING_TICKS * done as u64;
            let t0 = ticks();
            jt5295::keys::poll();
            let go_on = hook(done, may_draw);
            report.hook_us = report.hook_us.max((ticks().wrapping_sub(t0) as u64 * 1_000_000 / 32768) as u32);
            watchdog::feed();
            if !go_on && done < lines as u32 {
                return Err(Outcome::Stopped);
            }
        }
    }
    Ok(())
}

/// The stock job from its first wait to the end of the feed, with the supply on.
fn with_supply(page: Option<(&[u8], usize)>, mut make: Maker, feed: u32, report: &mut Report, mut hook: Option<Hook>) -> Result<(), Outcome> {
    let start = ticks();
    // lines made one by one are limited in number, not in time
    #[cfg(feature = "print-rows")]
    let timed = make.is_none();
    #[cfg(feature = "print-rows")]
    let late = || timed && ticks().wrapping_sub(start) >= MAX_TICKS;
    #[cfg(not(feature = "print-rows"))]
    let late = || ticks().wrapping_sub(start) >= MAX_TICKS;
    delay20(50);
    if page.is_some() {
        head_pins_setup();
    }
    delay20(500);
    if no_paper() {
        return Err(Outcome::NoPaper);
    }
    report.thermistor_start = thermistor(report).ok_or(Outcome::Thermistor)?;
    if band(report.thermistor_start) == 8 {
        return Err(Outcome::TooHot);
    }
    motor_all_off();
    delay500(20);
    #[allow(unused_mut)]
    let mut printed = Ok(());
    if let Some((buffer, lines)) = page {
        printed = print_lines(buffer, lines, &mut make, &late, report, &mut hook);
    }
    // a job the program stopped still feeds the paper out
    #[cfg(feature = "print-hook")]
    if printed != Err(Outcome::Stopped) {
        printed?;
    }
    #[cfg(not(feature = "print-hook"))]
    printed?;
    for _ in 0..feed.min(MAX_FEED) {
        if late() {
            return Err(Outcome::TooLong);
        }
        feed_line();
        delay500(120);
        report.fed += 1;
        watchdog::feed();
        if no_paper() {
            return Err(Outcome::NoPaper);
        }
    }
    printed
}

/// Prints a buffer if there is one, then feeds `feed` lines: the stock job 0x0204ae8c. The buffer has a row of bytes for each of the
/// [`DOTS`] dots, as long as there are lines (at most [`MAX_LINES`]); 0 is black, 255 white.
///
/// The caller has stopped the sensor input, the screen's DMA and the speaker, and let the UART finish. Blocks: 20 ms a line, 13 ms fed.
pub fn job(buffer: Option<&[u8]>, feed: u32) -> (Outcome, Report) {
    pst_job(buffer, Given::default(), feed, None)
}
/// [`job`] with a [`Hook`] between the lines.
#[cfg(feature = "print-hook")]
pub fn job_with(buffer: Option<&[u8]>, feed: u32, hook: Hook) -> (Outcome, Report) {
    pst_job(buffer, Given::default(), feed, Some(hook))
}
/// [`job`] for `lines` lines that the program makes one by one, at most [`MAX_ROWS`]: a page needs no
/// buffer, and may be much longer. Every limit of a job holds but the one on its whole time, whose
/// place the number of lines takes. Longer than a photo, it is heated less as the head warms up.
#[cfg(feature = "print-rows")]
pub fn job_rows(lines: u32, make: Rows, feed: u32) -> (Outcome, Report) {
    pst_job(None, Some((lines, make)), feed, None)
}
#[unsafe(no_mangle)]
#[inline(never)]
fn pst_job(buffer: Option<&[u8]>, make: Given, feed: u32, hook: Option<Hook>) -> (Outcome, Report) {
    let mut report = Report::default();
    let page = buffer.map(|b| (b, b.len() / DOTS)).filter(|&(_, lines)| lines > 0);
    if let Some((b, lines)) = page {
        assert!(b.len() == DOTS * lines && lines <= MAX_LINES);
    }
    #[cfg(feature = "print-rows")]
    let (page, make) = match make {
        Some((lines, make)) => {
            assert!(lines <= MAX_ROWS);
            ((lines > 0).then_some((&[][..], lines as usize)), Some(make))
        }
        None => (page, None),
    };
    let bad = check();
    if bad != 0 {
        return (Outcome::Pins(bad), report);
    }
    let entry = Entry::read();
    thermistor_pin_setup();
    paper_pin_setup();
    if page.is_some() {
        i2c_off();
    }
    watchdog::manual(4); // about half a second: a program that hangs does not leave the supply on
    let on = ticks();
    set(B, PB6); // 0x0204aef4
    let result = with_supply(page, make, feed, &mut report, hook);
    clear(A, PA9);
    motor_all_off(); // 0x0204afe8
    clear(B, PB6); // 0x0204a4d0
    report.supply_ms = ticks().wrapping_sub(on) * 125 / 4096;
    watchdog::start();
    if page.is_some() {
        i2c_route_restore(&entry);
        head_pins_restore(&entry);
        i2c_controller_restore(&entry);
    }
    paper_pin_restore(&entry);
    thermistor_pin_restore(&entry);
    (result.err().unwrap_or(Outcome::Done), report)
}

/// How much of a buffer is heated, in percent of what a black one would take.
pub fn heat_percent(buffer: &[u8]) -> u32 {
    // pass p heats the bytes up to 8 p
    let heated: u32 = buffer.iter().map(|&v| PASSES.saturating_sub((v as u32).div_ceil(8))).sum();
    (heated as u64 * 100 / (buffer.len() as u64 * PASSES as u64).max(1)) as u32
}
