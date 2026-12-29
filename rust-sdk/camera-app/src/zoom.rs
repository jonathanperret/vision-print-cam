//! The zoom's marks, on the Photo, Video and Webcam pages, and the zoom of the last two, which the sensor input does.
use crate::font::TEXT;
use crate::ui::{self, Canvas, Over, Style};
use alloc::format;
use apx::{
    camera::{Camera, ZOOM_MAX},
    println,
    time::Instant,
};

/// Between steps while UP or DOWN is held.
pub const PACE_MS: u32 = 80;

pub struct Marks {
    /// When the zoom last changed: the marks stay a moment.
    changed: Option<Instant>,
    /// Where they are, in sixteenths of a tenth of zoom: they glide after the zoom.
    at: i32,
}

impl Marks {
    pub const fn new() -> Marks {
        Marks { changed: None, at: 160 }
    }
    /// The zoom changes from `before`.
    pub fn changed(&mut self, before: u32) {
        if self.changed.is_none() {
            self.at = before as i32 * 16;
        }
        self.changed = Some(Instant::now());
    }
    /// A tenth more or less for the pictures of `Camera::poll_video`.
    pub fn video(&mut self, up: bool, camera: &mut Camera) {
        let now = camera.video_zoom();
        self.changed(now);
        let to = if up { now + 1 } else { now - 1 }.clamp(10, ZOOM_MAX);
        if to != now {
            camera.set_video_zoom(to);
            println!("camera: video zoom {}.{}", to / 10, to % 10);
        }
    }
    /// On each picture shown: whole while UP or DOWN is down (`held`) and for 0.9 s more, then fading in three steps of 0.1 s.
    pub fn show(&mut self, picture: &mut impl Over, zoom: u32, held: bool) {
        let Some(changed) = self.changed else { return };
        let ms = if held { 0 } else { changed.ms_since() };
        let fade = 3 - (ms.saturating_sub(900) / 100).min(3) as u8;
        if fade == 0 {
            self.changed = None;
            return;
        }
        let to = zoom as i32 * 16;
        self.at += (to - self.at) / 2 + (to - self.at).signum();
        draw(picture, self.at, zoom, fade);
    }
}

/// While the zoom changes: four corners round the middle, small at 1.0 and moving out as it grows, as the things in the picture
/// do, with the value under them (inside, when they are far out). `mark` places them (sixteenths of a tenth), `fade` 1 to 3 shows them.
fn draw(picture: &mut impl Over, mark: i32, zoom: u32, fade: u8) {
    let along = mark.clamp(160, ZOOM_MAX as i32 * 16) - 160;
    let range = (ZOOM_MAX as i32 - 10) * 16;
    // half the width and height of the frame
    let (w, h) = (46 + 104 * along / range, 30 + 62 * along / range);
    let (cx, cy) = (160, 120);
    let arm = 10 + 12 * along / range;
    let y = if cy + h < 180 { cy + h + 4 } else { cy + h - 26 };
    if fade == 3 {
        picture.shade(138, y as usize & !1, 44, 22);
    }
    let d = &mut ui::Faded(picture, fade);
    for sx in [-1, 1] {
        for sy in [-1, 1] {
            let (x, y) = (cx + sx * w, cy + sy * h);
            d.rect((x - sx * arm).min(x), y - 1, arm, 3, Style::Text);
            d.rect(x - 1, (y - sy * arm).min(y), 3, arm, Style::Text);
        }
    }
    let value = format!("{}.{}x", zoom / 10, zoom % 10);
    ui::centred(d, &TEXT, &value, cx, y + 1, Style::Text);
}
