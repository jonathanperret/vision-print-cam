//! A small synthesiser on the speaker: four voices (square, pulse, triangle, saw, noise), each with a pitch slide and a fade,
//! and melodies of notes. Output is 16 kHz mono through the SDK's gapless streaming: two blocks of 64 ms, played in turn, mixed up to
//! 128 ms ahead, so that a program may leave [`crate::service`], which keeps it fed, alone for 64 ms.
//!
//! A sound starts within some milliseconds all the same: at the next `service` after the call, what is mixed but not played yet is mixed
//! again from there, the speaker's DMA reading the samples from RAM as it plays them. For that, the voices are remembered every 8 ms.
use crate::global::Global;
use crate::sys;
use crate::voice::{Change, Voice};
pub use crate::voice::{Note, RATE, Tone, Wave, note};
use core::sync::atomic::{AtomicBool, Ordering::Relaxed};

const BLOCK: usize = 1024;
/// Samples mixed at a time: 8 ms, whole cache lines.
const PIECE: usize = 128;
/// The DMA is left the samples it plays in the next 4 ms.
const AHEAD: u32 = 64;
/// Pieces in the two blocks.
const PIECES: usize = 2 * BLOCK / PIECE;
/// After a change, how much is mixed again at once: 72 ms. The rest, still the sound without the change, follows at the next `service`.
const AT_ONCE: u32 = 9;
pub const VOICES: usize = 4;

struct Synth {
    ready: bool,
    voices: [Voice; VOICES],
    /// The voices before each of the pieces in the blocks.
    marks: [[Voice; VOICES]; PIECES],
    /// Pieces mixed, and samples given to the speaker, since it was started.
    mixed: u32,
    queued: u32,
    changes: [(usize, Change); 16],
    waiting: usize,
    blocks: u32,
}

static SYNTH: Global<Synth> = Global::new(Synth {
    ready: false, voices: [Voice::IDLE; VOICES], marks: [[Voice::IDLE; VOICES]; PIECES], mixed: 0, queued: 0,
    changes: [(0, Change::Release(0)); 16], waiting: 0, blocks: 0,
});

#[repr(C, align(32))]
struct Blocks([[i16; PIECE]; PIECES]);

// DMA buffers, two of 2048 bytes: 32-byte aligned, whole cache lines, in DDR, as apx_audio_play() requires.
static mut BLOCKS: Blocks = Blocks([[0; PIECE]; PIECES]);

pub(crate) fn init() -> bool {
    let ok = unsafe { sys::apx_audio_init() } == 0;
    if ok {
        unsafe { sys::apx_audio_volume(70) }; // the DOOM port's level
    } else {
        crate::println!("apx: speaker did not start");
    }
    SYNTH.with(|s| s.ready = ok);
    ok
}

/// The speaker's level, 0 (silent) to 100. It starts at 70.
pub fn set_volume(percent: u32) {
    unsafe { sys::apx_audio_volume(percent.min(100)) };
}

/// Plays `tone` on `voice` (0..3), replacing what it was playing.
pub fn play(voice: usize, tone: Tone) {
    SYNTH.with(|s| s.ask(voice, Change::Play(tone)));
}

/// Plays `notes` one after the other on `voice`.
pub fn melody(voice: usize, notes: &'static [Note], wave: Wave, volume: u8) {
    SYNTH.with(|s| s.ask(voice, Change::Melody(notes, wave, volume)));
}

/// Starts a sound on `voice` that lasts until [`release`]: `wave` at `hz`. If the voice is already sounding, its phase is kept, so
/// changing the wave or the level does not click.
pub fn hold(voice: usize, wave: Wave, hz: u32, volume: u8) {
    SYNTH.with(|s| s.ask(voice, Change::Hold(wave, hz, volume)));
}

/// Moves the pitch of a sounding voice to `hz`, sliding over `ms` (no step, so following a changing value does not click).
pub fn glide(voice: usize, hz: u32, ms: u32) {
    SYNTH.with(|s| s.ask(voice, Change::Glide(hz, ms)));
}

/// Fades `voice` out over `ms`.
pub fn release(voice: usize, ms: u32) {
    SYNTH.with(|s| s.ask(voice, Change::Release(ms)));
}

/// Silences every voice.
pub fn stop_all() {
    SYNTH.with(|s| {
        s.waiting = 0;
        for v in 0..VOICES {
            s.ask(v, Change::Play(Tone::new(Wave::Square, 1, 0).volume(0)));
        }
    });
}

/// Whether `voice` is sounding.
pub fn busy(voice: usize) -> bool {
    SYNTH.with(|s| {
        let v = voice % VOICES;
        let begins = s.changes[..s.waiting].iter().any(|c| c.0 == v && !matches!(c.1, Change::Glide(..) | Change::Release(_)));
        begins || s.voices[v].sounds()
    })
}

/// Blocks mixed and queued, and the SDK's count of times the speaker ran dry.
pub fn stats() -> (u32, u32) {
    (SYNTH.with(|s| s.blocks), unsafe { sys::apx_audio_stream_underruns() })
}

/// Silences every voice and stops the speaker's DMA; [`crate::service`] starts it again. For the printer, which wants nothing running.
#[cfg(any(feature = "printer", feature = "avi"))]
pub(crate) fn halt() {
    SYNTH.with(|s| {
        s.waiting = 0;
        for v in &mut s.voices {
            *v = Voice::IDLE;
        }
        if s.ready {
            unsafe { sys::apx_audio_stop() };
        }
    });
}

static LENT: AtomicBool = AtomicBool::new(false);

/// Gives the speaker to someone else (the video player), or takes it back.
#[cfg(feature = "avi")]
pub(crate) fn lend(lent: bool) {
    if lent {
        halt();
    }
    LENT.store(lent, Relaxed);
}

pub(crate) fn pump() {
    if LENT.load(Relaxed) {
        return;
    }
    SYNTH.with(|s| {
        if !s.ready {
            return;
        }
        // SAFETY: the blocks belong to the synthesiser. The speaker's DMA only reads them, and only the part `mix` stays away from.
        let blocks = unsafe { &mut *&raw mut BLOCKS };
        let block = |n: u32| blocks_at(n as usize / BLOCK % 2 * (BLOCK / PIECE));
        if unsafe { sys::apx_audio_stream_active() } == 0 {
            (s.mixed, s.queued) = (0, 0);
            s.change();
            s.mix(PIECES as u32, blocks);
            if unsafe { sys::apx_audio_stream_start(block(0), BLOCK * 2, RATE) } != 0 {
                return;
            }
            s.queued = BLOCK as u32;
            s.blocks += 1;
        }
        if unsafe { sys::apx_audio_stream_ready() != 0 && sys::apx_audio_stream_queue(block(s.queued), BLOCK * 2) == 0 } {
            s.queued += BLOCK as u32;
            s.blocks += 1;
        }
        if s.queued >= 1 << 30 {
            // the counts start again, at the same place in the blocks
            s.queued -= 1 << 29;
            s.mixed -= (1 << 29) / PIECE as u32;
        }
        // played: what is given to the speaker less what it has left
        let played = s.queued.saturating_sub(crate::spr::read(SAMPLES_LEFT));
        let mut until = played / PIECE as u32 + PIECES as u32;
        if s.waiting > 0 {
            let from = (played + AHEAD).div_ceil(PIECE as u32);
            if from < s.mixed {
                s.voices = s.marks[from as usize % PIECES];
                s.mixed = from;
            }
            s.change();
            until = from + AT_ONCE;
        }
        s.mix(until, blocks);
    });
}

/// The DAC's count of samples still to play, all blocks given to it together (the SDK's audio.c, measured on the camera).
const SAMPLES_LEFT: u32 = 0x9158;

fn blocks_at(piece: usize) -> *const i16 {
    // SAFETY: only the address is taken; `piece` is 0 or half of them
    unsafe { (&raw const BLOCKS).cast::<i16>().add(piece * PIECE) }
}

impl Synth {
    fn ask(&mut self, voice: usize, change: Change) {
        let voice = voice % VOICES;
        // what starts a voice anew makes the changes waiting for it pointless
        if matches!(change, Change::Play(_) | Change::Melody(..)) {
            let mut kept = 0;
            for i in 0..self.waiting {
                if self.changes[i].0 != voice {
                    self.changes[kept] = self.changes[i];
                    kept += 1;
                }
            }
            self.waiting = kept;
        }
        if self.waiting == self.changes.len() {
            self.change(); // too many without a `service`: these come later than they could
        }
        self.changes[self.waiting] = (voice, change);
        self.waiting += 1;
    }
    fn change(&mut self) {
        for &(voice, change) in &self.changes[..self.waiting] {
            self.voices[voice].change(change);
        }
        self.waiting = 0;
    }
    /// Mixes the pieces before `until`.
    fn mix(&mut self, until: u32, blocks: &mut Blocks) {
        while self.mixed < until {
            let n = self.mixed as usize % PIECES;
            self.marks[n] = self.voices;
            let mut acc = [0; PIECE];
            for v in self.voices.iter_mut().filter(|v| v.sounds()) {
                v.mix(&mut acc);
            }
            for (o, a) in blocks.0[n].iter_mut().zip(&acc) {
                *o = (*a).clamp(-32768, 32767) as i16;
            }
            // SAFETY: whole cache lines of our own block
            unsafe { sys::apx_dma_clean(blocks.0[n].as_ptr().cast(), PIECE * 2) };
            self.mixed += 1;
        }
    }
}
