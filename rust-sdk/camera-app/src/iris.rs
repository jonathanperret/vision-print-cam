//! The diaphragm that covers the start of a lens: six blades close over the picture on the screen, stay shut while they wait, and open on
//! the new lens's picture. As in a real one, they turn as they close and turn back as they open.
use apx::{Display, camera::Camera, time::Instant};

const WIDTH: i32 = 320;
const HEIGHT: i32 = 240;
/// From the centre to a blade's edge when nothing of the blades shows.
const OPEN: i32 = 202;
/// How far the blades turn from open to shut, 1024 to the turn.
const TURN: i32 = 200;
const CLOSING_MS: u32 = 200;
const OPENING_MS: u32 = 240;
/// The least time between two pictures: what is left goes to the sensor's start.
const STEP_MS: u32 = 25;

/// The blades' colour, V and U: one for all their shades, or rounding makes them change colour as they turn.
const BLUE: [u8; 2] = [122, 140];

/// The angle, 1024 to the turn; the result, 4096 for 1. Within 0.2 %.
fn sin(angle: i32) -> i32 {
    let a = angle & 1023;
    let half = a & 511;
    let y = half * (512 - half) >> 4; // 4096 at the top
    let y = (y * 3174 + (y * y >> 12) * 922) >> 12;
    if a < 512 { y } else { -y }
}

/// Draws the blades around an opening of `radius`, 0 when shut; what is in the opening stays.
fn draw(luma: &mut [u8], chroma: &mut [u8], radius: i32) {
    let angle = TURN * (OPEN - radius) / OPEN;
    let normals: [(i32, i32); 6] = core::array::from_fn(|k| {
        let a = angle + k as i32 * 1024 / 6;
        (sin(a + 256), sin(a))
    });
    // for each blade: its shade, and that of its edge
    let shades: [[u8; 2]; 6] = core::array::from_fn(|k| {
        // steps of 8, the screen's for red and blue: between them the tint would change
        let light = (32 + (normals[k].1 + 4096) / 200) as u8 & !7;
        [light, light + 48]
    });
    let (edge, far) = (radius << 12, (radius + 2) << 12);
    for y in 0..HEIGHT {
        let dy = y - HEIGHT / 2;
        // where the line of a blade's edge, or of the edge's other side, crosses this row
        let mut cuts = [WIDTH; 14];
        cuts[0] = 0;
        for (k, (nx, ny)) in normals.iter().enumerate() {
            for (i, line) in [edge, far].into_iter().enumerate() {
                if nx.abs() > 8 {
                    cuts[1 + 2 * k + i] = ((line - ny * dy) / nx + WIDTH / 2).clamp(0, WIDTH);
                }
            }
        }
        cuts.sort_unstable();
        for pair in cuts.windows(2) {
            let (from, to) = (pair[0], pair[1]);
            if from == to {
                continue;
            }
            let dx = (from + to) / 2 - WIDTH / 2;
            let out = normals.map(|(nx, ny)| nx * dx + ny * dy);
            // each blade lies over the one before it: the first of those the point is behind
            let colour = match (0..6).find(|&k| out[k] > edge && out[(k + 5) % 6] <= edge) {
                Some(k) => (shades[k][(out[k] < far) as usize], BLUE),
                None => continue,
            };
            let row = (y * WIDTH) as usize;
            luma[row + from as usize..row + to as usize].fill(colour.0);
            if y % 2 == 0 {
                let row = row / 2;
                for vu in chroma[row + (from as usize & !1)..row + (to as usize & !1)].chunks_exact_mut(2) {
                    vu.copy_from_slice(&colour.1);
                }
            }
        }
    }
}

/// Puts the last picture of the lens, as the screen shows it, in the display's planes.
fn copy(display: &mut Display, camera: &Camera) -> bool {
    let Some((luma, chroma)) = display.planes() else { return false };
    if let Some((from_luma, from_chroma)) = camera.zoomed() {
        luma.copy_from_slice(from_luma);
        chroma.copy_from_slice(from_chroma);
        return true;
    }
    let Some(latest) = camera.latest() else { return false };
    let step = latest.width / WIDTH as usize;
    for (to, from) in luma.chunks_exact_mut(320).zip(latest.luma.chunks_exact(latest.width).step_by(step)) {
        for (to, from) in to.iter_mut().zip(from.iter().step_by(step)) {
            *to = *from;
        }
    }
    for (to, from) in chroma.chunks_exact_mut(320).zip(latest.chroma.chunks_exact(latest.width).step_by(step)) {
        for (to, from) in to.chunks_exact_mut(2).zip(from.chunks_exact(2).step_by(step)) {
            to.copy_from_slice(from);
        }
    }
    true
}

pub struct Iris {
    from: Instant,
    drawn: Option<Instant>,
    shut: bool,
    /// The pictures of the closing, and the longest time one took.
    pub count: u32,
    pub longest: u32,
}

impl Iris {
    /// Closes over the last picture of `camera`: before it is paused.
    pub fn over_picture(display: &mut Display, camera: &Camera) -> Iris {
        if !copy(display, camera)
            && let Some((luma, chroma)) = display.planes()
        {
            // no picture yet: black
            luma.fill(0);
            chroma.fill(128);
        }
        Iris { from: Instant::now(), drawn: None, shut: false, count: 0, longest: 0 }
    }
    /// Closes over a page.
    pub fn over_page(display: &mut Display, page: &apx::Frame) -> Iris {
        display.open(page, (WIDTH / 2, HEIGHT / 2), OPEN);
        Iris { from: Instant::now(), drawn: None, shut: false, count: 0, longest: 0 }
    }

    /// The next picture of the closing blades, if they are not shut, if it is time for it and it takes less than
    /// the `left` milliseconds.
    pub fn close(&mut self, display: &mut Display, left: u32) {
        if self.shut || left < self.longest || self.drawn.is_some_and(|t| t.ms_since() < STEP_MS) {
            return;
        }
        let begun = Instant::now();
        let t = self.from.ms_since().min(CLOSING_MS) as i32;
        let radius = OPEN - OPEN * t / CLOSING_MS as i32;
        let Some((luma, chroma)) = display.planes() else { return };
        draw(luma, chroma, radius);
        self.shut = radius == 0;
        display.present_drawn();
        (self.count, self.longest) = (self.count + 1, self.longest.max(begun.ms_since()));
        self.drawn = Some(Instant::now());
    }

    /// Opens on the pictures of `camera`, which `poll` asks for the next one.
    pub fn open(self, display: &mut Display, camera: &mut Camera, poll: fn(&mut Camera) -> bool) {
        let start = Instant::now();
        loop {
            apx::service();
            poll(camera);
            let t = start.ms_since().min(OPENING_MS) as i32;
            if t == OPENING_MS as i32 || !copy(display, camera) {
                return;
            }
            let part = t * 256 / OPENING_MS as i32;
            let radius = OPEN * part * part >> 16;
            let Some((luma, chroma)) = display.planes() else { return };
            draw(luma, chroma, radius);
            display.present_drawn();
        }
    }
}

/// The brightness of the last picture, 0 to 255, from one dot in 64.
pub fn brightness(camera: &Camera) -> Option<u32> {
    let latest = camera.latest()?;
    let (sum, n) = latest.luma.iter().step_by(61).fold((0u32, 0u32), |(sum, n), &v| (sum + v as u32, n + 1));
    Some(sum / n)
}
