//! The game's sounds, ported from `core/sound.h`: one mono voice, 8 kHz, signed 16-bit, integers only.
pub const PULSE: u32 = 0;
pub const CONTACT: u32 = 1;
pub const SHUTTER: u32 = 2;
pub const FEED: u32 = 3;
pub const RATE: u32 = 8000;
pub const SAMPLES: usize = 3200;

fn wave_sample(phase: u32) -> i32 {
    let x = ((phase >> 16) & 32767) as i32;
    let y = (x * (32768 - x)) >> 15;
    if phase >> 31 != 0 { -y } else { y }
}
fn envelope(i: i32, attack: i32, end: i32) -> i32 {
    if i < 0 || i >= end {
        return 0;
    }
    if i < attack {
        return i * 256 / attack;
    }
    let release = (end - i) * 256 / (end - attack);
    release * release / 256
}

/// sound.h's `render_sound`: fills `pcm` with cue `cue` at resonance `level` (0..100); returns the number of samples.
pub fn render(pcm: &mut [i16; SAMPLES], cue: u32, level: u32) -> usize {
    let level = level.min(100) as i32;
    let n: u32 = if cue == PULSE { 1280 } else if cue == SHUTTER { 1920 } else { SAMPLES as u32 };
    let (mut a, mut b, mut noise) = (0u32, 0u32, 2387u32);
    let mut low = 0i32;
    for i in 0..n {
        let j = i as i32;
        let (hz, other, e, f);
        let mut air = 0;
        noise = noise.wrapping_mul(1664525).wrapping_add(1013904223);
        let hiss = (noise >> 18) as i32 - 8192;
        low += (hiss - low) / 3;
        if cue == PULSE {
            // Gliding echo that rises in pitch as the image resolves.
            hz = 380 + 3 * level + 110 * (1280 - j) / 1280;
            other = hz + 9;
            e = envelope(j, 72, 1200) / 4;
            f = e / 2;
        } else if cue == CONTACT {
            // Two slowly beating partials converge, then slip apart.
            hz = 655 + 14000 / (j + 35);
            other = 647 + j / 60;
            e = envelope(j, 96, 3100) * 2 / 3;
            f = envelope(j - 295, 340, 3150) / 2;
        } else if cue == SHUTTER {
            hz = 248 + 77000 / (j + 80);
            other = hz * 2 + 21;
            e = envelope(j, 22, 1820);
            f = e / 3;
            air = low * (envelope(j, 6, 320) + envelope(j - 445, 5, 320)) / 128;
        } else {
            let tooth = j % 200;
            hz = 315 + tooth / 6;
            other = hz * 3 + 13;
            e = envelope(tooth, 13, 195) / 3;
            f = e / 4;
            air = hiss * e / 384;
        }
        a = a.wrapping_add((hz as u32).wrapping_mul(536871));
        b = b.wrapping_add((other as u32).wrapping_mul(536871));
        let sample = (wave_sample(a) * e + wave_sample(b) * f) / 256 + air;
        pcm[i as usize] = if i + 32 < n { sample as i16 } else { 0 };
    }
    n as usize
}
