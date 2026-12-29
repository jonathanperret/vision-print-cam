//! Sound: the [`speaker`] and the [`microphone`], and what they share: a clock, the analog supplies, the codec's registers behind 0x915c.
//! Both start it by themselves.
//!
//! Ported from `audio.c` of matu6968's [appotech-sdk](https://github.com/matu6968/appotech-sdk): MIT licence, ../../../LICENSE-appotech-sdk.
use crate::{cache, global::Global, service, spr, time};

pub mod microphone;
pub mod speaker;

/// The codec did not take a register within 10 ms.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct NoAnswer;

/// The filter's coefficients, codec register 15 (stock table 0x0206a32c).
const FILTER: [u16; 27] = [
    0x0034, 0x7f98, 0xc067, 0x0068, 0x7f2d, 0xc0cf, 0x00ce, 0x7e54, 0xc19c, 0x0196, 0x7c94, 0xc32d, 0x031a, 0x78d7, 0xc634, 0x0603, 0x704f, 0xcc06, 0x0a00,
    0x5eda, 0xd3ff, 0x11f1, 0x3287, 0xe3e2, 0x19a8, 0xe37a, 0xf350,
];

/// Clock gates (0 lets the clock through), clock selection and divider, analog supplies and amplifier, with the bits that are the sound's.
/// 886c bit 10 is the screen's reset: the stock firmware sets it here too, but it is not ours to put back.
const SHARED: [(u32, u32); 6] =
    [(0x8874, 0x02ff), (0x8870, u32::MAX), (0x886c, 0xc158_320f), (0x884c, 0x0f00_0000), (0x8848, 0x300), (0x8840, CLOCK_GATES)];
const CLOCK_GATES: u32 = 1 << 24 | 1 << 30;

/// The shared registers as they were; `None` while the sound is off.
static BEFORE: Global<Option<[u32; 6]>> = Global::new(None);

fn codec(command: u32) -> Result<(), NoAnswer> {
    spr::write(0x915c, command);
    time::wait_while(time::ms(10), || spr::read(0x915c) >> 31 != 0).then_some(()).ok_or(NoAnswer)
}
/// Stock 0x0202bab0.
fn codec_write(register: u32, value: u32) -> Result<(), NoAnswer> {
    codec(register << 24 | 0x4000_0000 | value)
}
fn codec_read(register: u32) -> Result<u32, NoAnswer> {
    codec(register << 24)?;
    Ok(spr::read(0x9160))
}

/// Clock, supplies and codec, silent. Does nothing if they are on. (Stock 0x0202bfd4.)
pub fn start() -> Result<(), NoAnswer> {
    if BEFORE.get().is_some() {
        return Ok(());
    }
    BEFORE.set(Some(SHARED.map(|(register, _)| spr::read(register))));
    service::on_stop(stop);
    spr::clear(0x4800, 1 << 6 | 1 << 18); // the interrupts of both stay masked
    spr::clear(0x8848, 0x300);
    // 24 MHz from twice the CPU's clock: 12, so b, at 144 MHz
    spr::update(0x884c, 0x0f00_0000, (crate::clock::hz() / 12_000_000 - 1) << 24);
    spr::clear(0x8840, CLOCK_GATES);
    spr::set(0x886c, 0x0158_360f);
    spr::write(0x8870, 0x124);
    spr::set(0x886c, 0x0158_260f);
    spr::set(0x8870, 0x24);
    spr::clear(0x886c, 0xc000_0200);
    spr::set(0x8870, 2);
    spr::clear(0x8870, 0x200);
    spr::set(0x8870, 1);
    // The amplifier (the low byte) stays off until something plays; the stock firmware has it on (0x2bb) while the codec is set up.
    spr::write(0x8874, 0x200);
    spr::write(0x9140, 0x1_0020);
    speaker::halt();
    let done = set_up();
    if done.is_err() {
        stop();
    }
    done
}
fn set_up() -> Result<(), NoAnswer> {
    for (i, &c) in FILTER.iter().enumerate() {
        codec_write(15, 0x80_0000 | (i as u32) << 18 | c as u32)?;
    }
    for (register, value) in [(10, 0xa014), (11, 0x1_9814), (12, 0x1_9833), (13, 0x1_9833), (14, 0x33), (2, 0x80)] {
        codec_write(register, value)?;
    }
    let control = codec_read(0)?;
    codec_write(0, control | 1)?;
    codec_write(3, 0)
}

/// Where the starter leaves the sound that goes on while the program starts: the registers' words from before it, then the samples.
/// Above every program's heap but for its last 36 KB, which a program that has just started has not come to.
pub const LEFT_AT: u32 = 0x023e_0000;
/// Two words of the starter for the program's log ([`crate::rt::timer_at_entry`]), sound or not.
pub const LEFT_TIMER: u32 = LEFT_AT + 24;
pub const LEFT_SAMPLES: u32 = LEFT_AT + 32;

/// For a program about to enter another: what plays, from [`LEFT_SAMPLES`], goes on by itself. False: nothing plays.
pub fn leave_playing() -> bool {
    let (true, Some(before)) = (speaker::playing(), BEFORE.get()) else { return false };
    // SAFETY: that place is for this only.
    unsafe { (LEFT_AT as *mut [u32; 6]).write(before) };
    cache::clean(LEFT_AT, 32);
    speaker::forget();
    BEFORE.set(None);
    true
}
/// In the other program, instead of [`start`]: the sound is this one's from here on, and is switched off when it ends.
pub fn take_over() {
    // SAFETY: written by `leave_playing`.
    BEFORE.set(Some(unsafe { (LEFT_AT as *const [u32; 6]).read() }));
    service::on_stop(stop);
    speaker::take_over();
}

/// Everything off, and the shared registers as they were before [`start`].
pub fn stop() {
    let Some(before) = BEFORE.get() else { return };
    microphone::off();
    speaker::stop();
    let _ = codec_read(0).and_then(|control| codec_write(0, control & !1));
    for ((register, bits), was) in SHARED.into_iter().zip(before) {
        // the amplifier itself stays off
        spr::update(register, bits, if register == 0x8874 { was & !0xff } else { was });
    }
    BEFORE.set(None);
}
