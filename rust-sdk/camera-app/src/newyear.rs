//! The New Year theme (Settings, "Theme"): a frame on photos, the wish under a printed photo, and on the Photo page a countdown to midnight, then
//! fireworks. The colours of its menus are in [`crate::theme`].
use crate::font::{BIG, HUGE, SMALL, TEXT};
use crate::horloge;
use crate::settings::Settings;
use crate::ui::{self, Canvas, Planes, Style};
use alloc::{format, string::String, vec, vec::Vec};
use apx::{
    clock::{self, DateTime},
    printer::Page,
    println,
    sound::{self, Note, Tone, Wave, note},
    time::Instant,
};

/// Sixteen directions: cosine and sine, times 256.
const TURN: [(i32, i32); 16] = [
    (256, 0), (237, 98), (181, 181), (98, 237), (0, 256), (-98, 237), (-181, 181), (-237, 98),
    (-256, 0), (-237, -98), (-181, -181), (-98, -237), (0, -256), (98, -237), (181, -181), (237, -98),
];
const COLOURS: [Style; 4] = [Style::Title, Style::Bad, Style::Good, Style::Text];

/// A firework of radius `r`, still: its rays, every other one shorter, with a spark at the end of the long ones. `put` gets places from its middle.
pub fn burst(r: i32, mut put: impl FnMut(i32, i32)) {
    for (i, (c, s)) in TURN.into_iter().enumerate() {
        let far = if i % 2 == 0 { r } else { r * 2 / 3 };
        for at in r / 3..=far {
            put(at * c / 256, at * s / 256);
        }
        if i % 2 == 0 {
            for (dx, dy) in [(-1, 0), (1, 0), (0, -1), (0, 1)] {
                put(far * c / 256 + dx, far * s / 256 + dy);
            }
        }
    }
}

fn disc(d: &mut dyn Canvas, x: i32, y: i32, r: i32, style: Style) {
    for dy in -r..=r {
        let half = (0..=r).rev().find(|dx| dx * dx + dy * dy <= r * r + r / 2).unwrap_or(0);
        d.rect(x - half, y + dy, 2 * half + 1, 1, style);
    }
}

/// The frame of a picture of 320 x 240, `scale` times that size: a gold line hung with lights, a firework in each corner. Each is edged
/// with dark, to show on a light picture and on paper.
pub fn frame(d: &mut dyn Canvas, scale: i32) {
    let k = scale;
    for (style, inset, thick) in [(Style::Selected, 5, 4), (Style::Title, 6, 2)] {
        let (w, h) = (320 - 2 * inset, 240 - 2 * inset);
        for (x, y, w, h) in [(inset, inset, w, thick), (inset, 240 - inset - thick, w, thick), (inset, inset, thick, h), (320 - inset - thick, inset, thick, h)] {
            d.rect(k * x, k * y, k * w, k * h, style);
        }
    }
    let lights = (0..13).flat_map(|i| [(40 + 20 * i, 7), (40 + 20 * i, 233)]).chain((0..9).flat_map(|i| [(7, 40 + 20 * i), (313, 40 + 20 * i)]));
    for (i, (x, y)) in lights.enumerate() {
        disc(d, k * x, k * y, 4 * k, Style::Selected);
        disc(d, k * x, k * y, 3 * k, COLOURS[(i / 2 + i % 2) % 4]);
    }
    for (x, y, colour) in [(19, 19, 1), (301, 19, 2), (19, 221, 2), (301, 221, 1)] {
        burst(16 * k, |dx, dy| d.rect(k * x + dx - k, k * y + dy - k, 2 * k + 1, 2 * k + 1, Style::Selected));
        burst(16 * k, |dx, dy| d.rect(k * x + dx, k * y + dy, k, k, COLOURS[colour]));
    }
}

/// The live picture's [`frame`], worked out once: drawn afresh on every picture it takes longer than the time to spare between two.
pub struct Hung {
    /// Runs of one colour: where, how long, and which style, in [`Hung::run`]'s bits. For the brightness, then for the colour, in pairs of bytes.
    luma: Vec<u32>,
    chroma: Vec<u32>,
}

/// Some rows of the picture, from `top` on: at each dot, and at each pair of bytes of colour, the last style drawn there and one, or 0.
struct Band {
    top: i32,
    luma: Vec<u8>,
    chroma: Vec<u8>,
}
/// Rows in a [`Band`].
const BAND: i32 = 48;

impl Canvas for Band {
    fn dot(&mut self, x: i32, y: i32, s: Style, _: u8) {
        self.rect(x, y, 1, 1, s);
    }
    fn rect(&mut self, x: i32, y: i32, w: i32, h: i32, s: Style) {
        for y in (y - self.top).max(0)..(y - self.top + h).min(BAND) {
            for x in x.max(0)..(x + w).min(320) {
                self.luma[(y * 320 + x) as usize] = s as u8 + 1;
                self.chroma[(y / 2 * 160 + x / 2) as usize] = s as u8 + 1;
            }
        }
    }
}

impl Hung {
    pub fn new() -> Hung {
        let mut hung = Hung { luma: Vec::new(), chroma: Vec::new() };
        let mut band = Band { top: 0, luma: vec![0; 320 * BAND as usize], chroma: vec![0; 80 * BAND as usize] };
        while band.top < 240 {
            apx::service();
            band.luma.fill(0);
            band.chroma.fill(0);
            frame(&mut band, 1);
            Self::runs(&band.luma, 320, band.top as usize * 320, &mut hung.luma);
            Self::runs(&band.chroma, 160, band.top as usize * 80, &mut hung.chroma);
            band.top += BAND;
        }
        hung.luma.shrink_to_fit();
        hung.chroma.shrink_to_fit();
        hung
    }
    /// Adds the runs of these rows, `width` long, the first of them `from` on in the picture.
    fn runs(rows: &[u8], width: usize, from: usize, to: &mut Vec<u32>) {
        for (n, row) in rows.chunks_exact(width).enumerate() {
            let mut x = 0;
            for run in row.chunk_by(|a, b| a == b) {
                if run[0] != 0 {
                    to.push(((from + n * width + x) as u32) << 12 | (run.len() as u32) << 3 | (run[0] - 1) as u32);
                }
                x += run.len();
            }
        }
    }
    /// Where a run starts, its length and its style's number.
    fn run(run: u32) -> (usize, usize, usize) {
        ((run >> 12) as usize, (run >> 3 & 511) as usize, (run & 7) as usize)
    }
    pub fn draw(&self, d: &mut Planes<'_>) {
        let yuv = Style::ALL.map(|s| (s as usize, s.yuv()));
        let mut colours = [(0, 0, 0); 8];
        yuv.into_iter().for_each(|(n, c)| colours[n] = c);
        for &run in &self.luma {
            let (at, long, style) = Self::run(run);
            for v in &mut d.0[at..at + long] {
                *v = colours[style].0;
            }
        }
        for &run in &self.chroma {
            let (at, long, style) = Self::run(run);
            let (_, u, v) = colours[style];
            for pair in d.1[2 * at..2 * (at + long)].chunks_exact_mut(2) {
                (pair[0], pair[1]) = (v, u);
            }
        }
    }
}

/// The wish with the year it is for: the next one from July on. Without a year if the clock is not set.
fn wish(s: &Settings, t: Option<DateTime>) -> String {
    let happy = s.lang.text().happy;
    match t {
        Some(t) => format!("{happy} {}", t.year + (t.month >= 7) as u16),
        None => format!("{happy} !"),
    }
}

/// The printed page as the photo on it is looked at, 512 x 384. Text is half as large again as on the screen.
struct Paper<'a>(&'a mut Page);

impl Paper<'_> {
    fn set(&mut self, x: i32, y: i32, grey: u8) {
        self.0.set(383 - y, x, grey);
    }
}
impl Canvas for Paper<'_> {
    fn dot(&mut self, x: i32, y: i32, _: Style, cover: u8) {
        for py in y * 3 / 2..(y + 1) * 3 / 2 {
            for px in x * 3 / 2..(x + 1) * 3 / 2 {
                self.set(px, py, 255 - 85 * cover);
            }
        }
    }
}

/// Makes the photo on the page smaller, whole, and writes the wish below it, with the day and time it was `taken`.
pub fn footer(page: &mut Page, s: &Settings, taken: Option<DateTime>) {
    const LINES: usize = 512;
    const DOTS: usize = 384;
    const W: usize = 424;
    const H: usize = 318;
    const LEFT: usize = (LINES - W) / 2;
    const TOP: usize = 4;
    if page.lines() != LINES {
        return;
    }
    // where each column comes from, and how much of the next one it takes, of 256
    let from: [(u16, u16); W] = core::array::from_fn(|x| {
        let at = x * LINES * 256 / W;
        ((at >> 8) as u16, (at & 255) as u16)
    });
    let rows = page.rows_mut();
    // In place, by slices: a pixel at a time through the page this took over a second on the camera, near the watchdog's time.
    // The small photo's rows go to the top first: what is read is never above what is written.
    for y in 0..H {
        if y % 32 == 0 {
            apx::service();
        }
        let at = y * DOTS * 256 / H;
        let (y0, fy) = (at >> 8, (at & 255) as u32);
        let mut line = [0; W];
        let (above, below) = rows[y0 * LINES..][..2 * LINES].split_at(LINES);
        for (out, &(x, fx)) in line.iter_mut().zip(&from) {
            let (x, fx) = (x as usize, fx as u32);
            let mix = |r: &[u8]| r[x] as u32 * (256 - fx) + r[(x + 1).min(LINES - 1)] as u32 * fx;
            *out = ((mix(above) * (256 - fy) + mix(below) * fy + 32768) >> 16) as u8;
        }
        rows[y * LINES..][..W].copy_from_slice(&line);
    }
    // then to their places, the last first
    for y in (0..H).rev() {
        rows.copy_within(y * LINES..y * LINES + W, (y + TOP) * LINES + LEFT);
    }
    for (y, row) in rows.chunks_exact_mut(LINES).enumerate() {
        if (TOP..TOP + H).contains(&y) {
            row[..LEFT].fill(255);
            row[LEFT + W..].fill(255);
        } else {
            row.fill(255);
        }
    }
    apx::service();
    let p = &mut Paper(page);
    for (x, y, r) in [(22, 40, 17), (18, 128, 11), (24, 210, 17), (20, 292, 13), (490, 64, 13), (488, 150, 17), (494, 236, 11), (490, 300, 17)] {
        burst(r, |dx, dy| {
            p.set(x + dx, y + dy, 0);
            p.set(x + dx + 1, y + dy, 0);
        });
    }
    // 512 x 384 is 341 x 256 here
    ui::centred(p, &BIG, &wish(s, taken.or_else(clock::now)), 170, 216, Style::Text);
    if let Some(t) = taken {
        let line = format!("{} {:02}:{:02}", horloge::date_line(s.lang, t), t.hour, t.minute);
        ui::centred(p, &SMALL, &line, 170, 240, Style::Text);
    }
}

/// How long the fireworks last, and from when before midnight the camera stays on.
const SHOW_S: u32 = 60;
const STAY_S: u32 = 300;
/// A firework starts this often and lasts this long.
const EVERY_MS: u32 = 450;
const LASTS_MS: u32 = 1500;
/// The voices of [`apx::sound`] that the shutter and the keys leave free.
const TUNE_VOICE: usize = 2;
const BANG_VOICE: usize = 3;

/// "Auld Lang Syne", its first verse.
const TUNE: &[Note] = &[
    note(523, 420), note(698, 630), note(698, 210), note(698, 420), note(880, 420), note(784, 630), note(698, 210), note(784, 420), note(880, 420),
    note(698, 630), note(698, 210), note(880, 420), note(1047, 420), note(1175, 1260), note(1175, 420), note(1047, 630), note(880, 210), note(880, 420), note(698, 420),
    note(784, 630), note(698, 210), note(784, 420), note(880, 420), note(698, 630), note(587, 210), note(587, 420), note(523, 420), note(698, 1260),
];

/// Where the clock is about midnight.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Near {
    /// 31 December: seconds left.
    Before(u32),
    /// The first minute of the year.
    After,
}

#[derive(Default)]
pub struct Countdown {
    /// The clock as last read, and when.
    seen: Option<(u32, Instant)>,
    /// When it was last asked, set or not.
    asked: Option<Instant>,
    /// The last second that was sounded.
    ticked: u32,
    /// Since when the fireworks run, and the last one heard.
    show: Option<Instant>,
    bang: u32,
}

impl Countdown {
    fn near(&self) -> Option<Near> {
        let (at, since) = self.seen?;
        let now = at + since.ms_since() / 1000;
        let (t, second) = (DateTime::from_seconds(now), now % 86_400);
        match (t.month, t.day) {
            (12, 31) => Some(Near::Before(86_400 - second)),
            (1, 1) if second < SHOW_S => Some(Near::After),
            _ => None,
        }
    }

    /// Follows the clock, and sounds. Whether the camera is to stay on.
    pub fn watch(&mut self) -> bool {
        if self.asked.is_none_or(|a| a.ms_since() >= 250) {
            self.asked = Some(Instant::now());
            self.seen = clock::now().map(|t| (t.seconds(), Instant::now()));
        }
        let near = self.near();
        match near {
            Some(Near::Before(left)) => {
                self.show = None;
                if left <= 10 && left != self.ticked {
                    println!("camera: new year in {left}");
                    sound::play(TUNE_VOICE, Tone::new(Wave::Triangle, 880, 120));
                }
                self.ticked = left;
            }
            Some(Near::After) => {
                if self.show.is_none() {
                    println!("camera: happy new year");
                    self.show = Some(Instant::now());
                    self.bang = 0;
                    sound::melody(TUNE_VOICE, TUNE, Wave::Triangle, 230);
                }
                let n = self.show.map_or(0, |s| s.ms_since() / EVERY_MS);
                if n != self.bang {
                    self.bang = n;
                    if n % 3 == 0 {
                        sound::play(BANG_VOICE, Tone::new(Wave::Noise, 2400, 350).slide_to(300).volume(70));
                    }
                }
            }
            None => self.show = None,
        }
        matches!(near, Some(Near::After)) || matches!(near, Some(Near::Before(left)) if left <= STAY_S)
    }

    /// Over the live picture, under the status bar; no photo has it.
    pub fn draw(&self, d: &mut Planes<'_>, s: &Settings) {
        match self.near() {
            Some(Near::Before(left @ 1..=10)) => {
                let text = format!("{left}");
                // dark around it, for a light picture
                let (x, y) = (160 - ui::width(&HUGE, &text) / 2, 76);
                for (dx, dy) in [(-2, 0), (2, 0), (0, -2), (0, 2)] {
                    ui::text(d, &HUGE, &text, x + dx, y + dy, Style::Selected);
                }
                ui::text(d, &HUGE, &text, x, y, Style::Title);
            }
            Some(Near::Before(left)) => {
                let (h, m, sec) = (left / 3600, left / 60 % 60, left % 60);
                let text = if h > 0 { format!("{h}:{m:02}:{sec:02}") } else { format!("{m}:{sec:02}") };
                d.shade(114, 26, 92, 22);
                ui::centred(d, &TEXT, &text, 160, 27, Style::Title);
            }
            Some(Near::After) => {
                let ms = self.show.map_or(0, |s| s.ms_since());
                let last = ms / EVERY_MS;
                for n in last.saturating_sub(LASTS_MS / EVERY_MS)..=last {
                    let age = ms - n * EVERY_MS;
                    if age < LASTS_MS {
                        firework(d, n as i32, age as i32);
                    }
                }
                d.shade(20, 26, 280, 26);
                ui::centred(d, &BIG, &wish(s, clock::now()), 160, 27, Style::Title);
            }
            None => {}
        }
    }
}

/// The `n`th firework, `age` ms after it burst: its sparks fly out, slower and slower, then fall and shrink.
fn firework(d: &mut Planes<'_>, n: i32, age: i32) {
    let (x, y) = (40 + n * 89 % 240, 80 + n * 47 % 90);
    let left = LASTS_MS as i32 - age;
    let out = 256 - left * left / 256 * 256 / (LASTS_MS as i32 * LASTS_MS as i32 / 256);
    let fall = age * age / 60_000;
    let size = if left > 700 { 3 } else if left > 300 { 2 } else { 1 };
    for (i, (c, s)) in TURN.into_iter().enumerate() {
        for (ring, colour) in [(56, n), (32, n + 1)] {
            let r = (ring - i as i32 % 2 * 8) * out / 256;
            d.rect(x + r * c / 256, y + r * s / 256 + fall, size, size, COLOURS[colour as usize % 4]);
        }
    }
}
