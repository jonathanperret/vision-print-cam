//! The Webcam page: the camera and its microphone for the computer (`apx::webcam`), and on the screen what it sends. BACK leaves,
//! M takes the other lens, UP and DOWN choose the longest exposure. While it runs, the program does nothing else.
use crate::photo::{Photography, notice};
use crate::settings::Settings;
use crate::store::Store;
use crate::ui::{self, Canvas, Icon, Style};
use apx::{
    Board, Key,
    camera::{Camera, Lens, State},
    display::{Idx, LABEL_ROWS},
    exposure::Exposure,
    keyicon::{Icon as KeyIcon, IconSize},
    mic::Mic,
    println,
    time::Instant,
    webcam::{Webcam, WebcamState},
};

/// How a session ended.
pub enum End {
    Left,
    /// POWER was held: the camera is to be turned off.
    Off,
}

/// Until the computer goes, or BACK. The photos' queue lends its memory: it must be empty. `exposure` keeps the choice.
pub fn run(board: &mut Board, s: &Settings, store: &mut Store, photography: &mut Photography, mic: &mut Mic, exposure: &mut Exposure) -> End {
    let t = s.lang.text();
    notice(board, t.webcam);
    let camera = photography.camera();
    let mut webcam = match Webcam::start(store.lend()) {
        Ok(webcam) => webcam,
        Err(_) => {
            println!("camera: webcam: USB is busy");
            return End::Left;
        }
    };
    exposure.enter(camera);
    if let Err(e) = mic.start(32_000) {
        println!("camera: microphone: {e:?}");
    }
    println!("camera: webcam");
    let mut samples = [0i16; 256];
    let (mut shown, mut state) = (0, WebcamState::Waiting);
    let (mut frames, mut arrived) = (0, None::<Instant>);
    let mut counted = (Instant::now(), 0, 0);
    let mut power: Option<Instant> = None;
    let end = loop {
        apx::service();
        let now = webcam.poll(camera, &mut |luma, chroma, w, h, out| apx::jpeg::encode_into(luma, chroma, w, h, 70, out).ok());
        if now != state {
            state = now;
            println!("camera: webcam {state:?} {:?}", webcam.size());
        }
        if webcam.frames() != frames {
            (frames, arrived) = (webcam.frames(), Some(Instant::now()));
        }
        // the live picture, after the computer's; a red dot while pictures arrive there
        if let Some(picture) = camera.latest() {
            if counted.0.ms_since() >= 1000 {
                counted = (Instant::now(), picture.number, (picture.number - counted.1) * 1000 / counted.0.ms_since());
            }
            if picture.number != shown {
                label(board, camera, exposure, counted.2);
                if board.display.present_latest(&picture, arrived.is_some_and(|a| a.ms_since() < 1000), Some(&board.frame)) {
                    shown = picture.number;
                }
            }
        }
        loop {
            let n = mic.read(&mut samples);
            if n == 0 {
                break;
            }
            if webcam.listening() {
                webcam.audio(&samples[..n]);
            }
        }
        let mut back = false;
        while let Some(event) = board.keys.next_event() {
            exposure.event(&event, camera);
            match event.key {
                Key::Back if event.pressed => back = true,
                Key::Power => power = event.pressed.then(Instant::now),
                Key::M if event.pressed => {
                    let started = camera.start(camera.lens().other());
                    println!("camera: webcam: lens {:?}, {started:?}", camera.lens());
                }
                _ => {}
            }
        }
        exposure.poll(camera);
        if power.is_some_and(|p| p.ms_since() >= 2000) {
            break End::Off;
        }
        if back || state == WebcamState::Unplugged || matches!(camera.state(), State::Failed(_)) {
            break End::Left;
        }
    };
    mic.stop();
    println!("camera: webcam over ({state:?}): {} frames", webcam.frames());
    exposure.leave(camera);
    photography.lens = camera.lens();
    webcam.stop();
    end
}

/// The band at the bottom: the exposure while it is being changed, else what this is and how to leave.
fn label(board: &mut Board, camera: &Camera, exposure: &Exposure, rate: u32) {
    let frame = &mut board.frame;
    if exposure.showing() {
        return exposure.draw(frame, camera, rate, Idx(0), Idx(3));
    }
    ui::clear(frame, 0, 0, 320, LABEL_ROWS as i32, Style::Text);
    frame.key(KeyIcon::Back, IconSize::Large, 4, 1, Style::Text);
    ui::icon(frame, Icon::Webcam, 32, 5, 1, Style::Title);
    frame.key(KeyIcon::M, IconSize::Large, 270, 1, Style::Text);
    if camera.lens() == Lens::Selfie {
        ui::icon(frame, Icon::Face, 298, 5, 1, Style::Text);
    }
}
