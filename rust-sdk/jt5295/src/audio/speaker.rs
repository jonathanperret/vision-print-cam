//! The speaker: 16-bit mono sound that the DMA reads from RAM, at 8, 16 or 32 kHz.
//!
//! The DMA plays one block and holds one more, to which it goes on without a gap (measured on the camera): the count of samples to play,
//! 0x9158, adds up what it is given. So: [`play`] a block, [`queue`] the next one whenever the speaker is [`ready`]. Samples of a block may
//! still be changed (and written back from the cache) before their turn comes: [`left`] says where the DMA is.
//!
//! Ported from `audio.c` of matu6968's [appotech-sdk](https://github.com/matu6968/appotech-sdk): MIT licence, ../../../LICENSE-appotech-sdk.
use super::{NoAnswer, codec_read, codec_write};
use crate::{
    cache,
    global::Global,
    service, spr,
    time::{Deadline, HZ, ms},
};

/// Samples by which the DMA's count may be off when it goes from one block to the next.
const SLACK: u32 = 8;
/// Samples played after which a start has surely taken effect.
const STARTED: u32 = 32;
const MOST: usize = 32_768;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Error {
    /// Not 8000, 16000 or 32000.
    Rate,
    /// Not in RAM, not on a multiple of 32 bytes, or not of 16 to 32768 samples, a multiple of 16.
    Block,
    /// Something plays already; or, for [`queue`], a block is waiting.
    Busy,
    /// Nothing plays: the last block came to its end, and the next one starts with [`play`].
    Dry,
    NoAnswer,
}
impl From<NoAnswer> for Error {
    fn from(_: NoAnswer) -> Error {
        Error::NoAnswer
    }
}

#[derive(Clone, Copy)]
enum Phase {
    Idle,
    Playing { limit: Deadline },
    /// The DMA is done, the codec has the last 16 samples.
    Ending { until: Deadline },
}
#[derive(Clone, Copy)]
struct State {
    phase: Phase,
    volume: u32,
    rate: u32,
    /// Samples given to the DMA since `play`, and those of the block that waits, 0 if none does.
    given: u32,
    waiting: u32,
}
static STATE: Global<State> = Global::new(State { phase: Phase::Idle, volume: 70, rate: 16_000, given: 0, waiting: 0 });

/// The level (stock 0x0202bcb8), and the amplifier on, or off for 0.
fn level(value: u32) -> Result<(), NoAnswer> {
    let done = codec_write(2, 16).and_then(|_| codec_write(3, value)).and_then(|_| codec_write(4, 7)).and_then(|_| codec_write(2, 16));
    spr::update(0x8874, 0xff, if value != 0 && done.is_ok() { 0xbb } else { 0 });
    done
}
fn volume_level() -> u32 {
    STATE.get().volume * 0x7fff / 100
}
/// The DMA stopped, with nothing to play.
pub(super) fn halt() {
    spr::write(0x914c, 7);
    spr::write(0x9148, 0);
    spr::write(0x9144, 0);
    spr::write(0x9158, 0);
}
fn check(pcm: *const [i16]) -> Result<(u32, u32), Error> {
    let (address, samples) = (pcm.cast::<i16>() as u32, pcm.len());
    let in_ram = address >= cache::RAM && address < cache::RAM_END && 2 * samples <= (cache::RAM_END - address) as usize;
    if in_ram && address % 32 == 0 && samples % 16 == 0 && (16..=MOST).contains(&samples) { Ok((address, samples as u32)) } else { Err(Error::Block) }
}
fn give(address: u32, samples: u32) {
    cache::clean(address, 2 * samples as usize);
    spr::write(0x9148, address);
    spr::write(0x9144, samples / 2 - 1);
    spr::write(0x9158, samples);
}
/// When `samples` must have been played, with half a second to spare.
fn limit(samples: u32, rate: u32) -> Deadline {
    Deadline::after_ticks((samples * (HZ / 32)).div_ceil(rate / 32) + ms(500))
}

/// Starts playing `pcm`. (Stock 0x02032e60.) When it ends with nothing [queued](queue), the amplifier goes off. Called right after a block ran
/// out, it goes on without switching the amplifier.
///
/// # Safety
/// The samples must stay in place until they have been played, or [`stop`].
pub unsafe fn play(pcm: *const [i16], rate: u32) -> Result<(), Error> {
    let (address, samples) = check(pcm)?;
    // The stock table (0x0206b2d0): 48000, 44100, 32000, -, 24000, 22050, 16000, -, 12000, 11025, 8000. The three used here were measured at 144 MHz.
    let code = match rate {
        8_000 => 10,
        16_000 => 6,
        32_000 => 2,
        _ => return Err(Error::Rate),
    };
    if playing() {
        return Err(Error::Busy);
    }
    super::start()?;
    service::on_poll(poll);
    let control = codec_read(0)?;
    codec_write(0, control & !0xf0 | code << 4 | 1)?;
    if let Err(e) = level(volume_level()) {
        stop();
        return Err(e.into());
    }
    spr::clear(0x8870, 0x100);
    spr::write(0x9140, 0x202c);
    spr::write(0x914c, 7);
    give(address, samples);
    spr::write(0x914c, 8);
    STATE.with(|s| *s = State { phase: Phase::Playing { limit: limit(samples, rate) }, rate, given: samples, waiting: 0, ..*s });
    Ok(())
}

/// Gives the speaker the block to play after the current one, at the same rate, without a gap. [`Error::Busy`]: one is waiting already.
/// [`Error::Dry`]: too late.
///
/// # Safety
/// As [`play`].
pub unsafe fn queue(pcm: *const [i16]) -> Result<(), Error> {
    let (address, samples) = check(pcm)?;
    if !playing() {
        return Err(Error::Dry);
    }
    if !ready() {
        return Err(Error::Busy);
    }
    // a block given in the last few samples might come too late to be joined
    let left = spr::read(0x9158);
    if left <= SLACK {
        return Err(Error::Dry);
    }
    give(address, samples);
    STATE.with(|s| {
        s.phase = Phase::Playing { limit: limit(left + samples, s.rate) };
        s.given = s.given.wrapping_add(samples);
        s.waiting = samples;
    });
    Ok(())
}

/// Whether [`queue`] would take a block now. The block before the one that plays is then free to be filled again.
/// Not before the DAC is seen to be at work: a block queued right after the start gives the first one its length, and a first block shorter
/// than it then runs past its end (heard on the camera as a burst of noise, 2026-12-24, with the C driver).
pub fn ready() -> bool {
    playing()
        && STATE.with(|s| {
            // the waiting block has started when less than itself is left
            if s.waiting != 0 && spr::read(0x9158) + SLACK <= s.waiting {
                s.waiting = 0;
            }
            s.waiting == 0 && s.given.wrapping_sub(spr::read(0x9158)) >= STARTED
        })
}
/// Whether the DMA has something to play.
pub fn playing() -> bool {
    poll();
    matches!(STATE.get().phase, Phase::Playing { .. })
}
/// Whether something is heard: 16 samples longer than [`playing`].
pub fn busy() -> bool {
    poll();
    !matches!(STATE.get().phase, Phase::Idle)
}
/// Samples the DMA has still to play, of all it was given.
pub fn left() -> u32 {
    if playing() { spr::read(0x9158) } else { 0 }
}
/// Samples played since [`play`], over all blocks. Keeps its value at the end, until the next `play`.
pub fn played() -> u32 {
    let left = left();
    STATE.get().given.wrapping_sub(left)
}

/// 0 (silent) to 100, from now on. It is 70 at the start.
pub fn set_volume(percent: u32) {
    STATE.with(|s| s.volume = percent.min(100));
    if busy() {
        let _ = level(volume_level());
    }
}

/// Silence at once. (Stock 0x02032f0c: the level first, then the DMA.)
pub fn stop() {
    if !matches!(STATE.get().phase, Phase::Idle) {
        let _ = level(0);
        halt();
        STATE.with(|s| (s.phase, s.waiting) = (Phase::Idle, 0));
    }
}

/// What plays goes on without this program.
pub(super) fn forget() {
    STATE.with(|s| (s.phase, s.waiting) = (Phase::Idle, 0));
}
/// What another program left playing, at 16 kHz.
pub(super) fn take_over() {
    let left = spr::read(0x9158);
    service::on_poll(poll);
    STATE.with(|s| (s.phase, s.rate, s.given, s.waiting) = (Phase::Playing { limit: limit(left.min(MOST as u32), 16_000) }, 16_000, left, 0));
}

fn poll() {
    let State { phase, rate, .. } = STATE.get();
    match phase {
        // event 2: all played
        Phase::Playing { .. } if spr::read(0x9150) & 4 != 0 => {
            let until = Deadline::after_ticks((16 * HZ).div_ceil(rate));
            STATE.with(|s| (s.phase, s.waiting) = (Phase::Ending { until }, 0));
        }
        Phase::Playing { limit } if limit.passed() => {
            crate::println!("speaker: the DMA stands still, {} samples left", spr::read(0x9158));
            stop();
        }
        Phase::Ending { until } if until.passed() => stop(),
        _ => {}
    }
}
