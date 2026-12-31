//! Drawing on the 320 x 240 picture of colour numbers (printer-cam-lib's include/lcd.h, panel.h).
use crate::glyphs::GLYPHS;

pub const WIDTH: usize = 320;
pub const HEIGHT: usize = 240;
pub type Pixels = [u8; WIDTH * HEIGHT];

// Colour numbers: 64 greys (the screen has no more), then these.
pub const WHITE: u8 = grey(255);
pub const INK: u8 = 64;
pub const MINT: u8 = 65;
pub const CYAN: u8 = 66;
/// Eight from dark to CYAN, for a light that moves along the arrows.
pub const PULSE: u8 = 67;
pub const COLOURS: usize = 75;

pub const fn grey(luma: u8) -> u8 {
    luma >> 2
}

/// A colour as the original draws it, RGB565.
pub const fn rgb565(n: u8) -> u16 {
    const ACCENTS: [u16; COLOURS - 64] = [
        0x0044, 0xbfe9, 0x5fff, 0x02eb, 0x03af, 0x0492, 0x0556, 0x1639, 0x2efc, 0x47bf, 0x5fff,
    ];
    let n = n as u16;
    if n < 64 {
        (n >> 1) * 2049 + (n << 5)
    } else {
        ACCENTS[n as usize - 64]
    }
}
/// Its red, green and blue.
pub const fn colour(n: u8) -> [u8; 3] {
    let p = rgb565(n) as u32;
    let [r, g, b] = [
        (p >> 11) * 255 / 31,
        (p >> 5 & 63) * 255 / 63,
        (p & 31) * 255 / 31,
    ];
    [r as u8, g as u8, b as u8]
}

/// The picture as the panel takes it: column x is line 319 - x.
pub fn turn(px: &Pixels, lines: &mut Pixels) {
    // eight rows at a time: they stay in the CPU's cache
    for (y, rows) in (0..).step_by(8).zip(px.as_chunks::<{ 8 * WIDTH }>().0) {
        for (x, line) in lines
            .as_chunks_mut::<HEIGHT>()
            .0
            .iter_mut()
            .rev()
            .enumerate()
        {
            for (to, row) in line[y..y + 8].iter_mut().zip(rows.as_chunks::<WIDTH>().0) {
                *to = row[x];
            }
        }
    }
}

/// The keys as they are drawn, with their usual labels beside them.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum KeyIcon {
    Up,
    Down,
    Shutter,
    Back,
    Print,
    Mode,
    Power,
}
const ICONS: [[u16; 9]; 7] = [
    [
        0x030, 0x030, 0x078, 0x048, 0x0cc, 0x084, 0x186, 0x102, 0x1fe,
    ],
    [
        0x1fe, 0x102, 0x186, 0x084, 0x0cc, 0x048, 0x078, 0x030, 0x030,
    ],
    [
        0x078, 0x186, 0x102, 0x231, 0x279, 0x231, 0x102, 0x186, 0x078,
    ],
    [
        0x040, 0x0c0, 0x1fc, 0x0c6, 0x043, 0x003, 0x006, 0x18e, 0x0fc,
    ],
    [
        0x0fc, 0x084, 0x0fc, 0x3ff, 0x303, 0x3ff, 0x084, 0x084, 0x0fc,
    ],
    [
        0x1fe, 0x201, 0x285, 0x2cd, 0x2b5, 0x285, 0x285, 0x201, 0x1fe,
    ],
    [
        0x030, 0x030, 0x132, 0x231, 0x231, 0x201, 0x102, 0x186, 0x078,
    ],
];

/// A line of text put together with `write!`.
pub struct Line {
    bytes: [u8; 40],
    len: usize,
}
impl Line {
    pub fn new(text: core::fmt::Arguments) -> Line {
        let mut line = Line {
            bytes: [0; 40],
            len: 0,
        };
        let _ = core::fmt::write(&mut line, text);
        line
    }
    pub fn as_str(&self) -> &str {
        core::str::from_utf8(&self.bytes[..self.len]).unwrap_or("")
    }
}
impl core::fmt::Write for Line {
    fn write_str(&mut self, s: &str) -> core::fmt::Result {
        for b in s.bytes().take(self.bytes.len() - self.len) {
            self.bytes[self.len] = b;
            self.len += 1;
        }
        Ok(())
    }
}

/// The picture being drawn, and the language of its texts.
pub struct Screen<'a> {
    pub px: &'a mut Pixels,
    pub french: bool,
}

/// Columns of a text.
pub fn width(text: &str) -> i32 {
    12 * text.len() as i32
}

impl Screen<'_> {
    pub fn t(&self, french: &'static str, english: &'static str) -> &'static str {
        if self.french { french } else { english }
    }
    /// The decimal mark.
    pub fn mark(&self) -> char {
        if self.french { ',' } else { '.' }
    }
    pub fn fill(&mut self, colour: u8) {
        self.px.fill(colour);
    }
    pub fn rect(&mut self, x: i32, y: i32, w: i32, h: i32, colour: u8) {
        let across = |v: i32, most: usize| v.clamp(0, most as i32) as usize;
        let (from, to) = (across(x, WIDTH), across(x + w, WIDTH));
        for row in across(y, HEIGHT)..across(y + h, HEIGHT) {
            if from < to {
                self.px[row * WIDTH + from..row * WIDTH + to].fill(colour);
            }
        }
    }
    /// Text, all in capitals; `@` is É, `^` is È and `#` is Ç.
    pub fn label(&mut self, mut x: i32, y: i32, text: &str, colour: u8) {
        for c in text.bytes() {
            let mut letter = c.to_ascii_uppercase();
            match c {
                b'#' => {
                    self.rect(x + 4, y + 14, 4, 2, colour);
                    self.rect(x + 2, y + 16, 4, 1, colour);
                    letter = b'C';
                }
                b'\'' => self.rect(x + 4, y, 2, 5, colour),
                b'@' | b'^' => {
                    self.rect(x + 4, y - 2, 4, 1, colour);
                    self.rect(x + if c == b'@' { 6 } else { 2 }, y - 3, 4, 1, colour);
                    letter = b'E';
                }
                _ => {}
            }
            let glyph = match letter {
                b'~' => [8, 4, 8, 16, 8],
                32..=90 => GLYPHS[letter as usize - 32],
                _ => [0; 5],
            };
            for (i, column) in (0..).zip(glyph) {
                for j in (0..7).filter(|j| column >> j & 1 != 0) {
                    self.rect(x + 2 * i, y + 2 * j, 2, 2, colour);
                }
            }
            x += 12;
        }
    }
    pub fn center(&mut self, y: i32, text: &str, colour: u8) {
        self.label(160 - width(text) / 2, y, text, colour);
    }
    pub fn icon(&mut self, x: i32, y: i32, key: KeyIcon) {
        for (j, row) in (0..).zip(ICONS[key as usize]) {
            for i in (0..10).filter(|i| row & (512 >> i) != 0) {
                self.rect(x + 2 * i, y + 2 * j, 2, 2, MINT);
            }
        }
    }
    /// A key and what it does, each at its own place: BACK and PRINT on the right, as on the
    /// camera.
    pub fn action(&mut self, key: KeyIcon, text: &str) {
        let right = matches!(key, KeyIcon::Back | KeyIcon::Print);
        let y = if matches!(key, KeyIcon::Back | KeyIcon::Up) {
            198
        } else {
            219
        };
        self.icon(if right { 295 } else { 5 }, y, key);
        if key == KeyIcon::Up {
            self.icon(27, y, KeyIcon::Down);
        }
        let x = match key {
            _ if right => 290 - width(text),
            KeyIcon::Up => 53,
            _ => 31,
        };
        self.label(x, y + 2, text, WHITE);
    }
    /// One line on an empty screen.
    pub fn notice(&mut self, text: &str) {
        self.fill(INK);
        self.center(112, text, MINT);
    }
}
