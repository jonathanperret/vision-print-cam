//! The camera as a webcam and as a read-only disk of its card, at the same time. The sensor starts when a program on the computer opens the
//! video, and stops when it has taken nothing for three seconds. POWER held two seconds ends the program.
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
    webcam::{self, Webcam, WebcamState},
};
use jt5295::usb::{disk, video};

#[unsafe(no_mangle)]
pub extern "C" fn main() -> i32 {
    let mut board = Board::init();
    let mut camera = Camera::take().expect("one camera");
    let mut mic = Mic::take().expect("one microphone");
    let card = Card::mount();
    println!("webcam-disk: card {}", if card.is_ok() { "there" } else { "missing" });
    if let Err(e) = mic.start(webcam::AUDIO_RATE) {
        println!("webcam-disk: no microphone: {e:?}");
    }
    camera.set_longest_exposure(Some(5)); // 20 pictures a second indoors instead of 12
    livedisk::start_with_webcam();
    let Ok(mut webcam) = Webcam::start_beside_disk(webcam::own_buffer().expect("one buffer")) else { panic!("USB is in use") };
    let mut samples = [0; 256];
    let (mut before, mut opened, mut gone) = (WebcamState::Waiting, 0, 0);
    let mut live: Option<Instant> = None; // when the video was last taken
    let mut asked: Option<Instant> = None; // opened, and no frame gone yet
    let (mut second, mut blocks, mut frames, mut longest, mut turn) = (Instant::now(), 0, 0, 0, Instant::now());

    while !board.quit_asked() {
        apx::service();
        livedisk::serve(livedisk::TURN, false, false);
        if video::opened() != opened {
            opened = video::opened();
            println!("webcam-disk: video opened, {opened}, {:?}", webcam.size());
            if live.is_none() {
                asked = Some(Instant::now());
                if let Err(e) = camera.start(Lens::Front) {
                    println!("webcam-disk: no picture: {e:?}");
                }
            }
            live = Some(Instant::now());
        }
        if live.is_some() {
            let state = webcam.poll(&mut camera, &mut |luma, chroma, w, h, out| jpeg::encode_into(luma, chroma, w, h, 70, out).ok());
            if state != before {
                println!("webcam-disk: {state:?}");
                before = state;
            }
            if webcam.frames() != gone {
                gone = webcam.frames();
                live = Some(Instant::now());
                if let Some(since) = asked.take() {
                    println!("webcam-disk: first frame gone {} ms after the video was opened", since.ms_since());
                }
            }
            if live.is_some_and(|l| l.ms_since() > 3000) {
                println!("webcam-disk: nobody looks any more: the sensor stops");
                camera.pause();
                (live, before) = (None, WebcamState::Waiting);
            }
        }
        let heard = mic.read(&mut samples);
        if webcam.listening() {
            webcam.audio(&samples[..heard]);
        }
        while board.keys.next_event().is_some() {}
        longest = longest.max(turn.ms_since());
        turn = Instant::now();
        if second.ms_since() >= 1000 {
            let (b, f) = (disk::counts().read, webcam.frames());
            if b != blocks || f != frames {
                println!("webcam-disk: {} KB read, {} frames in {} ms, longest turn {longest} ms", (b - blocks) / 2, f - frames, second.ms_since());
            }
            (second, blocks, frames, longest) = (Instant::now(), b, f, 0);
        }
    }
    webcam.stop();
    livedisk::stop();
    camera.pause();
    apx::exit()
}
