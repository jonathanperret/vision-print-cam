//! The battery: its voltage, a level from it, and whether external power is there. The SDK's `battery.c` measures (ADC channels 9
//! against 11, as this camera's firmware does); the levels are this camera's own table. Feature `battery`; the program's Makefile
//! needs `battery.c`. Emulator only so far.
//!
//! [`crate::service`] keeps measuring once [`start`] has been called; the first value takes about a second.
use core::sync::atomic::{AtomicU8, Ordering::Relaxed};

#[repr(C)]
#[derive(Default)]
struct Info {
    millivolts: u32,
    updates: u32,
    timeouts: u32,
    invalid_samples: u32,
    last_ticks: u32,
    pm_control: u32,
    adc_battery: u16,
    adc_reference: u16,
    calibration: u16,
    initialized: u8,
    valid: u8,
    level: u8,
    external_power: u8,
}

unsafe extern "C" {
    fn apx_battery_init() -> i32;
    fn apx_battery_poll();
    fn apx_battery_get_info(info: *mut Info);
    fn apx_battery_defer_conversion();
}

/// The levels' lower ends in millivolts: the stock firmware's table (flash, `3600 3662 3740 3852 3984`), with its 30 mV of play.
const LEVELS: [u32; 5] = [3600, 3662, 3740, 3852, 3984];
const PLAY: u32 = 30;
/// The highest level.
pub const FULL: u8 = LEVELS.len() as u8;
static LEVEL: AtomicU8 = AtomicU8::new(u8::MAX);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Battery {
    pub millivolts: u32,
    /// 0 (nearly empty) to [`FULL`].
    pub level: u8,
    /// A charger or a computer powers the camera.
    pub external: bool,
}

/// Starts measuring. False if the calibration that the camera's boot code leaves in memory is not there.
pub fn start() -> bool {
    unsafe { apx_battery_init() == 0 }
}

/// The last measurement; `None` before the first one and if measuring failed.
pub fn read() -> Option<Battery> {
    let mut i = Info::default();
    unsafe { apx_battery_get_info(&mut i) };
    if i.valid == 0 {
        return None;
    }
    let mv = i.millivolts;
    let plain = LEVELS.iter().filter(|&&l| mv > l).count() as u8;
    let old = LEVEL.load(Relaxed);
    let level = if old > FULL
        || (plain < old && mv + PLAY < LEVELS[old as usize - 1])
        || (plain > old && mv > LEVELS[old as usize] + PLAY)
    {
        plain
    } else {
        old
    };
    LEVEL.store(level, Relaxed);
    Some(Battery { millivolts: mv, level, external: i.external_power != 0 })
}

pub(crate) fn poll() {
    unsafe { apx_battery_poll() };
}
/// Before a print: no conversion may be left under way, the print job's own would wait for it in vain.
#[cfg(feature = "printer")]
pub(crate) fn defer() {
    unsafe { apx_battery_defer_conversion() };
}
