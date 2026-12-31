//! The screens, ported from `core/lcd.h`, the 211646's own `game.h` and `ticket.h`
//! (camera/vision211646/landscape), its title (`recovery/permanent/splash.h`), and `lcd.h` and
//! `panel.h` of printer-cam-lib: the title, the viewfinder with its two graphs, the banner of the
//! processing, the analysis. All into a 320 x 240 RGB565 picture. None of them shows the being.
use crate::collection::{Discovery, SPECIES};
use crate::glyphs::GLYPHS;
use crate::hunt::palette;
use crate::receipt::{Line, Readings, property, reading};

pub const LCD_W: usize = 320;
pub const LCD_H: usize = 240;

pub(crate) const DARK: u16 = 0x0044;
pub(crate) const GREEN: u16 = 0xbfe9;
pub(crate) const CYAN: u16 = 0x5fff;
pub(crate) const WHITE: u16 = 0xffff;

pub fn rgb565(v: u32) -> u16 {
    (((v >> 8) & 0xf800) | ((v >> 5) & 0x7e0) | ((v >> 3) & 31)) as u16
}

/// lcd.h's `box`.
pub fn fill(d: &mut [u16], x: i32, y: i32, w: i32, h: i32, ink: u16) {
    let (left, right) = (x.clamp(0, 320) as usize, (x + w).clamp(0, 320) as usize);
    if left >= right {
        return;
    }
    for j in y.clamp(0, 240) as usize..(y + h).clamp(0, 240) as usize {
        d[j * 320 + left..j * 320 + right].fill(ink);
    }
}

fn letter(d: &mut [u16], x: i32, y: i32, g: &[u8; 5], ink: u16) {
    for (i, column) in g.iter().enumerate() {
        for j in 0..7 {
            if (column >> j) & 1 != 0 {
                fill(d, x + 2 * i as i32, y + 2 * j, 2, 2, ink);
            }
        }
    }
}
fn acute(d: &mut [u16], x: i32, y: i32, ink: u16) {
    fill(d, x + 4, y - 2, 4, 1, ink);
    fill(d, x + 6, y - 3, 4, 1, ink);
}

/// 5 x 7 glyphs at twice their size, 12 pixels per character; `@` is an E with an acute accent.
pub fn label(d: &mut [u16], x: i32, y: i32, s: &str, ink: u16) {
    label_step(d, x, y, s, ink, 12);
}
/// [`label`] with another distance between characters (`label_step`).
fn label_step(d: &mut [u16], x: i32, y: i32, s: &str, ink: u16, step: i32) {
    for (n, mut c) in s.bytes().enumerate() {
        let x = x + step * n as i32;
        if c == b'\'' {
            fill(d, x + 4, y, 2, 5, ink);
        }
        if c == b'@' {
            acute(d, x, y, ink);
            c = b'E';
        }
        if (32..=90).contains(&c) {
            letter(d, x, y, &GLYPHS[c as usize - 32], ink);
        }
    }
}
/// [`label`] in the middle of the screen (`center`).
pub fn centered(d: &mut [u16], y: i32, s: &str, ink: u16) {
    label(d, 160 - 6 * s.len() as i32, y, s, ink);
}
/// ticket.h's `write_line` on the screen: [`label`] with a comma and a plus sign.
fn value(d: &mut [u16], x: i32, y: i32, s: &str, ink: u16) {
    for (n, c) in s.bytes().enumerate() {
        letter(d, x + 12 * n as i32, y, crate::receipt::glyph(c), ink);
    }
}

/// `notice`: one line on an empty screen.
pub fn notice(d: &mut [u16], s: &str) {
    d.fill(DARK);
    centered(d, 112, s, GREEN);
}

/// The outlines of the keys, 10 x 9, bit 9 on the left (`key_pixels`).
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Icon {
    Back,
    Print,
}
/// An outline at twice its size (`icon`).
fn icon(d: &mut [u16], x: i32, y: i32, key: Icon) {
    let rows: [u16; 9] = match key {
        Icon::Back => [0x040, 0x0c0, 0x1fc, 0x0c6, 0x043, 0x003, 0x006, 0x18e, 0x0fc],
        Icon::Print => [0x0fc, 0x084, 0x0fc, 0x3ff, 0x303, 0x3ff, 0x084, 0x084, 0x0fc],
    };
    for (j, row) in (0..).zip(rows) {
        for i in (0..10).filter(|i| row & (512 >> i) != 0) {
            fill(d, x + 2 * i, y + 2 * j, 2, 2, GREEN);
        }
    }
}
/// What a key does, beside its outline and next to the key itself (`action_label`).
pub(crate) fn action_label(d: &mut [u16], key: Icon, s: &str) {
    let y = if key == Icon::Back { 198 } else { 219 };
    icon(d, 295, y, key);
    label(d, 290 - 12 * s.len() as i32, y + 2, s, WHITE);
}

/// The title: runs of one ink, their length less one in the high four bits and the ink in the low
/// four. Julien Dorra's picture, made by their `web/kit/splash.cjs`.
static SPLASH: &[u8] = include_bytes!("splash.bin");
static SPLASH_INKS: [u16; 16] = [
    68, 2440, 6861, 11314, 15734, 20155, 24575, 12745, 25423, 40180, 52858, 65535, 10789, 23590,
    36360, 49129,
];
/// The title, shown while the sensor starts (`hunt_splash`).
pub fn splash(d: &mut [u16]) {
    let mut left = &mut d[..];
    for &run in SPLASH {
        let (now, after) = left.split_at_mut((1 + (run >> 4) as usize).min(left.len()));
        now.fill(SPLASH_INKS[run as usize & 15]);
        left = after;
    }
    reticle(d, 160, 174, 1, 0);
    reticle(d, 160, 174, 0, GREEN);
}
/// `processing`: over the last picture, while the photograph is developed; `dots` 1 to 3.
pub fn processing(d: &mut [u16], dots: usize, fr: bool) {
    let (a, b) = if fr { ("DISCR@TISATION", "DIMENSIONNELLE") } else { ("DIMENSION", "DISCRETIZATION") };
    let left = 160 - 6 * (b.len() as i32 + 3);
    fill(d, 0, 0, 320, 52, DARK);
    centered(d, 8, a, GREEN);
    label(d, left, 30, b, GREEN);
    label(d, left + 12 * b.len() as i32, 30, &"..."[3 - dots.min(3)..], CYAN);
}

fn reticle(d: &mut [u16], x: i32, y: i32, pad: i32, ink: u16) {
    for a in [-1, 1] {
        for b in [-1, 1] {
            let u = x + if a < 0 { -32 } else { 29 };
            let v = y + if b < 0 { -32 } else { 29 };
            fill(d, u - (if a > 0 { 10 } else { 0 }) - pad, v - pad, 13 + 2 * pad, 3 + 2 * pad, ink);
            fill(d, u - pad, v - (if b > 0 { 10 } else { 0 }) - pad, 3 + 2 * pad, 13 + 2 * pad, ink);
        }
    }
    fill(d, x - 6 - pad, y - 1 - pad, 12 + 2 * pad, 2 + 2 * pad, ink);
    fill(d, x - 1 - pad, y - 6 - pad, 2 + 2 * pad, 12 + 2 * pad, ink);
}

/// What the viewfinder shows besides the scene.
pub struct Hud<'a> {
    pub profiles: &'a Profiles,
    /// The resonance, 0 to 100.
    pub strength: u32,
    /// A presence is held: the shot can be taken.
    pub locked: bool,
    /// How long it has been held, 0 to 1000 ms.
    pub charge: u32,
    pub lamp: bool,
    pub fr: bool,
}

/// The viewfinder with its palette table.
pub struct Lcd {
    lut: [u16; 256],
}

impl Lcd {
    pub fn new() -> Self {
        let mut lut = [0u16; 256];
        for (i, v) in lut.iter_mut().enumerate() {
            *v = rgb565(palette(i as u32));
        }
        Lcd { lut }
    }

    /// game.h's `game_frame`, its drawing: `p` is the 320 x 240 luma. The reticle stays in the middle.
    pub fn draw(&self, out: &mut [u16], p: &[u8], hud: &Hud) {
        for j in 30..188 {
            let row = 320 * j..320 * j + 290;
            for (o, v) in out[row.clone()].iter_mut().zip(&p[row]) {
                *o = self.lut[*v as usize];
            }
        }
        let (fr, n) = (hud.fr, hud.strength);
        let bright = if hud.locked { GREEN } else { WHITE };
        fill(out, 0, 0, 320, 30, DARK);
        fill(out, 0, 188, 320, 52, DARK);
        let state = match (hud.locked, fr) {
            (true, true) => "PR@SENCE D@TECT@E",
            (true, false) => "PRESENCE DETECTED",
            (false, true) => "RECHERCHE",
            (false, false) => "SCANNING",
        };
        label(out, 12, 8, state, bright);
        let digit = |v: u32| b'0' + (v % 10) as u8;
        let percent = [if n == 100 { b'1' } else { b' ' }, if n >= 10 { digit(n / 10) } else { b' ' }, digit(n), b'%'];
        label(out, 262, 8, core::str::from_utf8(&percent).unwrap_or(""), bright);
        label(out, if fr { 17 } else { 35 }, 219, if fr { "R@SONANCE DIMENSIONNELLE" } else { "DIMENSIONAL RESONANCE" }, WHITE);
        reticle(out, 160, 120, 1, 0);
        reticle(out, 160, 120, 0, bright);
        if hud.lamp {
            // a bolt beside the percentage
            for i in 0..8 {
                fill(out, 243 - i / 2, 6 + i, 5, 1, 0xffe0);
                fill(out, 244 - i / 2, 13 + i, 5, 1, 0xffe0);
            }
            fill(out, 240, 12, 9, 3, 0xffe0);
        }
        self.graphs(out, hud, bright);
    }

    /// game.h's `graphs`: the columns below, the rows on the right, and the line that fills while the presence is held.
    fn graphs(&self, out: &mut [u16], hud: &Hud, bright: u16) {
        let pr = hud.profiles;
        fill(out, 290, 30, 30, 158, DARK);
        for (i, &v) in pr.cols.iter().enumerate() {
            let (x, h) = (11 + 3 * i as i32, (1 + 10 * v / pr.top[0]) as i32);
            let inside = inside(false, i);
            fill(out, x, 201 - h, 2, h * 2, if inside { bright } else { CYAN });
            if inside {
                fill(out, x, 213, 3, 2, bright);
            }
        }
        for (i, &v) in pr.rows.iter().enumerate() {
            let (y, h) = (position(true, i), (1 + 10 * v / pr.top[1]) as i32);
            let inside = inside(true, i);
            fill(out, 303 - h, y, h * 2, 2, if inside { bright } else { CYAN });
            if inside {
                fill(out, 316, y, 2, 3, bright);
            }
        }
        fill(out, 12, 26, 296, 3, 0x124b);
        fill(out, 12, 26, (296 * hud.charge / 1000) as i32, 3, if hud.locked { bright } else { CYAN });
    }
}

impl Default for Lcd {
    fn default() -> Self {
        Self::new()
    }
}

/// Where a bin of a graph is in the picture: a row (`vertical`) or a column.
fn position(vertical: bool, i: usize) -> i32 {
    let i = i as i32;
    if vertical { 31 + 3 * i } else { 2 + i * 316 / 100 }
}
/// Whether it is in the reticle's square.
fn inside(vertical: bool, i: usize) -> bool {
    (-32..32).contains(&(position(vertical, i) - if vertical { 120 } else { 160 }))
}

/// The detail along each axis of the picture, over the reticle's width: 100 columns, 52 rows. Its middle counts nine times.
pub struct Profiles {
    pub cols: [u32; 100],
    pub rows: [u32; 52],
    /// Each graph's highest bin, 96 at least.
    pub top: [u32; 2],
}

impl Profiles {
    pub const fn new() -> Self {
        Profiles { cols: [0; 100], rows: [0; 52], top: [96; 2] }
    }
    /// game.h's `profile`, twice. Returns how much the reticle's bins stand above the others, in percent, on the columns and on the rows.
    pub fn measure(&mut self, scene: &[u8]) -> (u32, u32) {
        (profile(scene, false, &mut self.cols, &mut self.top[0]), profile(scene, true, &mut self.rows, &mut self.top[1]))
    }
}

impl Default for Profiles {
    fn default() -> Self {
        Self::new()
    }
}

fn profile(scene: &[u8], vertical: bool, bins: &mut [u32], top: &mut u32) -> u32 {
    let (along, across) = if vertical { (1, 320) } else { (320, 1) };
    let (mut inner, mut count, mut outer) = (0, 0, 0);
    let n = bins.len() as u32;
    *top = 96;
    for (i, bin) in bins.iter_mut().enumerate() {
        let start = position(vertical, i) as usize * across + if vertical { 128 } else { 88 } * along;
        let mut a = 0;
        for j in 0..64 {
            let weight = if (28..36).contains(&j) { 9 } else { 1 };
            for k in 0..3 {
                let q = start + j * along + k * across;
                let dx = scene[q + 1] as i32 - scene[q - 1] as i32;
                let dy = scene[q + 320] as i32 - scene[q - 320] as i32;
                if dx.abs() + dy.abs() >= 38 {
                    a += weight;
                }
            }
        }
        *bin = a;
        *top = (*top).max(a);
        if inside(vertical, i) {
            inner += a;
            count += 1;
        } else {
            outer += a;
        }
    }
    inner * 100 / count / (outer / (n - count)).max(8)
}

/// ticket.h's `analysis`: what was caught, before it is printed or dropped.
pub fn analysis(
    d: &mut [u16],
    r: &Readings,
    pr: &Profiles,
    species: i32,
    found: Discovery,
    strength: u32,
    fr: bool,
) {
    use core::fmt::Write;
    d.fill(DARK);
    let mut s = Line::new();
    let _ = write!(s, "DID {species}");
    label_step(d, 4, 8, &s, CYAN, 11);
    let name = crate::receipt::name(species, fr);
    let pitch = if name.len() > 14 { 11 } else { 12 };
    label_step(d, 174 - name.len() as i32 * pitch / 2, 8, name, GREEN, pitch);
    s = Line::new();
    let _ = write!(s, "{strength}%");
    label(d, 317 - 12 * s.len() as i32, 8, &s, GREEN);
    fill(d, 10, 26, 300, 2, 0x126b);
    let end = [44 * r.anchor as i32 / 1000, 44 * (r.drift + 120) / 240, 44 * r.pulse as i32 / 2550, 44 * r.planes as i32 / 32];
    for (i, &end) in end.iter().enumerate() {
        let y = 35 + 31 * i as i32;
        let start = if i == 1 { 22 } else { 0 };
        label(d, 12, y, property(i, fr), WHITE);
        let s = reading(r, i, fr);
        value(d, 310 - 12 * s.len() as i32, y, &s, CYAN);
        for j in 0..44 {
            fill(d, 8 + j * 7, y + 18, 5, 4, if (j >= start) != (j >= end) { CYAN } else { 0x126b });
        }
        if i == 1 {
            fill(d, 160, y + 16, 2, 8, WHITE);
        }
    }
    for (vertical, y) in [(false, 167), (true, 194)] {
        let bins: &[u32] = if vertical { &pr.rows } else { &pr.cols };
        let n = bins.len() as i32;
        label(d, 12, y - 7, if vertical { "Y" } else { "X" }, WHITE);
        for (i, &v) in bins.iter().enumerate() {
            let x = i as i32 * 280 / n;
            let w = (i as i32 + 1) * 280 / n - x - 1;
            let h = (1 + 10 * v / pr.top[vertical as usize]) as i32;
            fill(d, 30 + x, y - h, w, h * 2, if inside(vertical, i) { GREEN } else { CYAN });
        }
    }
    let status = found.text(fr);
    if found.is_new() {
        fill(d, 8, 211, 11 * status.len() as i32 + 8, 24, GREEN);
    }
    label_step(d, 12, 216, status, if found.is_new() { DARK } else { CYAN }, 11);
    if let Some(count) = found.count() {
        s = Line::new();
        let _ = write!(s, "{count}/{SPECIES}");
        let middle = if fr { 147 } else { 160 };
        label_step(d, middle - 11 * s.len() as i32 / 2, 216, &s, WHITE, 11);
    }
    // PRINT is the lowest key on the right of the screen
    let action = if fr { "IMPRIMER" } else { "PRINT" };
    label_step(d, 278 - 11 * action.len() as i32, 216, action, GREEN, 11);
    icon(d, 292, 214, Icon::Print);
}
