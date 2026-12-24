//! A small synthesiser on the speaker: four voices (square, pulse, triangle, saw, noise), each with a pitch slide and a fade,
//! and melodies of notes. Output is 16 kHz mono through the SDK's gapless streaming, two blocks of 64 ms in flight.
//! [`crate::service`] keeps it fed.
use crate::global::Global;
use crate::sys;
use core::sync::atomic::{AtomicBool, Ordering::Relaxed};

pub const RATE: u32 = 16_000;
const BLOCK: usize = 1024;
pub const VOICES: usize = 4;
const AMPLITUDE: i32 = 4096;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Wave {
    Square,
    /// 25 % duty cycle: thinner than a square.
    Pulse,
    Triangle,
    Saw,
    /// Pseudo-random; the frequency sets how fast it changes.
    Noise,
}

/// One sound: a waveform from `hz` to `end_hz` over `ms`, at `volume` (0..255), fading to nothing unless `sustain`.
#[derive(Clone, Copy, Debug)]
pub struct Tone {
    pub wave: Wave,
    pub hz: u32,
    pub end_hz: u32,
    pub ms: u32,
    pub volume: u8,
    pub sustain: bool,
}

impl Tone {
    pub const fn new(wave: Wave, hz: u32, ms: u32) -> Self {
        Tone { wave, hz, end_hz: hz, ms, volume: 180, sustain: false }
    }
    pub const fn slide_to(mut self, hz: u32) -> Self {
        self.end_hz = hz;
        self
    }
    pub const fn volume(mut self, volume: u8) -> Self {
        self.volume = volume;
        self
    }
    pub const fn sustained(mut self) -> Self {
        self.sustain = true;
        self
    }
}

/// A note of a melody; `hz` 0 is a rest.
#[derive(Clone, Copy, Debug)]
pub struct Note {
    pub hz: u16,
    pub ms: u16,
}

pub const fn note(hz: u16, ms: u16) -> Note {
    Note { hz, ms }
}

#[derive(Clone, Copy)]
struct Voice {
    wave: Wave,
    phase: u32,
    step: u32,
    step_delta: i32,
    slide_left: u32, // samples during which step_delta still applies
    amp: u32, // 16.16, 0..255
    amp_delta: u32,
    left: u32, // samples
    lfsr: u32,
    noise: i32,
    melody: &'static [Note],
    next_note: usize,
    melody_wave: Wave,
    melody_volume: u8,
}

impl Voice {
    const IDLE: Voice = Voice {
        wave: Wave::Square,
        phase: 0,
        step: 0,
        step_delta: 0,
        slide_left: 0,
        amp: 0,
        amp_delta: 0,
        left: 0,
        lfsr: 0xace1,
        noise: AMPLITUDE,
        melody: &[],
        next_note: 0,
        melody_wave: Wave::Square,
        melody_volume: 0,
    };

    fn start(&mut self, t: Tone) {
        let samples = (t.ms * RATE / 1000).max(1);
        let step = |hz: u32| ((hz as u64) << 32) / RATE as u64;
        let (s0, s1) = (step(t.hz) as i64, step(t.end_hz) as i64);
        self.wave = t.wave;
        self.step = s0 as u32;
        self.step_delta = ((s1 - s0) / samples as i64) as i32;
        self.slide_left = samples;
        self.amp = (t.volume as u32) << 16;
        self.amp_delta = if t.sustain { 0 } else { self.amp / samples };
        self.left = samples;
    }

    /// Starts the next note of the melody, if there is one.
    fn advance_melody(&mut self) -> bool {
        let Some(n) = self.melody.get(self.next_note) else { return false };
        self.next_note += 1;
        let vol = if n.hz == 0 { 0 } else { self.melody_volume };
        self.start(Tone::new(self.melody_wave, n.hz.max(1) as u32, n.ms as u32).volume(vol));
        // A slight fade within each note, so repeated notes are heard as separate.
        self.amp_delta /= 3;
        true
    }

    fn mix(&mut self, acc: &mut [i32; BLOCK]) {
        for a in acc.iter_mut() {
            if self.left == 0 && !self.advance_melody() {
                self.amp = 0;
                return;
            }
            let p = self.phase;
            let s = match self.wave {
                Wave::Square => if p < 1 << 31 { AMPLITUDE } else { -AMPLITUDE },
                Wave::Pulse => if p < 1 << 30 { AMPLITUDE } else { -AMPLITUDE },
                Wave::Triangle => {
                    let q = (p >> 16) as i32;
                    (if q < 32768 { q } else { 65535 - q }) / 4 - AMPLITUDE
                }
                Wave::Saw => ((p >> 16) as i32 - 32768) / 8,
                Wave::Noise => self.noise,
            };
            *a += (s * (self.amp >> 16) as i32) >> 8;
            let next = p.wrapping_add(self.step);
            if self.wave == Wave::Noise && next < p {
                // 16-bit Galois LFSR, one step per period
                let bit = self.lfsr & 1;
                self.lfsr >>= 1;
                if bit != 0 {
                    self.lfsr ^= 0xb400;
                }
                self.noise = if self.lfsr & 1 != 0 { AMPLITUDE } else { -AMPLITUDE };
            }
            self.phase = next;
            if self.slide_left > 0 {
                self.step = self.step.wrapping_add_signed(self.step_delta);
                self.slide_left -= 1;
            }
            self.amp = self.amp.saturating_sub(self.amp_delta);
            self.left -= 1;
        }
    }
}

struct Synth {
    ready: bool,
    next: usize,
    voices: [Voice; VOICES],
    acc: [i32; BLOCK],
    blocks: u32,
}

static SYNTH: Global<Synth> = Global::new(Synth { ready: false, next: 0, voices: [Voice::IDLE; VOICES], acc: [0; BLOCK], blocks: 0 });

#[repr(C, align(32))]
struct Blocks([[i16; BLOCK]; 2]);

// DMA buffers: 32-byte aligned, whole cache lines (2048 bytes each), in DDR, as apx_audio_play() requires.
#[unsafe(link_section = ".screen_buffer.apx_audio")]
static mut BLOCKS: Blocks = Blocks([[0; BLOCK]; 2]);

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
    SYNTH.with(|s| {
        let v = &mut s.voices[voice % VOICES];
        v.melody = &[];
        v.start(tone);
    });
}

/// Plays `notes` one after the other on `voice`.
pub fn melody(voice: usize, notes: &'static [Note], wave: Wave, volume: u8) {
    SYNTH.with(|s| {
        let v = &mut s.voices[voice % VOICES];
        v.melody = notes;
        v.next_note = 0;
        v.melody_wave = wave;
        v.melody_volume = volume;
        v.left = 0;
        v.advance_melody();
    });
}

/// Starts a sound on `voice` that lasts until [`release`]: `wave` at `hz`. If the voice is already sounding, its phase is kept, so
/// changing the wave or the level does not click.
pub fn hold(voice: usize, wave: Wave, hz: u32, volume: u8) {
    SYNTH.with(|s| {
        let v = &mut s.voices[voice % VOICES];
        v.melody = &[];
        v.start(Tone::new(wave, hz, 1).volume(volume).sustained());
        v.left = u32::MAX; // about 74 hours at 16 kHz
    });
}

/// Moves the pitch of a sounding voice to `hz`, sliding over `ms` (no step, so following a changing value does not click).
pub fn glide(voice: usize, hz: u32, ms: u32) {
    SYNTH.with(|s| {
        let v = &mut s.voices[voice % VOICES];
        let samples = (ms * RATE / 1000).max(1);
        let target = (((hz as u64) << 32) / RATE as u64) as i64;
        v.step_delta = ((target - v.step as i64) / samples as i64) as i32;
        v.slide_left = samples;
    });
}

/// Fades `voice` out over `ms`.
pub fn release(voice: usize, ms: u32) {
    SYNTH.with(|s| {
        let v = &mut s.voices[voice % VOICES];
        if v.left == 0 {
            return;
        }
        let samples = (ms * RATE / 1000).max(1);
        v.melody = &[];
        v.amp_delta = v.amp / samples;
        v.left = v.left.min(samples);
    });
}

/// Silences every voice.
pub fn stop_all() {
    SYNTH.with(|s| {
        for v in &mut s.voices {
            *v = Voice { lfsr: v.lfsr, ..Voice::IDLE };
        }
    });
}

/// Whether `voice` is sounding.
pub fn busy(voice: usize) -> bool {
    SYNTH.with(|s| {
        let v = &s.voices[voice % VOICES];
        v.left > 0 || v.next_note < v.melody.len()
    })
}

/// Blocks mixed and queued, and the SDK's count of times the speaker ran dry.
pub fn stats() -> (u32, u32) {
    (SYNTH.with(|s| s.blocks), unsafe { sys::apx_audio_stream_underruns() })
}

/// Silences every voice and stops the speaker's DMA; [`crate::service`] starts it again. For the printer, which wants nothing running.
#[cfg(any(feature = "printer", feature = "avi"))]
pub(crate) fn halt() {
    stop_all();
    SYNTH.with(|s| {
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
        // SAFETY: the blocks belong to the synthesiser; the one being mixed is neither playing nor queued (stream_ready says so,
        // or nothing is streaming).
        let blocks = unsafe { &mut *&raw mut BLOCKS };
        unsafe {
            if sys::apx_audio_stream_active() == 0 {
                s.mix(0, blocks);
                if sys::apx_audio_stream_start(blocks.0[0].as_ptr(), BLOCK * 2, RATE) == 0 {
                    s.next = 1;
                    s.blocks += 1;
                }
            } else if sys::apx_audio_stream_ready() != 0 {
                let n = s.next;
                s.mix(n, blocks);
                if sys::apx_audio_stream_queue(blocks.0[n].as_ptr(), BLOCK * 2) == 0 {
                    s.next ^= 1;
                    s.blocks += 1;
                }
            }
        }
    });
}

impl Synth {
    fn mix(&mut self, n: usize, blocks: &mut Blocks) {
        self.acc.fill(0);
        for v in &mut self.voices {
            if v.left > 0 || v.next_note < v.melody.len() {
                v.mix(&mut self.acc);
            }
        }
        for (o, a) in blocks.0[n].iter_mut().zip(self.acc.iter()) {
            *o = (*a).clamp(-32768, 32767) as i16;
        }
    }
}
