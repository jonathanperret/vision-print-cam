//! The camera as a webcam and as a disk of its card, at the same time, for as long as the cable is in. The sensor works only while a
//! program on the computer looks. The computer may read the card, not write it. POWER held two seconds ends the program.
//! Features of `apx`: `webcam`, `livedisk`, `card`, `jpeg`, `mic`.
#![no_std]
#![no_main]
use apx::{
    Board,
    camera::{Camera, Lens},
    card::Card,
    jpeg, livedisk,
    mic::Mic,
    println,
    time::Instant,
    webcam::{self, Webcam},
};

#[unsafe(no_mangle)]
pub extern "C" fn main() -> i32 {
    let mut board = Board::init();
    let mut camera = Camera::take().expect("one camera");
    let mut mic = Mic::take().expect("one microphone");
    // Kept to the end: the disk is there as long as the card is mounted.
    let card = Card::mount();
    if let Err(e) = &card {
        println!("webcam-disk: no card: {e:?}");
    }
    let mut memory = webcam::own_buffer().expect("one buffer");
    livedisk::start(true);
    let mut opened = 0;

    while !board.quit_asked() {
        apx::service();
        livedisk::serve(livedisk::TURN, false, true);
        while board.keys.next_event().is_some() {}
        // A program on the computer has opened the camera.
        if webcam::opened() != opened {
            opened = webcam::opened();
            memory = film(&mut board, &mut camera, &mut mic, memory);
        }
    }
    livedisk::stop();
    apx::exit()
}

/// Pictures and sound for the computer, until it has taken none for three seconds. The card is served meanwhile.
fn film(board: &mut Board, camera: &mut Camera, mic: &mut Mic, memory: &'static mut [u8]) -> &'static mut [u8] {
    println!("webcam-disk: the computer looks");
    let mut webcam = match Webcam::start(memory) {
        Ok(webcam) => webcam,
        Err(memory) => return memory,
    };
    if let Err(e) = camera.start(Lens::Front) {
        println!("webcam-disk: no picture: {e:?}");
    }
    if let Err(e) = mic.start(webcam::AUDIO_RATE) {
        println!("webcam-disk: no microphone: {e:?}");
    }
    let mut samples = [0; 256];
    let (mut frames, mut last) = (0, Instant::now());
    while last.ms_since() < 3000 && !board.quit_asked() {
        apx::service();
        livedisk::serve(livedisk::TURN, false, false);
        webcam.poll(camera, &mut |luma, chroma, width, height, out| jpeg::encode_into(luma, chroma, width, height, 70, out).ok());
        if webcam.frames() != frames {
            (frames, last) = (webcam.frames(), Instant::now());
        }
        let heard = mic.read(&mut samples);
        if webcam.listening() {
            webcam.audio(&samples[..heard]);
        }
    }
    mic.stop();
    camera.pause();
    println!("webcam-disk: over, {frames} pictures");
    webcam.stop()
}
