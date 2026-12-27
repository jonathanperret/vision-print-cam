//! The Webcam page: the camera and its microphone for the computer (`apx::webcam`), and on the screen what it sends. BACK leaves,
//! M takes the other lens, UP and DOWN zoom. It opens by itself when a program on the computer opens the camera, and closes when that is over.
//! On the USB disk page the computer gets the same, and the screen keeps saying how to get the card back. While it runs, the program does
//! nothing else but serve the card to the computer.
use crate::photo::{Photography, notice};
use crate::settings::Settings;
use crate::store::Store;
use crate::usb::Disk;
use crate::ui::{self, Canvas, Icon, Style};
use crate::video::draw_zoom;
use crate::zoom::{self, Marks};
use apx::{
    Board, Key, Repeat,
    camera::{Camera, Lens, State},
    display::LABEL_ROWS,
    livedisk,
    keyicon::{Icon as KeyIcon, IconSize},
    mic::Mic,
    println,
    time::Instant,
    webcam::{Webcam, WebcamState},
};

/// The longest exposure, in steps of 10 ms: 20 pictures a second where the sensor's own 80 ms gives 12. It grows in the dark.
const LONGEST: u8 = 5;

/// The computer has taken no picture for this long: it no longer looks.
const UNWATCHED_MS: u32 = 3000;

/// Why it runs.
pub enum Why<'a> {
    /// The page was chosen in the menu.
    Chosen,
    /// A program on the computer opened the camera.
    Asked,
    /// The same, on the page that lends this card.
    Beside(&'a mut Disk),
}

/// How a session ended.
pub enum End {
    /// BACK.
    Left,
    /// The computer looks no more, or is gone.
    Over,
    /// The computer is done with the card, and still looks.
    CardBack,
    /// POWER was held: the camera is to be turned off.
    Off,
}

/// Until the computer goes, or BACK. The photos' queue lends its memory: it must be empty.
pub fn run(board: &mut Board, s: &Settings, store: &mut Store, photography: &mut Photography, mic: &mut Mic, mut why: Why) -> End {
    if let Why::Beside(disk) = &why {
        disk.draw(&mut board.frame, s.lang, true);
        board.display.present(&board.frame);
        photography.open_unseen();
    } else {
        notice(board, s.lang.text().webcam);
    }
    let mut webcam = match Webcam::start(store.lend()) {
        Ok(webcam) => webcam,
        Err(_) => {
            println!("camera: webcam: USB is busy");
            return End::Over;
        }
    };
    photography.camera().set_video_zoom(10);
    photography.camera().set_longest_exposure(Some(LONGEST));
    if let Err(e) = mic.start(32_000) {
        println!("camera: microphone: {e:?}");
    }
    println!("camera: webcam");
    let (mut repeat, mut marks) = (Repeat::new(), Marks::new());
    let mut samples = [0i16; 256];
    let (mut shown, mut state) = (0, WebcamState::Waiting);
    // the last picture that went, the longest wait between two, and since when the computer may have stopped looking
    let (mut frames, mut arrived, mut longest, mut watched) = (0, None::<Instant>, 0, Instant::now());
    let end = loop {
        apx::service();
        // the computer's reads and writes of the card
        livedisk::serve(livedisk::TURN, false, false);
        let camera = photography.camera();
        let now = webcam.poll(camera, &mut |luma, chroma, w, h, out| apx::jpeg::encode_into(luma, chroma, w, h, 70, out).ok());
        if now != state {
            state = now;
            println!("camera: webcam {state:?} {:?}", webcam.size());
        }
        if webcam.frames() != frames {
            if state == WebcamState::Streaming {
                longest = longest.max(arrived.map_or(0, |a| a.ms_since()));
            }
            (frames, arrived, watched) = (webcam.frames(), Some(Instant::now()), Instant::now());
        }
        let beside = matches!(why, Why::Beside(_));
        // the live picture, after the computer's; a red dot while pictures arrive there
        if !beside && let Some(picture) = camera.latest() && picture.number != shown {
            label(board, camera);
            let streaming = arrived.is_some_and(|a| a.ms_since() < 1000);
            if board.display.present_latest_with(&picture, streaming, Some(&board.frame), |p| marks.show(p, camera.video_zoom(), repeat.held())) {
                shown = picture.number;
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
        let (mut back, mut other) = (false, false);
        while let Some(event) = board.keys.next_event() {
            repeat.event(&event);
            match event.key {
                Key::Back if event.pressed => back = true,
                _ if beside => {}
                Key::Up | Key::Down if event.pressed => marks.video(event.key == Key::Up, camera),
                Key::M if event.pressed => other = true,
                _ => {}
            }
        }
        if let Some(key) = repeat.poll(|_| zoom::PACE_MS) && !beside {
            marks.video(key == Key::Up, camera);
        }
        if other {
            // the computer keeps the last picture meanwhile
            photography.other_lens(board, s, false, true);
            (arrived, watched) = (None, Instant::now());
        }
        let camera = photography.camera();
        if board.quit_asked() {
            break End::Off;
        }
        if back {
            break End::Left;
        }
        let unwatched = !matches!(why, Why::Chosen) && watched.ms_since() >= UNWATCHED_MS;
        if unwatched || state == WebcamState::Unplugged || matches!(camera.state(), State::Failed(_)) {
            break End::Over;
        }
        if let Why::Beside(disk) = &mut why && disk.poll().1 {
            break End::CardBack;
        }
    };
    mic.stop();
    println!("camera: webcam over ({state:?}): {} frames, {longest} ms between two at most", webcam.frames());
    photography.camera().set_video_zoom(10);
    photography.camera().set_longest_exposure(None);
    webcam.stop();
    end
}

/// The band at the bottom: what this is and how to leave.
fn label(board: &mut Board, camera: &Camera) {
    let frame = &mut board.frame;
    ui::clear(frame, 0, 0, 320, LABEL_ROWS as i32, Style::Text);
    frame.key(KeyIcon::Back, IconSize::Large, 4, 1, Style::Text);
    ui::icon(frame, Icon::Webcam, 32, 5, 1, Style::Title);
    draw_zoom(frame, camera);
    frame.key(KeyIcon::M, IconSize::Large, 270, 1, Style::Text);
    if camera.lens() == Lens::Selfie {
        ui::icon(frame, Icon::Face, 298, 5, 1, Style::Text);
    }
}
