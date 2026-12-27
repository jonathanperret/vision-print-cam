//! The camera as a computer's webcam, with its microphone. The screen shows the picture too, with a red dot while the computer takes it.
//! M changes lens; POWER held two seconds ends the program. Features of `apx`: `webcam`, `jpeg`, `mic`.
#![no_std]
#![no_main]
use apx::{
    Board, Key,
    camera::{Camera, Lens},
    jpeg,
    mic::Mic,
    println,
    webcam::{self, Webcam, WebcamState},
};

#[unsafe(no_mangle)]
pub extern "C" fn main() -> i32 {
    let mut board = Board::init();
    let mut camera = Camera::take().expect("one camera");
    let mut mic = Mic::take().expect("one microphone");
    if let Err(e) = camera.start(Lens::Front) {
        println!("webcam: no picture: {e:?}");
    }
    if let Err(e) = mic.start(webcam::AUDIO_RATE) {
        println!("webcam: no microphone: {e:?}");
    }
    let memory = webcam::own_buffer().expect("one buffer");
    let Ok(mut webcam) = Webcam::start(memory) else { panic!("USB is in use") };
    let mut samples = [0; 256];
    let (mut before, mut shown) = (WebcamState::Waiting, 0);

    while !board.quit_asked() {
        apx::service();
        // The camera's next picture, sent as a JPEG of quality 70 if a program on the computer wants one.
        let state = webcam.poll(&mut camera, &mut |luma, chroma, width, height, out| jpeg::encode_into(luma, chroma, width, height, 70, out).ok());
        if state != before {
            println!("webcam: {state:?}");
            before = state;
        }
        let heard = mic.read(&mut samples);
        if webcam.listening() {
            webcam.audio(&samples[..heard]);
        }
        if let Some(picture) = camera.latest()
            && picture.number != shown
            && board.display.present_latest(&picture, state == WebcamState::Streaming, None)
        {
            shown = picture.number;
        }
        while let Some(event) = board.keys.next_event() {
            if event.key == Key::M && event.pressed
                && let Err(e) = camera.start(camera.lens().other())
            {
                println!("webcam: no picture: {e:?}");
            }
        }
    }
    webcam.stop(); // USB carries the program's log again
    apx::exit()
}
