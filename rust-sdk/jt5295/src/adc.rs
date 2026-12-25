//! The analogue inputs: ten bits, one converter for all channels. 1 is the print head's thermistor, 3 the key ladder, 9 the battery, 11 an
//! internal reference.
//!
//! A reading waits for its conversion, as the stock firmware's does (0x02032c74), so nothing of it is left under way between two drivers.
use crate::{global::Global, service, spr::{self, fixed}, time};

/// Channel, on (bit 4), busy (bit 6), start (bit 7: a conversion starts when it goes up).
pub const CONTROL: u32 = 0x9170;
/// Write-only.
const DIVIDER: u32 = 0x9174;
pub const RESULT: u32 = 0x9178;
const GATES: u32 = 0x8840;
const GATE: u32 = 1 << 29;

struct State {
    /// The control register and the clock gate as they were, if the converter is on.
    saved: Option<(u32, u32)>,
    held: Option<u32>,
}
static STATE: Global<State> = Global::new(State { saved: None, held: None });

fn start() {
    STATE.with(|s| {
        if s.saved.is_none() {
            s.saved = Some((spr::read(CONTROL), spr::read(GATES) & GATE));
            spr::clear(GATES, GATE); // 0x02027730
            service::on_stop(stop);
        }
    })
}
fn stop() {
    STATE.with(|s| {
        if let Some((control, gate)) = s.saved.take() {
            spr::write(CONTROL, control & !0xc0);
            spr::update(GATES, GATE, gate);
        }
        s.held = None;
    })
}

fn convert(channel: u32) {
    fixed::write::<CONTROL>(0x10 | channel); // 0x0202c11c
    fixed::write::<DIVIDER>(71); // 144 MHz / 2 / 72 = 1 MHz, 0x0202c184
    // some microseconds for the input to settle; the stock firmware leaves it the time of a few calls
    for _ in 0..200 {
        spr::read(CONTROL);
    }
    fixed::set::<CONTROL>(0x80); // 0x0202c1b4
}

/// One conversion, with nothing kept: for the end of a program too, when the drivers have been stopped.
pub(crate) fn once(channel: u32) -> Option<u16> {
    fixed::clear::<GATES>(GATE);
    convert(channel);
    // the stock firmware first looks at the busy bit some instructions after the start
    for _ in 0..4 {
        spr::read(CONTROL);
    }
    let done = time::wait_while(164, || spr::read(CONTROL) & 0x40 != 0);
    let value = spr::read(RESULT) & 1023;
    done.then_some(value as u16)
}

/// One conversion, 0 to 1023. `None` if it does not end within 5 ms.
pub fn read(channel: u32) -> Option<u16> {
    start();
    let value = once(channel);
    if let Some(channel) = STATE.with(|s| s.held) {
        convert(channel);
    }
    value
}

/// For a program that reads one channel all the time with its own few instructions: selects it and starts a conversion. The program then
/// waits for the busy bit of [`CONTROL`] to go, takes [`RESULT`], and starts the next (bit 7 down, then up). [`read`] still works meanwhile
/// and comes back to this channel. The keys' driver rests until [`release`].
pub fn hold(channel: u32) {
    start();
    STATE.with(|s| s.held = Some(channel));
    convert(channel);
}
pub fn release() {
    STATE.with(|s| s.held = None);
}
pub fn held() -> bool {
    STATE.with(|s| s.held.is_some())
}
