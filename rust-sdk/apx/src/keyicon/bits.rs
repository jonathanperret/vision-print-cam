//! The keys' symbols as the camera has them, each cut out of a round disc like the key: BACK the arrow curving back, PRINT the
//! printer, SHUTTER the camera, UP and DOWN hollow triangles, M the letter, POWER the power sign. Drawn by us as vectors and reduced
//! to four levels a pixel, two sizes. The same pictures give 1 bit (levels 2 and 3 lit) for paper and palettes without room.
//!
//! This file needs nothing but `core`, so that a program's hardware-free crate (which also builds on the host) can include it
//! with `#[path]`. A program that draws with embedded-graphics has the helpers of `apx::keyicon`.
//!
//! In a line of text a key is one character, its marker: `"📷 save   ⎙ print"`. [`layout`] splits such a line into runs of
//! text and keys for the program's own way of drawing letters, and [`width`] measures it.
//!
//! The data is made by a script from the vectors (not kept here): change it there.

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Icon {
    Back,
    Print,
    Shutter,
    Up,
    Down,
    M,
    Power,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum IconSize {
    /// 15 x 15: in a line of 6x10 up to 9x15 letters. Lines with icons want to be 16 pixels apart.
    Small,
    /// 21 x 21: with 10x20 letters, or by itself.
    Large,
}

impl IconSize {
    pub const fn side(self) -> i32 {
        match self {
            IconSize::Small => 15,
            IconSize::Large => 21,
        }
    }
    /// The room an icon takes in a line: itself and a pixel, so that two in a row stay apart.
    pub const fn advance(self) -> i32 {
        self.side() + 1
    }
}

impl Icon {
    pub const ALL: [Icon; 7] = [Icon::Back, Icon::Print, Icon::Shutter, Icon::Up, Icon::Down, Icon::M, Icon::Power];

    /// The character that stands for this key in a line of text.
    pub const fn marker(self) -> char {
        match self {
            Icon::Back => '↩',
            Icon::Print => '⎙',
            Icon::Shutter => '📷',
            Icon::Up => '△',
            Icon::Down => '▽',
            Icon::M => 'Ⓜ',
            Icon::Power => '⏻',
        }
    }

    pub fn from_marker(c: char) -> Option<Icon> {
        Icon::ALL.into_iter().find(|i| i.marker() == c)
    }

    /// One row of the picture, 2 bits a pixel, the leftmost lowest.
    fn row(self, size: IconSize, y: usize) -> u64 {
        match size {
            IconSize::Small => SMALL[self as usize][y] as u64,
            IconSize::Large => LARGE[self as usize][y],
        }
    }

    /// The 1-bit picture: one word per row, top first, bit 0 the leftmost pixel.
    pub const fn rows(self, size: IconSize) -> &'static [u32] {
        match size {
            IconSize::Small => &ONE_BIT_SMALL[self as usize],
            IconSize::Large => &ONE_BIT_LARGE[self as usize],
        }
    }

    /// Calls `pixel` with the level, 1 to 3, of every pixel of the icon whose top left is at (x, y) that has one: 3 is the icon's
    /// colour, 1 and 2 are a third and two thirds of the way to it from what lies behind.
    pub fn shades(self, size: IconSize, x: i32, y: i32, mut pixel: impl FnMut(i32, i32, u8)) {
        for j in 0..size.side() {
            let mut row = self.row(size, j as usize);
            let mut i = 0;
            while row != 0 {
                if row & 3 != 0 {
                    pixel(x + i, y + j, (row & 3) as u8);
                }
                row >>= 2;
                i += 1;
            }
        }
    }

    /// For drawing over a picture, the symbol solid on the disc instead of cut out of it: calls `pixel(x, y, cover, light)` for every
    /// pixel of the disc. `cover` (1 to 3) is how much of the pixel the disc takes; of those thirds `light` (0 to `cover`) are the
    /// disc's colour and the rest the symbol's. Over what lies behind: `(behind * (3 - cover) + disc * light + symbol * (cover - light)) / 3`.
    pub fn pixels(self, size: IconSize, x: i32, y: i32, mut pixel: impl FnMut(i32, i32, u8, u8)) {
        for j in 0..size.side() {
            let mut cover = match size {
                IconSize::Small => SMALL_DISC[j as usize] as u64,
                IconSize::Large => LARGE_DISC[j as usize],
            };
            let mut light = self.row(size, j as usize);
            let mut i = 0;
            while cover != 0 {
                if cover & 3 != 0 {
                    pixel(x + i, y + j, (cover & 3) as u8, (light & 3) as u8);
                }
                cover >>= 2;
                light >>= 2;
                i += 1;
            }
        }
    }

    /// The same in 1 bit: calls `dot` for every lit pixel.
    pub fn dots(self, size: IconSize, x: i32, y: i32, mut dot: impl FnMut(i32, i32)) {
        self.shades(size, x, y, |x, y, level| {
            if level >= 2 {
                dot(x, y)
            }
        });
    }
}

/// The top of an icon centred on a line of letters `height` pixels high whose top is `text_top`.
pub const fn top(text_top: i32, height: i32, size: IconSize) -> i32 {
    text_top + (height - size.side()).div_euclid(2)
}

/// A part of a line: letters starting at x, or a key's icon whose left edge is x.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Piece<'a> {
    Text(&'a str, i32),
    Key(Icon, i32),
}

/// Splits `s`, set from `x` in letters `advance` pixels apart, into its pieces, left to right. Returns where the line ends.
pub fn layout<'a>(s: &'a str, mut x: i32, advance: i32, size: IconSize, mut piece: impl FnMut(Piece<'a>)) -> i32 {
    let (mut start, mut letters) = (0, 0);
    for (at, c) in s.char_indices() {
        match Icon::from_marker(c) {
            Some(icon) => {
                if at > start {
                    piece(Piece::Text(&s[start..at], x));
                    x += letters * advance;
                }
                piece(Piece::Key(icon, x));
                x += size.advance();
                (start, letters) = (at + c.len_utf8(), 0);
            }
            None => letters += 1,
        }
    }
    if s.len() > start {
        piece(Piece::Text(&s[start..], x));
        x += letters * advance;
    }
    x
}

/// The width of such a line.
pub fn width(s: &str, advance: i32, size: IconSize) -> i32 {
    layout(s, 0, advance, size, |_| {})
}

/// Levels 2 and 3 of a row.
const fn lit(row: u64) -> u32 {
    let (mut bits, mut x) = (0, 0);
    while x < 32 {
        bits |= ((row >> (2 * x + 1)) as u32 & 1) << x;
        x += 1;
    }
    bits
}

const fn one_bit(pictures: [[u32; 15]; 7]) -> [[u32; 15]; 7] {
    let (mut out, mut i) = ([[0; 15]; 7], 0);
    while i < 7 * 15 {
        out[i / 15][i % 15] = lit(pictures[i / 15][i % 15] as u64);
        i += 1;
    }
    out
}

const fn one_bit_large(pictures: [[u64; 21]; 7]) -> [[u32; 21]; 7] {
    let (mut out, mut i) = ([[0; 21]; 7], 0);
    while i < 7 * 21 {
        out[i / 21][i % 21] = lit(pictures[i / 21][i % 21]);
        i += 1;
    }
    out
}

// Only linked into a program that asks for rows().
static ONE_BIT_SMALL: [[u32; 15]; 7] = one_bit(SMALL);
static ONE_BIT_LARGE: [[u32; 21]; 7] = one_bit_large(LARGE);

/// [15 rows][Icon] of 2 bits a pixel, the leftmost lowest.
const SMALL: [[u32; 15]; 7] = [
    // Back
    [
        0x001bf900,
        0x00bfff80,
        0x03ffc7f0,
        0x0bffc1f8,
        0x1f00007d,
        0x2d00001e,
        0x3c3ff07f,
        0x3cfff1ff,
        0x3cfff7ff,
        0x2c7ffffe,
        0x1d1ffffd,
        0x0b4000f8,
        0x03fffff0,
        0x00bfff80,
        0x001bf900,
    ],
    // Print
    [
        0x001bf900,
        0x00bfff80,
        0x03c000f0,
        0x0bcffcf8,
        0x1fcffcfd,
        0x2c00000e,
        0x3cffffcf,
        0x3cc000cf,
        0x3ccffccf,
        0x2c0ffc0e,
        0x1fcffcfd,
        0x0bc000f8,
        0x03fffff0,
        0x00bfff80,
        0x001bf900,
    ],
    // Shutter
    [
        0x001bf900,
        0x00bfff80,
        0x03fffff0,
        0x0bf003f8,
        0x1fcffcfd,
        0x2c00000e,
        0x3cfd1fcf,
        0x3cf7f7cf,
        0x3cf3f3cf,
        0x2cf7f7ce,
        0x1cfd1fcd,
        0x08000008,
        0x03fffff0,
        0x00bfff80,
        0x001bf900,
    ],
    // Up
    [
        0x001bf900,
        0x00bfff80,
        0x03fffff0,
        0x0bff3ff8,
        0x1ffd1ffd,
        0x2ffc8ffe,
        0x3ff4c7ff,
        0x3ff3f3ff,
        0x3fd3f1ff,
        0x2fcffcfe,
        0x1f00003d,
        0x0bfffff8,
        0x03fffff0,
        0x00bfff80,
        0x001bf900,
    ],
    // Down
    [
        0x001bf900,
        0x00bfff80,
        0x03fffff0,
        0x0bfffff8,
        0x1ffffffd,
        0x2f00003e,
        0x3fcffcff,
        0x3fd3f1ff,
        0x3ff3f3ff,
        0x2ff4c7fe,
        0x1ffc8ffd,
        0x0bfd1ff8,
        0x03ff3ff0,
        0x00bfff80,
        0x001bf900,
    ],
    // M
    [
        0x001bf900,
        0x00bfff80,
        0x03fffff0,
        0x0b0ffc38,
        0x1f07f43d,
        0x2f13f13e,
        0x3f35d73f,
        0x3f3c4f3f,
        0x3f3d1f3f,
        0x2f3fff3e,
        0x1f3fff3d,
        0x0b3fff38,
        0x03fffff0,
        0x00bfff80,
        0x001bf900,
    ],
    // Power
    [
        0x001bf900,
        0x00bfff80,
        0x03ff3ff0,
        0x0bdf3df8,
        0x1f0f3c3d,
        0x2d3f3f1e,
        0x3c7f3f4f,
        0x3cff3fcf,
        0x3cffffcf,
        0x2c7fff4e,
        0x1d3fff1d,
        0x0b47f478,
        0x03f003f0,
        0x00bfff80,
        0x001bf900,
    ],
];
/// The whole disc, the same way.
const SMALL_DISC: [u32; 15] = [
    0x001bf900,
    0x00bfff80,
    0x03fffff0,
    0x0bfffff8,
    0x1ffffffd,
    0x2ffffffe,
    0x3fffffff,
    0x3fffffff,
    0x3fffffff,
    0x2ffffffe,
    0x1ffffffd,
    0x0bfffff8,
    0x03fffff0,
    0x00bfff80,
    0x001bf900,
];

/// [21 rows][Icon] of 2 bits a pixel, the leftmost lowest.
const LARGE: [[u64; 21]; 7] = [
    // Back
    [
        0x0001afe9000,
        0x000bffff800,
        0x007fffdff40,
        0x01ffffc7fd0,
        0x03ffffc1ff0,
        0x0bffffc07f8,
        0x1fffaa801fd,
        0x2ff8000007e,
        0x2fe05a801fe,
        0x3fc2ffc07ff,
        0x3f87ffc1fff,
        0x3f87ffc7fff,
        0x2f87ffdfffe,
        0x2fc2ffffffe,
        0x1fe05aaaffd,
        0x0bf80000ff8,
        0x03ffaaaaff0,
        0x01fffffffd0,
        0x007ffffff40,
        0x000bffff800,
        0x0001afe9000,
    ],
    // Print
    [
        0x0001afe9000,
        0x000bffff800,
        0x007ffffff40,
        0x01ff0003fd0,
        0x03ff0543ff0,
        0x0bff1fd3ff8,
        0x1fff1fd3ffd,
        0x2fff0543ffe,
        0x2fc000000fe,
        0x3fc155550ff,
        0x3fc7ffff4ff,
        0x3fc7ffff4ff,
        0x2fc700034fe,
        0x2fc105410fe,
        0x1fc01fd00fd,
        0x0bff1fd3ff8,
        0x03ff0543ff0,
        0x01ff0003fd0,
        0x007ffffff40,
        0x000bffff800,
        0x0001afe9000,
    ],
    // Shutter
    [
        0x0001afe9000,
        0x000bffff800,
        0x007ffffff40,
        0x01ff800bfd0,
        0x03ff4547ff0,
        0x0bfe1fd2ff8,
        0x1f00000003d,
        0x2f05555543e,
        0x2f1ff57fd3e,
        0x3f1fc00fd3f,
        0x3f1f4b87d3f,
        0x3f1f4fc7d3f,
        0x2f1f4b87d3e,
        0x2f1fc00fd3e,
        0x1f1ff57fd3d,
        0x0b055555438,
        0x03000000030,
        0x01fffffffd0,
        0x007ffffff40,
        0x000bffff800,
        0x0001afe9000,
    ],
    // Up
    [
        0x0001afe9000,
        0x000bffff800,
        0x007ffffff40,
        0x01fffffffd0,
        0x03fff8bfff0,
        0x0bfff03fff8,
        0x1fffe02fffd,
        0x2fffc10fffe,
        0x2fff874bffe,
        0x3fff0b83fff,
        0x3ffe1fd2fff,
        0x3ffc2fe0fff,
        0x2ff47ff47fe,
        0x2fe06aa42fe,
        0x1fe000002fd,
        0x0be6aaaa6f8,
        0x03ffffffff0,
        0x01fffffffd0,
        0x007ffffff40,
        0x000bffff800,
        0x0001afe9000,
    ],
    // Down
    [
        0x0001afe9000,
        0x000bffff800,
        0x007ffffff40,
        0x01fffffffd0,
        0x03ffffffff0,
        0x0be6aaaa6f8,
        0x1fe000002fd,
        0x2fe06aa42fe,
        0x2ff47ff47fe,
        0x3ffc2fe0fff,
        0x3ffe1fd2fff,
        0x3fff0b83fff,
        0x2fff874bffe,
        0x2fffc10fffe,
        0x1fffe02fffd,
        0x0bfff03fff8,
        0x03fff8bfff0,
        0x01fffffffd0,
        0x007ffffff40,
        0x000bffff800,
        0x0001afe9000,
    ],
    // M
    [
        0x0001afe9000,
        0x000bffff800,
        0x007ffffff40,
        0x01fffffffd0,
        0x03ffffffff0,
        0x0be1fffd2f8,
        0x1fe0bff82fd,
        0x2fe03ff02fe,
        0x2fe00fc02fe,
        0x3fe147452ff,
        0x3fe2c00e2ff,
        0x3fe2e02e2ff,
        0x2fe2f8be2fe,
        0x2fe2fffe2fe,
        0x1fe2fffe2fd,
        0x0be2fffe2f8,
        0x03ffffffff0,
        0x01fffffffd0,
        0x007ffffff40,
        0x000bffff800,
        0x0001afe9000,
    ],
    // Power
    [
        0x0001afe9000,
        0x000bffff800,
        0x007ffffff40,
        0x01fff8bffd0,
        0x03fff8bfff0,
        0x0bfff8bfff8,
        0x1ff5f8bd7fd,
        0x2fe0b8b82fe,
        0x2fd2f8be1fe,
        0x3fc3f8bf0ff,
        0x3f87f8bf4bf,
        0x3f87ffff4bf,
        0x2fc3ffff0fe,
        0x2fd2fffe1fe,
        0x1fe0bff82fd,
        0x0bf41a907f8,
        0x03fe0002ff0,
        0x01ffe56ffd0,
        0x007ffffff40,
        0x000bffff800,
        0x0001afe9000,
    ],
];
/// The whole disc, the same way.
const LARGE_DISC: [u64; 21] = [
    0x0001afe9000,
    0x000bffff800,
    0x007ffffff40,
    0x01fffffffd0,
    0x03ffffffff0,
    0x0bffffffff8,
    0x1fffffffffd,
    0x2fffffffffe,
    0x2fffffffffe,
    0x3ffffffffff,
    0x3ffffffffff,
    0x3ffffffffff,
    0x2fffffffffe,
    0x2fffffffffe,
    0x1fffffffffd,
    0x0bffffffff8,
    0x03ffffffff0,
    0x01fffffffd0,
    0x007ffffff40,
    0x000bffff800,
    0x0001afe9000,
];
