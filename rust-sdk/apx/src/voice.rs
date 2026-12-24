//! One voice of [`sound`](crate::sound), computation only; tested on the computer: `rustc --test -O voice.rs`.

pub const RATE: u32 = 16_000;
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
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Note {
    pub hz: u16,
    pub ms: u16,
}

pub const fn note(hz: u16, ms: u16) -> Note {
    Note { hz, ms }
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Voice {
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
    pub const IDLE: Voice = Voice {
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

    pub fn sounds(&self) -> bool {
        self.left > 0 || self.next_note < self.melody.len()
    }

    pub fn change(&mut self, change: Change) {
        let samples = |ms: u32| (ms * RATE / 1000).max(1);
        match change {
            Change::Play(tone) => {
                self.melody = &[];
                self.start(tone);
            }
            Change::Melody(notes, wave, volume) => {
                self.melody = notes;
                self.next_note = 0;
                self.melody_wave = wave;
                self.melody_volume = volume;
                self.left = 0;
                self.advance_melody();
            }
            Change::Hold(wave, hz, volume) => {
                self.melody = &[];
                self.start(Tone::new(wave, hz, 1).volume(volume).sustained());
                self.left = u32::MAX; // about 74 hours at 16 kHz
            }
            Change::Glide(hz, ms) => {
                let target = (((hz as u64) << 32) / RATE as u64) as i64;
                self.step_delta = ((target - self.step as i64) / samples(ms) as i64) as i32;
                self.slide_left = samples(ms);
            }
            Change::Release(ms) => {
                if self.left > 0 {
                    self.melody = &[];
                    self.amp_delta = self.amp / samples(ms);
                    self.left = self.left.min(samples(ms));
                }
            }
        }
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

    /// Adds the voice's next samples to `acc`. Everything here counts: it runs for each voice 16 000 times a second and more. So the state is
    /// in local variables, a loop is made for each wave, and nothing is multiplied for a level that does not change (16 cycles).
    pub fn mix(&mut self, acc: &mut [i32]) {
        let mut at = 0;
        while at < acc.len() {
            if self.left == 0 && !self.advance_melody() {
                self.amp = 0;
                return;
            }
            // as far as nothing begins or ends
            let mut n = (acc.len() - at).min(self.left as usize);
            let mut delta = 0;
            if self.slide_left > 0 {
                n = n.min(self.slide_left as usize);
                self.slide_left -= n as u32;
                delta = self.step_delta;
            }
            self.left -= n as u32;
            let out = &mut acc[at..at + n];
            at += n;
            match self.wave {
                Wave::Square => self.flat(out, delta, 1 << 31),
                Wave::Pulse => self.flat(out, delta, 1 << 30),
                Wave::Triangle => self.shaped(out, delta, |p| {
                    let q = (p >> 16) as i32;
                    (if q < 32768 { q } else { 65535 - q }) / 4 - AMPLITUDE
                }),
                Wave::Saw => self.shaped(out, delta, |p| ((p >> 16) as i32 - 32768) / 8),
                Wave::Noise => self.noisy(out, delta),
            }
        }
    }
    /// AMPLITUDE at the present level.
    fn level(amp: u32) -> i32 {
        ((amp >> 16) as i32 * AMPLITUDE) >> 8 // AMPLITUDE is a power of two: a shift, and exact for its negative too
    }
    #[inline(always)]
    fn flat(&mut self, out: &mut [i32], delta: i32, up: u32) {
        let (mut p, mut step, mut amp, fade) = (self.phase, self.step, self.amp, self.amp_delta);
        for a in out {
            let level = Self::level(amp);
            *a += if p < up { level } else { -level };
            p = p.wrapping_add(step);
            step = step.wrapping_add_signed(delta);
            amp = amp.saturating_sub(fade);
        }
        (self.phase, self.step, self.amp) = (p, step, amp);
    }
    #[inline(always)]
    fn shaped(&mut self, out: &mut [i32], delta: i32, shape: impl Fn(u32) -> i32) {
        let (mut p, mut step, mut amp, fade) = (self.phase, self.step, self.amp, self.amp_delta);
        for a in out {
            *a += (shape(p) * (amp >> 16) as i32) >> 8;
            p = p.wrapping_add(step);
            step = step.wrapping_add_signed(delta);
            amp = amp.saturating_sub(fade);
        }
        (self.phase, self.step, self.amp) = (p, step, amp);
    }
    fn noisy(&mut self, out: &mut [i32], delta: i32) {
        let (mut p, mut step, mut amp, fade) = (self.phase, self.step, self.amp, self.amp_delta);
        for a in out {
            let level = Self::level(amp);
            *a += if self.noise > 0 { level } else { -level };
            let next = p.wrapping_add(step);
            if next < p {
                // 16-bit Galois LFSR, one step per period
                let bit = self.lfsr & 1;
                self.lfsr >>= 1;
                if bit != 0 {
                    self.lfsr ^= 0xb400;
                }
                self.noise = if self.lfsr & 1 != 0 { AMPLITUDE } else { -AMPLITUDE };
            }
            p = next;
            step = step.wrapping_add_signed(delta);
            amp = amp.saturating_sub(fade);
        }
        (self.phase, self.step, self.amp) = (p, step, amp);
    }
}

/// What a call asks of a voice; done at the next [`pump`], all at the same instant of the sound.
#[derive(Clone, Copy)]
pub enum Change {
    Play(Tone),
    Melody(&'static [Note], Wave, u8),
    Hold(Wave, u32, u8),
    Glide(u32, u32),
    Release(u32),
}

#[cfg(test)]
mod tests {
    use super::*;

    impl Voice {
        /// The mixing as it was, a sample at a time.
        fn plain(&mut self, acc: &mut [i32]) {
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

    #[test]
    fn as_sample_by_sample() {
        static TUNE: [Note; 5] = [note(523, 13), note(0, 5), note(784, 9), note(1047, 1), note(330, 30)];
        let mut r = 1u32;
        let mut next = |n: u32| {
            r ^= r << 13;
            r ^= r >> 17;
            r ^= r << 5;
            (r >> 5) % n
        };
        let waves = [Wave::Square, Wave::Pulse, Wave::Triangle, Wave::Saw, Wave::Noise];
        let (mut a, mut b) = (Voice::IDLE, Voice::IDLE);
        for round in 0..40_000 {
            if next(4) == 0 {
                let wave = waves[next(5) as usize];
                let c = match next(6) {
                    0 | 1 => Change::Play(Tone { wave, hz: 1 + next(7000), end_hz: 1 + next(7000), ms: next(40), volume: next(256) as u8, sustain: next(2) == 0 }),
                    2 => Change::Melody(&TUNE, wave, next(256) as u8),
                    3 => Change::Hold(wave, 1 + next(7000), next(256) as u8),
                    4 => Change::Glide(1 + next(7000), next(30)),
                    _ => Change::Release(next(30)),
                };
                a.change(c);
                b.change(c);
            }
            let (mut x, mut y) = ([7; 64], [7; 64]);
            a.mix(&mut x);
            b.plain(&mut y);
            assert!(x == y && a == b, "{round}: {a:?} {b:?}");
        }
    }
}
