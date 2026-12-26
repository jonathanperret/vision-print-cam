//! The sound of the camera turning on: four rising notes, half a second. The starter plays it as the screen lights.

/// Hertz, milliseconds.
pub const NOTES: [(u16, u16); 4] = [(784, 90), (1047, 90), (1319, 90), (1568, 260)];
pub const RATE: u32 = 16_000;
/// A multiple of 16, as the speaker wants it.
pub const SAMPLES: usize = {
    let (mut ms, mut i) = (0, 0);
    while i < NOTES.len() {
        ms += NOTES[i].1 as usize;
        i += 1;
    }
    ms * RATE as usize / 1000
};
/// As `apx::sound` plays a melody at volume 200: a triangle, each note falling to nothing.
const PEAK: i32 = 3212;

pub fn render(out: &mut [i16; SAMPLES]) {
    let mut out = out.iter_mut();
    for (hz, ms) in NOTES {
        let (step, samples) = (((hz as u64) << 32) / RATE as u64, ms as i32 * RATE as i32 / 1000);
        let (mut phase, step) = (0u32, step as u32);
        for (left, o) in (1..=samples).rev().zip(&mut out) {
            // 0, up to 0x4000, back to 0, a quarter of a turn late: it begins without a click
            let turn = (phase.wrapping_add(0x4000_0000) >> 17) as i32;
            let height = if turn < 0x4000 { turn } else { 0x7fff - turn };
            *o = (((height - 0x2000) * PEAK >> 13) * left / samples) as i16;
            phase = phase.wrapping_add(step);
        }
    }
}

#[cfg(test)]
#[test]
fn starts_and_ends_in_silence() {
    let mut out = [i16::MAX; SAMPLES];
    render(&mut out);
    assert!(SAMPLES % 16 == 0 && out[0].abs() < 4 && out[SAMPLES - 1].abs() < 4);
    let peak = out.iter().map(|s| s.abs()).max().unwrap();
    assert!((3000..=PEAK as i16).contains(&peak), "{peak}");
}
