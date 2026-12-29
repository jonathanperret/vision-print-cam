//! The battery: its voltage, a level from it, and whether external power is there. As the stock firmware measures it (0x020026ec): channel 9
//! against the reference on channel 11, means of 16 pairs, and a calibration word that the camera's boot code leaves in the on-chip RAM.
//!
//! Written after `battery.c` of matu6968's [appotech-sdk](https://github.com/matu6968/appotech-sdk), and this camera's firmware: MIT licence, ../../LICENSE-appotech-sdk.
use crate::{adc, global::Global, pmic, service, spr, time};

const CALIBRATION: *const u32 = 0x1fec as _;
/// SPR 0x8868: the internal reference is on. Without it channel 11 reads about 620 in place of 246.
const REFERENCE: u32 = 0x8000;
/// Ticks between two pairs of readings: 50 ms.
const PERIOD: u32 = 1638;
const PAIRS: u32 = 16;

/// The levels' lower ends in millivolts (stock table 0x0206973c), and their play.
const LEVELS: [u32; 5] = [3600, 3662, 3740, 3852, 3984];
const PLAY: u32 = 30;
/// The highest level.
pub const FULL: u8 = LEVELS.len() as u8;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Battery {
    pub millivolts: u32,
    /// 0 (nearly empty) to [`FULL`].
    pub level: u8,
    /// A charger or a computer powers the camera.
    pub external: bool,
}

struct State {
    on: bool,
    calibration: u32,
    /// The reference's bit as it was.
    reference: u32,
    next: u32,
    pairs: u32,
    battery: u32,
    against: u32,
    /// Millivolts and level.
    last: Option<(u32, u8)>,
}
static STATE: Global<State> =
    Global::new(State { on: false, calibration: 0, reference: 0, next: 0, pairs: 0, battery: 0, against: 0, last: None });

/// Starts measuring; the first value takes 0.8 s. False if the calibration is not there, or the PMIC does not answer.
pub fn start() -> bool {
    if STATE.with(|s| s.on) {
        return true;
    }
    let calibration = unsafe { CALIBRATION.read_volatile() };
    // 0x0202b130: the divider in front of channel 9
    if !(400..=1600).contains(&calibration) || pmic::update(0x54, 0x20, 0x20).is_none() {
        return false;
    }
    STATE.with(|s| {
        s.reference = spr::read(0x8868) & REFERENCE;
        spr::set(0x8868, REFERENCE);
        (s.on, s.calibration, s.pairs, s.battery, s.against, s.last) = (true, calibration, 0, 0, 0, None);
        s.next = time::ticks().wrapping_add(time::ms(33));
    });
    service::on_poll(poll);
    service::on_stop(stop);
    true
}
fn stop() {
    STATE.with(|s| {
        if core::mem::replace(&mut s.on, false) {
            spr::update(0x8868, REFERENCE, s.reference);
        }
        s.last = None;
    })
}

fn poll() {
    let now = time::ticks();
    if !STATE.with(|s| s.on && now.wrapping_sub(s.next) as i32 >= 0) {
        return;
    }
    let pair = adc::read(9).zip(adc::read(11));
    STATE.with(|s| {
        s.next = now.wrapping_add(PERIOD);
        let Some((battery, against)) = pair else {
            (s.pairs, s.battery, s.against, s.last) = (0, 0, 0, None);
            return;
        };
        s.battery += battery as u32;
        s.against += against as u32;
        s.pairs += 1;
        if s.pairs == PAIRS {
            let volts = millivolts(s.battery / PAIRS, s.against / PAIRS, s.calibration);
            s.last = volts.map(|mv| (mv, level(mv, s.last.map(|l| l.1))));
            (s.pairs, s.battery, s.against) = (0, 0, 0);
        }
    })
}

/// Stock 0x02032cb0 and the 20 added after it. `None`: no battery reads so.
fn millivolts(battery: u32, against: u32, calibration: u32) -> Option<u32> {
    if against == 0 || against >= 1023 || battery >= 1023 {
        return None;
    }
    let mv = 2 * (battery * calibration / against) + 20;
    (2500..=5000).contains(&mv).then_some(mv)
}
/// The level changes once the voltage is [`PLAY`] past the limit that separates it from the last one.
pub fn level(mv: u32, last: Option<u8>) -> u8 {
    let plain = LEVELS.iter().filter(|&&l| mv > l).count() as u8;
    match last {
        Some(old) if plain < old && mv + PLAY >= LEVELS[old as usize - 1] => old,
        Some(old) if plain > old && mv <= LEVELS[old as usize] + PLAY => old,
        _ => plain,
    }
}

/// The last measurement; `None` before the first one and if measuring failed.
pub fn read() -> Option<Battery> {
    STATE.with(|s| s.last).map(|(millivolts, level)| Battery { millivolts, level, external: external_power() })
}
/// Stock 0x0202aef4.
pub fn external_power() -> bool {
    spr::read(0x88e0) & 1 << 21 != 0
}
