//! The Video page: what the lens sees, and films of it in `/VIDEO/MOVnnnnn.AVI` (motion JPEG and sound, `apx::avi`). UP and DOWN
//! zoom, while filming too; the sensor input does it (`Camera::set_video_zoom`). With loop recording on, a film goes on in pieces and the oldest one is deleted
//! when the card is full. While it records, the program does nothing else.
use crate::font::SMALL;
use crate::lang::Texts;
use crate::photo::{Photography, card_trouble};
use crate::settings::Settings;
use crate::store::{self, Store};
use crate::torch::Torch;
use crate::ui::{self, Icon, Style};
use crate::webcam;
use alloc::{format, vec};
use apx::{
    Board, Frame, Key,
    avi::{AviError, Recorder, Settings as Film, Status},
    Repeat,
    camera::{Camera, PHOTO_HEIGHT, PHOTO_WIDTH, State, ZOOM_MAX},
    card::{Card, CardError},
    display::LABEL_ROWS,
    keyicon::{Icon as KeyIcon, IconSize},
    mic::Mic,
    println,
    time::Instant,
};
use ui::Canvas;

/// Samples of sound a second.
const RATE: u32 = 16_000;
/// The recorder's quality to start with; it steers it by the size of the pictures.
const QUALITY: u8 = 60;
/// The longest exposure of a film, in steps of 10 ms: what moves is less blurred than with the sensor's 80 ms. It grows in the dark.
const LONGEST: u8 = 6;
/// Between steps of the zoom while UP or DOWN is held.
pub const ZOOM_PACE_MS: u32 = 80;

pub struct Video {
    mic: Mic,
    message: Option<(&'static str, Instant)>,
}

/// How a recording ended.
pub enum End {
    Stopped,
    /// POWER was held: the camera is to be turned off.
    Off,
}

impl Video {
    pub fn new() -> Video {
        Video { mic: Mic::take().unwrap(), message: None }
    }
    pub fn webcam(&mut self, board: &mut Board, s: &Settings, store: &mut Store, photography: &mut Photography) -> webcam::End {
        webcam::run(board, s, store, photography, &mut self.mic)
    }
    pub fn open(&mut self, camera: &mut Camera) {
        self.message = None;
        camera.set_video_zoom(10);
        camera.set_longest_exposure(Some(LONGEST));
    }
    pub fn close(&mut self, camera: &mut Camera) {
        camera.set_video_zoom(10);
        camera.set_longest_exposure(None);
    }
    /// UP and DOWN: a tenth more or less.
    pub fn zoom(up: bool, camera: &mut Camera) {
        let now = camera.video_zoom();
        let to = if up { now + 1 } else { now - 1 }.clamp(10, ZOOM_MAX);
        if to != now {
            camera.set_video_zoom(to);
            println!("camera: video zoom {}.{}", to / 10, to % 10);
        }
    }

    /// The band at the bottom: the key that starts or stops, the time, the zoom.
    fn label(&self, board: &mut Board, camera: &Camera, lit: bool, seconds: Option<u32>) {
        let frame = &mut board.frame;
        ui::clear(frame, 0, 0, 320, LABEL_ROWS as i32, Style::Text);
        frame.key(KeyIcon::Shutter, IconSize::Large, 4, 1, Style::Text);
        ui::icon(frame, Icon::Video, 32, 5, 1, Style::Text);
        let seconds = seconds.unwrap_or(0);
        let time = format!("{:02}:{:02}", seconds / 60, seconds % 60);
        ui::text(frame, &SMALL, &time, 56, 4, Style::Title);
        if lit {
            ui::icon(frame, Icon::Torch, 110, 5, 1, Style::Title);
        }
        if camera.lens() == apx::camera::Lens::Selfie {
            ui::icon(frame, Icon::Face, 298, 5, 1, Style::Text);
        }
        if self.message.is_none() {
            draw_zoom(frame, camera);
        }
        if let Some((text, _)) = self.message {
            ui::text(frame, &SMALL, text, 290 - ui::width(&SMALL, text), 4, Style::Bad);
        }
    }

    /// The next live picture, if one has come.
    pub fn preview(&mut self, board: &mut Board, camera: &mut Camera, lit: bool) {
        if self.message.is_some_and(|m| m.1.ms_since() > 2500) {
            self.message = None;
        }
        let got = camera.poll_video().is_some();
        if got {
            self.label(board, camera, lit, None);
            if let Some(latest) = camera.latest() {
                board.display.present_latest(&latest, false, Some(&board.frame));
            }
        }
    }

    /// Films until SHUTTER or BACK.
    pub fn record(&mut self, board: &mut Board, s: &Settings, store: &mut Store, photography: &mut Photography) -> End {
        let t = s.lang.text();
        let card = match store.take() {
            Ok(card) => card,
            Err(e) => return self.fail(card_trouble(t, e)),
        };
        // some cards stop for a third of a second now and then: the film goes on meanwhile
        let queue = store.film_memory();
        if queue.is_none() || card.write_behind(queue).is_err() {
            println!("camera: writes will wait for the card");
        }
        // the computer's reads of the card wait: they cost pictures
        apx::livedisk::hold_reads(true);
        apx::usblink::busy_with(Some(apx::usblink::Handover::Filming));
        let (camera, torch) = photography.camera_and_torch();
        let end = self.film(board, s, t, &card, store, camera, torch);
        if let Ok(Some(memory)) = card.write_behind(None) {
            store.memory_back(memory);
        }
        apx::livedisk::hold_reads(false);
        apx::usblink::busy_with(None);
        store.give(card);
        end
    }

    fn fail(&mut self, text: &'static str) -> End {
        println!("camera: message: {text}");
        self.message = Some((text, Instant::now()));
        End::Stopped
    }

    fn film(&mut self, board: &mut Board, s: &Settings, t: &'static Texts, card: &Card, store: &mut Store, camera: &mut Camera, torch: &mut Torch) -> End {
        let film = Film { width: PHOTO_WIDTH as u16, height: PHOTO_HEIGHT as u16, audio_rate: Some(RATE), max_ms: (s.looped > 0).then(|| s.looped as u32 * 60_000) };
        let mut samples = vec![0i16; 4096];
        let from = Instant::now();
        loop {
            let name = match store::new_video(card) {
                Ok(name) => name,
                Err(e) => return self.fail(card_trouble(t, e)),
            };
            let mut recorder = match Recorder::create(card, &format!("/VIDEO/{name}"), &film) {
                Ok(recorder) => recorder,
                Err(AviError::Card(CardError::Full)) if s.looped > 0 && store::remove_oldest_video(card, None) => continue,
                Err(e) => {
                    println!("camera: {name} not started: {e:?}");
                    return self.fail(trouble(t, e));
                }
            };
            if let Err(e) = self.mic.start(RATE) {
                println!("camera: microphone: {e:?}"); // a silent film then
            }
            println!("camera: recording {name}");
            let mut repeat = Repeat::new();
            let (mut off, mut stop, mut failed) = (false, false, None);
            let mut status = Status::Recording;
            let mut pictured = false;
            // the longest wait between two pictures
            let (mut last, mut longest, mut behind) = (None::<Instant>, 0, 0);
            while status == Status::Recording && !stop {
                apx::service();
                // a launch or a restart asked for by the computer: the film is finished first
                if apx::usblink::leaving() {
                    println!("camera: the computer asks the camera to leave: the film is finished first");
                    stop = true;
                }
                // the computer's questions; its reads wait (hold_reads), but none so long that it gives up
                apx::livedisk::serve(apx::livedisk::TURN / 2, true, false);
                while let Some(e) = board.keys.next_event() {
                    repeat.event(&e);
                    torch.event(&e);
                    match e.key {
                        Key::Shutter | Key::Back if e.pressed => stop = true,
                        Key::Up | Key::Down if e.pressed => Video::zoom(e.key == Key::Up, camera),
                        _ => {}
                    }
                }
                if board.quit_asked() {
                    (stop, off) = (true, true);
                }
                if let Some(key) = repeat.poll(|_| ZOOM_PACE_MS) {
                    Video::zoom(key == Key::Up, camera);
                }
                if let Some(frame) = camera.poll_video() {
                    longest = last.map_or(0, |t| t.ms_since()).max(longest);
                    last = Some(Instant::now());
                    match recorder.video(store.jpeg(), frame.luma(), frame.chroma(), QUALITY) {
                        Ok(now) => (status, pictured) = (now, true),
                        Err(e) => failed = Some(e),
                    }
                    behind = card.behind().max(behind);
                    drop(frame);
                    self.label(board, camera, torch.lit, Some(from.ms_since() / 1000));
                }
                if let Some(latest) = camera.latest() {
                    board.display.present_latest(&latest, true, Some(&board.frame));
                }
                let n = self.mic.read(&mut samples);
                match recorder.audio(&samples[..n]) {
                    Ok(now) if now != Status::Recording => status = now,
                    Ok(_) => {}
                    Err(e) => failed = Some(e),
                }
                if failed.is_some() || matches!(camera.state(), State::Failed(_)) {
                    break;
                }
            }
            self.mic.finish();
            while failed.is_none() && self.mic.available() > 0 {
                let n = self.mic.read(&mut samples);
                if let Err(e) = recorder.audio(&samples[..n]) {
                    failed = Some(e);
                }
            }
            match recorder.finish(Some(self.mic.rate())) {
                Ok(done) => {
                    pictured = done.pictures > 0;
                    println!("camera: {name}: {} frames, {} pictures, {} ms, {} bytes, {} blocks of sound lost; longest wait between two pictures {longest} ms, longest card write {} ms, {} over 100 ms, at most {behind} bytes behind",
                        done.frames, done.pictures, done.ms, done.bytes, self.mic.lost(), done.longest_write_ms, done.slow_writes);
                }
                Err(e) => failed = failed.or(Some(e)),
            }
            // stopped before its first picture: the recorder leaves no file
            if !pictured && card.metadata(&format!("/VIDEO/{name}")).is_err() {
                println!("camera: {name} has no picture: removed");
            }
            if let Some(e) = failed {
                println!("camera: recording: {e:?}");
                self.fail(trouble(t, e));
                break;
            }
            if off {
                return End::Off;
            }
            if stop || matches!(camera.state(), State::Failed(_)) {
                break;
            }
            if status == Status::CardFull && !(s.looped > 0 && store::remove_oldest_video(card, Some(&name))) {
                return self.fail(t.card_full);
            }
        }
        End::Stopped
    }
}

/// The zoom in the band at the bottom, if there is one.
pub fn draw_zoom(frame: &mut Frame, camera: &Camera) {
    let zoom = camera.video_zoom();
    if zoom > 10 {
        ui::text(frame, &SMALL, &format!("{}.{}x", zoom / 10, zoom % 10), 146, 4, Style::Title);
    }
}

fn trouble(t: &'static Texts, e: AviError) -> &'static str {
    match e {
        AviError::Card(e) => card_trouble(t, e),
        _ => t.camera_error,
    }
}
