//! The keys' symbols as the camera has them, each in a round outline like the key: BACK the arrow curving back, PRINT the printer,
//! SHUTTER the camera, UP and DOWN hollow triangles, M the letter, POWER the power sign. 1 bit, drawn by us, two sizes.
//!
//! This file needs nothing but `core`, so that a program's hardware-free crate (which also builds on the host) can include it
//! with `#[path]`. A program that draws with embedded-graphics has the helpers of `apx::keyicon`.
//!
//! In a line of text a key is one character, its marker: `"📷 save   ⎙ print"`. [`layout`] splits such a line into runs of
//! text and keys for the program's own way of drawing letters, and [`width`] measures it.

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
    /// 13 x 13: in a line of 6x10 up to 9x15 letters. It stands one or two pixels out of a 10-pixel line.
    Small,
    /// 21 x 21: with 10x20 letters, or by itself.
    Large,
}

impl IconSize {
    pub const fn side(self) -> i32 {
        match self {
            IconSize::Small => 13,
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

    /// The picture: one word per row, top first, bit 0 the leftmost pixel; [`IconSize::side`] rows of as many bits.
    pub const fn rows(self, size: IconSize) -> &'static [u32] {
        match (size, self) {
            (IconSize::Small, Icon::Back) => &const { art(BACK_SMALL) },
            (IconSize::Small, Icon::Print) => &const { art(PRINT_SMALL) },
            (IconSize::Small, Icon::Shutter) => &const { art(SHUTTER_SMALL) },
            (IconSize::Small, Icon::Up) => &const { art(UP_SMALL) },
            (IconSize::Small, Icon::Down) => &const { art(DOWN_SMALL) },
            (IconSize::Small, Icon::M) => &const { art(M_SMALL) },
            (IconSize::Small, Icon::Power) => &const { art(POWER_SMALL) },
            (IconSize::Large, Icon::Back) => &const { art(BACK_LARGE) },
            (IconSize::Large, Icon::Print) => &const { art(PRINT_LARGE) },
            (IconSize::Large, Icon::Shutter) => &const { art(SHUTTER_LARGE) },
            (IconSize::Large, Icon::Up) => &const { art(UP_LARGE) },
            (IconSize::Large, Icon::Down) => &const { art(DOWN_LARGE) },
            (IconSize::Large, Icon::M) => &const { art(M_LARGE) },
            (IconSize::Large, Icon::Power) => &const { art(POWER_LARGE) },
        }
    }

    /// Calls `dot` for every pixel of the icon whose top left is at (x, y).
    pub fn dots(self, size: IconSize, x: i32, y: i32, mut dot: impl FnMut(i32, i32)) {
        for (j, &row) in self.rows(size).iter().enumerate() {
            let mut bits = row;
            while bits != 0 {
                dot(x + bits.trailing_zeros() as i32, y + j as i32);
                bits &= bits - 1;
            }
        }
    }
}

/// The top of an icon centred on a line of letters `height` pixels high whose top is `text_top`.
pub const fn top(text_top: i32, height: i32, size: IconSize) -> i32 {
    text_top + (height - size.side()) / 2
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

const fn art<const N: usize>(picture: [&str; N]) -> [u32; N] {
    let mut rows = [0; N];
    let mut y = 0;
    while y < N {
        let line = picture[y].as_bytes();
        let mut x = 0;
        while x < line.len() {
            if line[x] == b'#' {
                rows[y] |= 1 << x;
            }
            x += 1;
        }
        y += 1;
    }
    rows
}

const BACK_SMALL: [&str; 13] = [
    "....#####....",
    "..##.....##..",
    ".##.......##.",
    ".#..#......#.",
    "#..##.......#",
    "#.#######...#",
    "#..##....#..#",
    "#...#....#..#",
    "#........#..#",
    ".#..#####..#.",
    ".##.......##.",
    "..##.....##..",
    "....#####....",
];

const PRINT_SMALL: [&str; 13] = [
    "....#####....",
    "..##.....##..",
    ".##.......##.",
    ".#..#####..#.",
    "#...#...#...#",
    "#.#########.#",
    "#.#########.#",
    "#.##.....##.#",
    "#...#...#...#",
    ".#..#####..#.",
    ".##.......##.",
    "..##.....##..",
    "....#####....",
];

const SHUTTER_SMALL: [&str; 13] = [
    "....#####....",
    "..##.....##..",
    ".##.......##.",
    ".#...###...#.",
    "#..#######..#",
    "#..##...##..#",
    "#..#..#..#..#",
    "#..##...##..#",
    "#..#######..#",
    ".#.........#.",
    ".##.......##.",
    "..##.....##..",
    "....#####....",
];

const UP_SMALL: [&str; 13] = [
    "....#####....",
    "..##.....##..",
    ".##.......##.",
    ".#....#....#.",
    "#....#.#....#",
    "#....#.#....#",
    "#...#...#...#",
    "#...#...#...#",
    "#..#.....#..#",
    ".#.#######.#.",
    ".##.......##.",
    "..##.....##..",
    "....#####....",
];

const DOWN_SMALL: [&str; 13] = [
    "....#####....",
    "..##.....##..",
    ".##.......##.",
    ".#.#######.#.",
    "#..#.....#..#",
    "#...#...#...#",
    "#...#...#...#",
    "#....#.#....#",
    "#....#.#....#",
    ".#....#....#.",
    ".##.......##.",
    "..##.....##..",
    "....#####....",
];

const M_SMALL: [&str; 13] = [
    "....#####....",
    "..##.....##..",
    ".##.......##.",
    ".#.##...##.#.",
    "#..##...##..#",
    "#..###.###..#",
    "#..#.###.#..#",
    "#..#..#..#..#",
    "#..#.....#..#",
    ".#.#.....#.#.",
    ".##.......##.",
    "..##.....##..",
    "....#####....",
];

const POWER_SMALL: [&str; 13] = [
    "....#####....",
    "..##.....##..",
    ".##.......##.",
    ".#....#....#.",
    "#...#.#.#...#",
    "#..#..#..#..#",
    "#.#...#...#.#",
    "#.#.......#.#",
    "#..#.....#..#",
    ".#..#####..#.",
    ".##.......##.",
    "..##.....##..",
    "....#####....",
];

const BACK_LARGE: [&str; 21] = [
    ".......#######.......",
    ".....###.....###.....",
    "....#...........#....",
    "...#.............#...",
    "..#.....#.........#..",
    ".#.....##..........#.",
    ".#....###..........#.",
    "##...##########....##",
    "#...############....#",
    "#....###########....#",
    "#.....###.....###...#",
    "#......##......##...#",
    "#.......#......##...#",
    "##............###..##",
    ".#.....#########...#.",
    ".#.....########....#.",
    "..#...............#..",
    "...#.............#...",
    "....#...........#....",
    ".....###.....###.....",
    ".......#######.......",
];

const PRINT_LARGE: [&str; 21] = [
    ".......#######.......",
    ".....###.....###.....",
    "....#...........#....",
    "...#.............#...",
    "..#...............#..",
    ".#.....#######.....#.",
    ".#.....#.....#.....#.",
    "##.....#.....#.....##",
    "#....###########....#",
    "#...#############...#",
    "#...##.........##...#",
    "#...##.#######.##...#",
    "#...##.#.....#.##...#",
    "##..####.....####..##",
    ".#.....#.....#.....#.",
    ".#.....#######.....#.",
    "..#...............#..",
    "...#.............#...",
    "....#...........#....",
    ".....###.....###.....",
    ".......#######.......",
];

const SHUTTER_LARGE: [&str; 21] = [
    ".......#######.......",
    ".....###.....###.....",
    "....#...........#....",
    "...#.............#...",
    "..#...............#..",
    ".#.....#####.......#.",
    ".#....#.....#......#.",
    "##..#############..##",
    "#...#...........#...#",
    "#...#....###....#...#",
    "#...#...#...#...#...#",
    "#...#...#...#...#...#",
    "#...#...#...#...#...#",
    "##..#....###....#..##",
    ".#..#############..#.",
    ".#.................#.",
    "..#...............#..",
    "...#.............#...",
    "....#...........#....",
    ".....###.....###.....",
    ".......#######.......",
];

const UP_LARGE: [&str; 21] = [
    ".......#######.......",
    ".....###.....###.....",
    "....#...........#....",
    "...#.............#...",
    "..#...............#..",
    ".#........#........#.",
    ".#.......###.......#.",
    "##.......#.#.......##",
    "#.......##.##.......#",
    "#.......#...#.......#",
    "#......##...##......#",
    "#......#.....#......#",
    "#.....##.....##.....#",
    "##....#.......#....##",
    ".#...###########...#.",
    ".#...###########...#.",
    "..#...............#..",
    "...#.............#...",
    "....#...........#....",
    ".....###.....###.....",
    ".......#######.......",
];

const DOWN_LARGE: [&str; 21] = [
    ".......#######.......",
    ".....###.....###.....",
    "....#...........#....",
    "...#.............#...",
    "..#...............#..",
    ".#...###########...#.",
    ".#...###########...#.",
    "##....#.......#....##",
    "#.....##.....##.....#",
    "#......#.....#......#",
    "#......##...##......#",
    "#.......#...#.......#",
    "#.......##.##.......#",
    "##.......#.#.......##",
    ".#.......###.......#.",
    ".#........#........#.",
    "..#...............#..",
    "...#.............#...",
    "....#...........#....",
    ".....###.....###.....",
    ".......#######.......",
];

const M_LARGE: [&str; 21] = [
    ".......#######.......",
    ".....###.....###.....",
    "....#...........#....",
    "...#.............#...",
    "..#...............#..",
    ".#...##.......##...#.",
    ".#...###.....###...#.",
    "##...###.....###...##",
    "#....####...####....#",
    "#....##.#...#.##....#",
    "#....##.##.##.##....#",
    "#....##..#.#..##....#",
    "#....##..###..##....#",
    "##...##...#...##...##",
    ".#...##.......##...#.",
    ".#...##.......##...#.",
    "..#...............#..",
    "...#.............#...",
    "....#...........#....",
    ".....###.....###.....",
    ".......#######.......",
];

const POWER_LARGE: [&str; 21] = [
    ".......#######.......",
    ".....###.....###.....",
    "....#...........#....",
    "...#.............#...",
    "..#.......#.......#..",
    ".#........#........#.",
    ".#.....#..#..#.....#.",
    "##....##..#..##....##",
    "#....##...#...##....#",
    "#....#....#....#....#",
    "#...##....#....##...#",
    "#...##.........##...#",
    "#....#.........#....#",
    "##...##.......##...##",
    ".#....###...###....#.",
    ".#......#####......#.",
    "..#...............#..",
    "...#.............#...",
    "....#...........#....",
    ".....###.....###.....",
    ".......#######.......",
];
