//! The panorama as lines of the printer (firmware/raster.h), and how much they heat
//! (`pst_buffer_figures` of printer-cam-lib's driver).
use crate::Idle;
use crate::stitch::Panorama;

pub const HEAD_DOTS: usize = 384;
/// Lines the paper moves on after a print.
pub const FEED: u32 = 80;
const ROWS_PER_CM: u32 = 80;
/// The longest panorama, cropped the most.
pub const MAX_ROWS: u32 = 8786;

/// Lines of the print: as many as keep the proportions, even.
pub fn rows(p: &Panorama) -> u32 {
    let span = p.span();
    ((((p.length * HEAD_DOTS + span / 2) / span) + 1) & !1) as u32
}
/// Millimetres of paper.
pub fn millimetres(rows: u32, feed: u32) -> u32 {
    ((rows + feed) * 10 + ROWS_PER_CM / 2) / ROWS_PER_CM
}

/// What does not change from one line to the next.
pub struct Raster {
    pub rows: u32,
    /// The panorama's row under each dot of the head.
    pub across: [u16; HEAD_DOTS],
    tone: [u8; 256],
}

impl Raster {
    pub fn new(p: &Panorama) -> Raster {
        let h = p.span();
        Raster {
            rows: rows(p),
            across: core::array::from_fn(|k| {
                let v = (2 * k + 1) * h / (2 * HEAD_DOTS);
                (if p.dir.vertical() { h - 1 - v } else { v }) as u16
            }),
            tone: core::array::from_fn(|i| ((i as i32 - 16) * 226 / 219 + 18).clamp(18, 247) as u8),
        }
    }
    /// The panorama's column under a line.
    pub fn column(&self, p: &Panorama, row: u32) -> usize {
        (2 * row as usize + 1) * p.length / (2 * self.rows as usize)
    }
    /// A line of the photo.
    pub fn render(&self, p: &Panorama, row: u32, dots: &mut [u8; HEAD_DOTS]) {
        let (col, gain) = p.column(self.column(p, row));
        for (dot, &v) in dots.iter_mut().zip(&self.across) {
            *dot = self.tone[(col[v as usize] as i32 + gain).clamp(0, 255) as usize];
        }
    }
}

/// How much a print heats.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Figures {
    /// Dots heated, each counted once a pulse of 64 a line.
    pub heated: u32,
    /// At most 75 % of what a black print would take, in each half too if it is longer than a
    /// photo.
    pub ok: bool,
}

/// Of the lines that `row` gives.
pub fn figures(lines: u32, mut row: impl FnMut(u32, &mut [u8; HEAD_DOTS]), idle: Idle) -> Figures {
    const PASSES: u32 = 32;
    const PERCENT: u64 = 75;
    let mut dots = [255; HEAD_DOTS];
    let (mut heated, mut first) = (0u32, 0u32);
    if lines == 0 || lines > MAX_ROWS {
        return Figures::default();
    }
    for line in 0..lines {
        if line & 31 == 0 {
            idle();
        }
        row(line, &mut dots);
        let sum: u32 = dots
            .iter()
            .map(|&v| PASSES.saturating_sub((v as u32).div_ceil(8)))
            .sum();
        heated += sum;
        if line < lines / 2 {
            first += sum;
        }
    }
    let fits = |heated: u32, lines: u32| {
        heated as u64 * 100 <= PERCENT * (HEAD_DOTS as u32 * PASSES) as u64 * lines as u64
    };
    let half = lines / 2;
    let halves = lines <= 512 || (fits(first, half) && fits(heated - first, lines - half));
    Figures {
        heated,
        ok: fits(heated, lines) && halves,
    }
}
