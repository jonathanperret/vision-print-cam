//! A small synthesiser on the speaker: four voices (square, pulse, triangle, saw, noise), each with a pitch slide and a fade,
//! and melodies of notes. Output is 16 kHz mono through [`speaker`]: two blocks of 64 ms, played in turn, mixed up to
//! 128 ms ahead, so that a program may leave [`crate::service`], which keeps it fed, alone for 64 ms.
//!
//! A sound starts within some milliseconds all the same: at the next `service` after the call, what is mixed but not played yet is mixed
//! again from there, the speaker's DMA reading the samples from RAM as it plays them. For that, the voices are remembered every 8 ms.
use crate::global::Global;
use crate::voice::{Change, Voice};
pub use crate::voice::{Note, RATE, Tone, Wave, note};
use core::sync::atomic::{AtomicBool, Ordering::Relaxed};
use jt5295::{audio::{self, speaker}, cache};

const BLOCK: usize = 1024;
/// Samples mixed at a time: 8 ms, whole cache lines.
const PIECE: usize = 128;
/// The DMA is left the samples it plays in the next 2 ms.
const AHEAD: u32 = 32;
/// Samples in a cache line: what is written starts with one.
const LINE: u32 = 16;
/// Pieces in the two blocks.
const PIECES: usize = 2 * BLOCK / PIECE;
/// After a change, how many samples are mixed again at once: 72 ms. The rest, still the sound without the change, follows at the next
/// `service`.
const AT_ONCE: u32 = 1152;
pub const VOICES: usize = 4;

struct Synth {
    ready: bool,
    /// The starter's sound still plays; ours come after it.
    borrowed: bool,
    voices: [Voice; VOICES],
    /// The voices at the start of each piece in the blocks, or at the sample of it where they last changed.
    marks: [([Voice; VOICES], u32); PIECES],
    /// Samples mixed, and given to the speaker, since it was started; both 0 while it is stopped.
    mixed: u32,
    queued: u32,
    changes: [(usize, Change); 16],
    waiting: usize,
    blocks: u32,
    dry: u32,
}

static SYNTH: Global<Synth> = Global::new(Synth {
    ready: false, borrowed: false, voices: [Voice::IDLE; VOICES], marks: [([Voice::IDLE; VOICES], 0); PIECES], mixed: 0, queued: 0,
    changes: [(0, Change::Release(0)); 16], waiting: 0, blocks: 0, dry: 0,
});

#[repr(C, align(32))]
struct Blocks([[i16; PIECE]; PIECES]);

// DMA buffers, two of 2048 bytes: 32-byte aligned, whole cache lines, as the speaker requires.
static mut BLOCKS: Blocks = Blocks([[0; PIECE]; PIECES]);

pub(crate) fn init() -> bool {
    let borrowed = jt5295::rt::starter_sounds();
    if borrowed {
        audio::take_over();
    }
    let ok = borrowed || audio::start().is_ok();
    if !ok {
        crate::println!("apx: speaker did not start");
    }
    SYNTH.with(|s| (s.ready, s.borrowed) = (ok, borrowed));
    // also while a driver waits: a lens takes 0.6 s to start, the speaker has 0.13 s
    jt5295::service::on_waiting(pump);
    ok
}

/// The speaker's level, 0 (silent) to 100. It starts at 70.
pub fn set_volume(percent: u32) {
    speaker::set_volume(percent)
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

/// The sound of the camera turning off, the start's (`splash::chime`) the other way, 0.38 s.
const GOODBYE: &[Note] = &[note(1319, 90), note(1047, 90), note(784, 200)];

/// Starts it, in place of what is heard, at the volume of the settings in the flash; without any, at the program's.
pub(crate) fn goodbye() {
    if let Some(volume) = jt5295::saved::Record::read().and_then(|r| r.volume()) {
        set_volume(volume);
    }
    stop_all();
    melody(0, GOODBYE, Wave::Triangle, 200);
}
/// Waits for its end, half a second at most.
pub(crate) fn said_goodbye() {
    let end = jt5295::time::Deadline::after_ms(500);
    while busy(0) && !end.passed() {
        crate::service();
    }
    // what is mixed but not played yet
    crate::time::delay_ms(2 * BLOCK as u32 * 1000 / RATE);
}

/// Blocks given to the speaker, and how many times it ran out of them.
pub fn stats() -> (u32, u32) {
    SYNTH.with(|s| (s.blocks, s.dry))
}

/// Silences every voice and stops the speaker's DMA; [`crate::service`] starts it again. For the printer, which wants nothing running.
#[cfg(any(feature = "printer", feature = "avi"))]
pub(crate) fn halt() {
    SYNTH.with(|s| {
        s.waiting = 0;
        for v in &mut s.voices {
            *v = Voice::IDLE;
        }
        (s.mixed, s.queued) = (0, 0);
        if s.ready {
            speaker::stop();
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
        if s.borrowed && speaker::busy() {
            return;
        }
        s.borrowed = false;
        // SAFETY: the blocks belong to the synthesiser. The speaker's DMA only reads them, and only the part `mix` stays away from.
        let blocks = unsafe { &mut *&raw mut BLOCKS };
        let block = |n: u32| blocks_at(n as usize / BLOCK % 2 * (BLOCK / PIECE));
        if !speaker::playing() {
            s.dry += (s.queued > 0) as u32;
            (s.mixed, s.queued) = (0, 0);
            s.change();
            s.mix(2 * BLOCK as u32, blocks);
            // SAFETY: the blocks are never freed.
            if unsafe { speaker::play(block(0), RATE) }.is_err() {
                return;
            }
            s.queued = BLOCK as u32;
            s.blocks += 1;
        }
        // SAFETY: as above.
        if speaker::ready() && unsafe { speaker::queue(block(s.queued)) }.is_ok() {
            s.queued += BLOCK as u32;
            s.blocks += 1;
        }
        if s.queued >= 1 << 30 {
            // the counts start again, at the same place in the blocks
            s.queued -= 1 << 29;
            s.mixed -= 1 << 29;
        }
        // played: what is given to the speaker less what it has left
        let played = s.queued.saturating_sub(speaker::left());
        let mut until = (played / PIECE as u32 + PIECES as u32) * PIECE as u32;
        if s.waiting > 0 {
            let from = (played + AHEAD).next_multiple_of(LINE);
            if from < s.mixed {
                let (voices, at) = s.marks[from as usize / PIECE % PIECES];
                s.voices = voices;
                s.mixed = from;
                // up to there as before, for the voices' state only
                let skipped = (from % PIECE as u32).saturating_sub(at) as usize;
                s.voices.iter_mut().filter(|v| v.sounds()).for_each(|v| v.mix(&mut [0; PIECE][..skipped]));
            }
            s.change();
            until = from + AT_ONCE;
        }
        s.mix(until, blocks);
    });
}

fn blocks_at(piece: usize) -> *const [i16] {
    // only the address is taken; `piece` is 0 or half of them
    core::ptr::slice_from_raw_parts((&raw const BLOCKS).cast::<i16>().wrapping_add(piece * PIECE), BLOCK)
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
    /// Mixes the samples before `until`, to the end of a piece.
    fn mix(&mut self, until: u32, blocks: &mut Blocks) {
        while self.mixed < until {
            let n = self.mixed as usize / PIECE % PIECES;
            let at = self.mixed as usize % PIECE;
            self.marks[n] = (self.voices, at as u32);
            let (mut acc, piece) = ([0; PIECE], &mut blocks.0[n][at..]);
            let acc = &mut acc[at..];
            for v in self.voices.iter_mut().filter(|v| v.sounds()) {
                v.mix(acc);
            }
            for (o, a) in piece.iter_mut().zip(&*acc) {
                *o = (*a).clamp(-32768, 32767) as i16;
            }
            cache::clean_slice(piece);
            self.mixed += piece.len() as u32;
        }
    }
}
