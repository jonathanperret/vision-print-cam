//! What the screens are drawn with (`lcd.h` and `panel.h` of printer-cam-lib): a picture of 320 x
//! 240 colour numbers, boxes, the 5 x 7 letters at twice their size, and the outlines of the
//! camera's keys.
use crate::glyphs::GLYPHS;
use core::fmt;

pub const WIDTH: usize = 320;
pub const HEIGHT: usize = 240;
/// A colour number a pixel: 0 to 255 a grey, then the three below.
pub type Screen = [u16; WIDTH * HEIGHT];
pub const WHITE: u16 = 255;
pub const INK: u16 = 256;
pub const MINT: u16 = 257;
pub const CYAN: u16 = 258;
const COLOURS: usize = 259;

/// The 16-bit colour (RGB565) that the original gives a colour number.
pub const fn rgb565(colour: u16) -> u16 {
    match colour {
        INK => 0x0044,
        MINT => 0xbfe9,
        CYAN => 0x5fff,
        grey => (grey >> 3) * 2049 + ((grey >> 2) << 5),
    }
}

/// A byte for each of those 16-bit colours: 64 greys, then INK, MINT and CYAN.
const fn byte(colour: u16) -> u8 {
    (if colour < INK {
        colour >> 2
    } else {
        64 + colour - INK
    }) as u8
}
/// How many bytes [`byte`] gives. None is 255, which the screen's hardware takes for a run.
pub const BYTES: usize = 67;
/// The 16-bit colour of each.
pub static PALETTE: [u16; BYTES] = {
    let mut palette = [0; BYTES];
    let mut n = 0;
    while n < COLOURS as u16 {
        palette[byte(n) as usize] = rgb565(n);
        n += 1;
    }
    palette
};

/// The picture as the display takes colour numbers: a byte of [`PALETTE`] a pixel, turned, column x
/// being the 240 bytes of line 319 - x. In blocks of 16 rows, for the cache.
pub fn turned(from: &Screen, to: &mut [u8]) {
    let lines = to.as_chunks_mut::<HEIGHT>().0;
    for (n, rows) in from.as_chunks::<{ 16 * WIDTH }>().0.iter().enumerate() {
        for (x, line) in lines.iter_mut().rev().enumerate() {
            let line = &mut line.as_chunks_mut::<16>().0[n];
            for (out, row) in line.iter_mut().zip(rows.as_chunks::<WIDTH>().0) {
                *out = byte(row[x]);
            }
        }
    }
}

/// Each colour's luma, red and blue, 10 bits each, so that four can be added at once.
static COMPONENTS: [u32; COLOURS] = {
    let mut table = [0; COLOURS];
    let mut n = 0;
    while n < COLOURS {
        let p = rgb565(n as u16) as u32;
        let (r, g, b) = (
            (p >> 11) * 255 / 31,
            ((p >> 5) & 63) * 255 / 63,
            (p & 31) * 255 / 31,
        );
        let luma = (77 * r + 150 * g + 29 * b + 128) >> 8;
        table[n] = luma | r << 10 | b << 20;
        n += 1;
    }
    table
};

/// The picture as NV21: a plane of luma, then V and U for each 2 x 2 pixels.
pub fn planes(
    from: &Screen,
    luma: &mut [u8; WIDTH * HEIGHT],
    chroma: &mut [u8; WIDTH * HEIGHT / 2],
) {
    let rows = from
        .as_chunks::<{ 2 * WIDTH }>()
        .0
        .iter()
        .zip(luma.as_chunks_mut::<{ 2 * WIDTH }>().0);
    for ((colours, luma), chroma) in rows.zip(chroma.as_chunks_mut::<WIDTH>().0) {
        for x in (0..WIDTH).step_by(2) {
            let at = [x, x + 1, WIDTH + x, WIDTH + x + 1];
            let mut sum = 0;
            for at in at {
                let c = COMPONENTS[colours[at] as usize];
                luma[at] = c as u8;
                sum += c;
            }
            let (light, red, blue) = (
                (sum & 1023) as i32,
                (sum >> 10 & 1023) as i32,
                (sum >> 20) as i32,
            );
            chroma[x] = (128 + (red - light) * 182 / 1024) as u8;
            chroma[x + 1] = (128 + (blue - light) * 144 / 1024) as u8;
        }
    }
}

/// A filled box; what lies outside of the screen is left out.
pub fn fill(d: &mut Screen, x: i32, y: i32, w: i32, h: i32, colour: u16) {
    let across = |v: i32| v.clamp(0, WIDTH as i32) as usize;
    let down = |v: i32| v.clamp(0, HEIGHT as i32) as usize;
    for y in down(y)..down(y + h) {
        d[y * WIDTH + across(x)..y * WIDTH + across(x + w).max(across(x))].fill(colour);
    }
}

/// Text, 12 pixels a letter. `@` is an E acute, `^` an E grave, `#` a C cedilla.
pub fn label(d: &mut Screen, x: i32, y: i32, text: &str, colour: u16) {
    for (x, c) in (x..).step_by(12).zip(text.bytes()) {
        let c = match c {
            b'#' => {
                fill(d, x + 4, y + 14, 4, 2, colour);
                fill(d, x + 2, y + 16, 4, 1, colour);
                b'C'
            }
            b'\'' => {
                fill(d, x + 4, y, 2, 5, colour);
                c
            }
            b'@' | b'^' => {
                fill(d, x + 4, y - 2, 4, 1, colour);
                fill(d, x + if c == b'@' { 6 } else { 2 }, y - 3, 4, 1, colour);
                b'E'
            }
            _ => c,
        };
        let Some(glyph) = c.checked_sub(32).and_then(|n| GLYPHS.get(n as usize)) else {
            continue;
        };
        for (x, column) in (x..).step_by(2).zip(glyph) {
            for row in (0..7).filter(|row| column >> row & 1 != 0) {
                fill(d, x, y + 2 * row, 2, 2, colour);
            }
        }
    }
}
pub fn center(d: &mut Screen, y: i32, text: &str, colour: u16) {
    label(d, 160 - 6 * text.len() as i32, y, text, colour);
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Icon {
    Up,
    Down,
    Shutter,
    Back,
    Print,
    Power,
}
impl Icon {
    /// Rows of 10 dots, the leftmost in bit 9.
    fn rows(self) -> [u16; 9] {
        match self {
            Icon::Up => [
                0x030, 0x030, 0x078, 0x048, 0x0cc, 0x084, 0x186, 0x102, 0x1fe,
            ],
            Icon::Down => [
                0x1fe, 0x102, 0x186, 0x084, 0x0cc, 0x048, 0x078, 0x030, 0x030,
            ],
            Icon::Shutter => [
                0x078, 0x186, 0x102, 0x231, 0x279, 0x231, 0x102, 0x186, 0x078,
            ],
            Icon::Back => [
                0x040, 0x0c0, 0x1fc, 0x0c6, 0x043, 0x003, 0x006, 0x18e, 0x0fc,
            ],
            Icon::Print => [
                0x0fc, 0x084, 0x0fc, 0x3ff, 0x303, 0x3ff, 0x084, 0x084, 0x0fc,
            ],
            Icon::Power => [
                0x030, 0x030, 0x132, 0x231, 0x231, 0x201, 0x102, 0x186, 0x078,
            ],
        }
    }
}
pub fn icon(d: &mut Screen, x: i32, y: i32, key: Icon) {
    for (y, row) in (y..).step_by(2).zip(key.rows()) {
        for n in (0..10).filter(|n| row & 512 >> n != 0) {
            fill(d, x + 2 * n, y, 2, 2, MINT);
        }
    }
}
/// What a key does, in the corner of the screen nearest to it. UP stands for DOWN too.
pub fn action(d: &mut Screen, key: Icon, text: &str) {
    let y = if matches!(key, Icon::Back | Icon::Up) {
        198
    } else {
        219
    };
    let x = if matches!(key, Icon::Back | Icon::Print) {
        icon(d, 295, y, key);
        290 - 12 * text.len() as i32
    } else {
        icon(d, 5, y, key);
        if key == Icon::Up {
            icon(d, 27, y, Icon::Down);
            53
        } else {
            31
        }
    };
    label(d, x, y + 2, text, WHITE);
}

/// A line of text made with `write!`; what is too long is cut.
#[derive(Default)]
pub struct Line {
    bytes: [u8; 32],
    len: usize,
}
impl Line {
    pub fn of(text: fmt::Arguments) -> Line {
        let mut line = Line::default();
        // (never fails: write_str does not)
        let _ = fmt::write(&mut line, text);
        line
    }
}
impl fmt::Write for Line {
    fn write_str(&mut self, s: &str) -> fmt::Result {
        for b in s.bytes().filter(u8::is_ascii) {
            if let Some(place) = self.bytes.get_mut(self.len) {
                *place = b;
                self.len += 1;
            }
        }
        Ok(())
    }
}
impl core::ops::Deref for Line {
    type Target = str;
    fn deref(&self) -> &str {
        str::from_utf8(&self.bytes[..self.len]).unwrap_or("")
    }
}
