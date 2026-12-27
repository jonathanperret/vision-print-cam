//! Sounds: SHUTTER plays one note, PRINT a melody, M a sound that lasts as long as the key is held. UP and DOWN set the volume.
//! POWER held two seconds ends the program. Features of `apx`: `sound`, which is there by default.
#![no_std]
#![no_main]
use apx::{
    Board, Key, println,
    sound::{self, Note, Tone, Wave, note},
};

/// Frequency in hertz, and milliseconds; a frequency of 0 is a silence.
static MELODY: [Note; 7] = [note(523, 150), note(659, 150), note(784, 150), note(0, 100), note(784, 150), note(659, 150), note(1047, 400)];

// Four sounds can play together, each on a voice of its own.
const NOTES: usize = 0;
const TUNE: usize = 1;
const HELD: usize = 2;

#[unsafe(no_mangle)]
pub extern "C" fn main() -> i32 {
    let mut board = Board::init();
    println!("sound: speaker {}", if board.sound { "ready" } else { "not ready" });
    let mut volume = 70;
    sound::set_volume(volume);

    while !board.quit_asked() {
        apx::service(); // mixes what the speaker needs next
        while let Some(event) = board.keys.next_event() {
            match (event.key, event.pressed) {
                (Key::Shutter, true) => sound::play(NOTES, Tone::new(Wave::Triangle, 440, 500)),
                (Key::Print, true) => sound::melody(TUNE, &MELODY, Wave::Square, 160),
                (Key::M, true) => sound::hold(HELD, Wave::Triangle, 880, 200),
                (Key::M, false) => sound::release(HELD, 50),
                (Key::Up, true) => volume = (volume + 10).min(100),
                (Key::Down, true) => volume = volume.saturating_sub(10),
                _ => {}
            }
            sound::set_volume(volume);
        }
    }
    apx::exit()
}
