//! The face shown when the camera turns on: the camera itself seen from the front, its lens an eye that opens while a ring fills around it. The flash's starter
//! (../flashboot) shows it while POWER is held; the camera application then opens its menu out of the eye.
//!
//! A picture is 320 x 240 colour numbers, a byte a pixel, with [`palette`]. Edges are smooth: a pixel is one colour, or a mix of two in steps of
//! a sixth. Whole numbers only, lengths in sixteenths of a pixel. Computation only: `cargo run --example sheet` draws it on the computer.
#![cfg_attr(not(test), no_std)]

pub mod chime;

pub const WIDTH: usize = 320;
pub const HEIGHT: usize = 240;
pub type Pixels = [u8; WIDTH * HEIGHT];

const COUNT: usize = 8;
/// The colours, red, green, blue.
/// Chosen to come out the same on the screen sent as RGB565 (the starter) and as NV21 (`apx`).
const COLOURS: [[u8; 3]; COUNT] = [
    [27, 36, 65],    // the ground
    [228, 234, 208], // the body
    [20, 23, 42],    // dark
    [240, 160, 140], // cheeks
    [255, 255, 255], // the white of the eye, the ring
    [58, 142, 201],  // the iris
    [176, 186, 156], // the seams, the ring's way
    [250, 214, 90],  // the flash's lamps
];
const GROUND: u8 = 0;
const BODY: u8 = 1;
const DARK: u8 = 2;
const CHEEK: u8 = 3;
const WHITE: u8 = 4;
const IRIS: u8 = 5;
const WAY: u8 = 6;
const LAMP: u8 = 7;

/// A colour covers so many sixths of a pixel.
const FULL: i32 = 6;
/// The colours come first; then, for each two of them, the five mixes.
pub const USED: usize = COUNT + COUNT * (COUNT - 1) / 2 * (FULL as usize - 1);

/// (lower colour, higher colour, sixths of the higher one) of each number.
const PARTS: [(u8, u8, u8); USED] = {
    let mut parts = [(0, 0, 0); USED];
    let (mut a, mut n) = (0, COUNT);
    while a < COUNT as u8 {
        parts[a as usize] = (a, a, 0);
        let mut b = a + 1;
        while b < COUNT as u8 {
            let mut share = 1;
            while share < FULL as u8 {
                parts[n] = (a, b, share);
                n += 1;
                share += 1;
            }
            b += 1;
        }
        a += 1;
    }
    parts
};
/// The number of a mix's first step, less one, for two colours either way round.
const MIX: [[u8; COUNT]; COUNT] = {
    let mut mix = [[0; COUNT]; COUNT];
    let mut n = COUNT;
    while n < USED {
        let (a, b, share) = PARTS[n];
        if share == 1 {
            mix[a as usize][b as usize] = n as u8 - 1;
            mix[b as usize][a as usize] = n as u8 - 1;
        }
        n += 1;
    }
    mix
};

/// Red, green, blue of a colour number; those that no picture has are black.
pub const fn colour(number: u8) -> [u8; 3] {
    if number as usize >= USED {
        return [0; 3];
    }
    let (a, b, share) = PARTS[number as usize];
    let mut out = [0; 3];
    let mut i = 0;
    while i < 3 {
        let (from, to) = (COLOURS[a as usize][i] as i32, COLOURS[b as usize][i] as i32);
        out[i] = (from + (to - from) * share as i32 / FULL) as u8;
        i += 1;
    }
    out
}

/// `new` over what is there, covering so many sixths of the pixel.
fn over(there: u8, new: u8, cover: i32) -> u8 {
    if cover >= FULL {
        return new;
    }
    let (a, b, share) = PARTS[there as usize];
    let under = if share as i32 * 2 > FULL { b } else { a };
    if cover <= 0 {
        there
    } else if under == new {
        // more of what it has already
        if a == b { new } else { over(under, if new == a { b } else { a }, (FULL - cover).min(if new == a { share as i32 } else { FULL - share as i32 })) }
    } else {
        MIX[new as usize][under as usize] + if new > under { cover } else { FULL - cover } as u8
    }
}

/// How the pixels lie in memory.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Order {
    /// Rows of 320, the top one first.
    Rows,
    /// As the panel takes them: columns of 240, the one on the right first.
    Panel,
}

/// What the face does. Parts of 256.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Look {
    /// 0 shut, 256 open.
    pub eye: i32,
    /// How full the ring is; `None`: there is none.
    pub ring: Option<i32>,
    /// The size, 256 for the usual one.
    pub size: i32,
}
/// Awake, with nothing around the eye: what the starter leaves on the screen.
pub const AWAKE: Look = Look { eye: 256, ring: None, size: 256 };

/// Slow, fast, slow: 0 to 256 for 0 to 256.
pub const fn smooth(t: i32) -> i32 {
    let t = if t < 0 { 0 } else if t > 256 { 256 } else { t };
    t * t * (768 - 2 * t) >> 16
}
/// The face with the ring at `full`: the eye opens with it.
pub const fn waking(full: i32) -> Look {
    Look { eye: smooth(full), ring: Some(full), size: 256 }
}
/// The jump of joy once the ring is full, then [`AWAKE`]; `t` from 0 to 256.
pub const fn jump(t: i32) -> Look {
    if t >= 256 {
        return AWAKE;
    }
    // up and down again: a parabola
    Look { eye: 256, ring: if t < 128 { Some(256) } else { None }, size: 256 + (t * (256 - t) >> 9) }
}

/// Where the face stands, and the middle of its eye, in pixels.
const PLACE: (i32, i32) = (160, 112);
/// The eye in the drawing, in tenths from its middle.
const EYE_Y: i32 = -345;
pub const EYE: (i32, i32) = (PLACE.0, PLACE.1 - 41);
/// The eye's radius when awake, in pixels.
pub const EYE_RADIUS: i32 = 33;
/// How far from its middle the eye covers all that is there.
pub const EYE_EDGE: i32 = 38;
/// From the eye to beyond the corner of the screen farthest from it, in pixels.
pub const FARTHEST: i32 = 234;

/// The sine of `a` / 1024 of a turn, times 4096.
fn sine(a: i32) -> i32 {
    // Bhaskara's: within 0.2 %
    let half = |a: i32| {
        let p = a * (512 - a);
        (4 * p as i64 * 4096 * 4 / (5 * 512 * 512 - 4 * p) as i64) as i32
    };
    let a = a & 1023;
    if a < 512 { half(a) } else { -half(a - 512) }
}

struct Painter<'a> {
    /// Whole lines of the picture, from line `first` on.
    px: &'a mut [u8],
    first: usize,
    order: Order,
    /// Sixteenths of a pixel for a unit of the drawing, times 256.
    scale: i32,
}
/// How much of a pixel a disc covers: the pixel's middle is at `d2` (squared distance), the radius `r`.
#[inline(always)]
fn disc_cover(d2: i32, r: i32) -> i32 {
    if d2 >= (r + 8) * (r + 8) {
        0
    } else if r >= 8 && d2 <= (r - 8) * (r - 8) {
        FULL
    } else {
        // near the edge r - d is (r² - d²) / 2r
        (((r * r - d2) / (2 * r) + 8) * FULL + 8 >> 4).clamp(0, FULL)
    }
}
impl Painter<'_> {
    /// A length of the drawing (in tenths) on the screen.
    fn len(&self, tenths: i32) -> i32 {
        tenths * self.scale / 2560
    }
    fn at(&self, x: i32, y: i32) -> (i32, i32) {
        (16 * PLACE.0 + self.len(x), 16 * PLACE.1 + self.len(y))
    }
    /// The colour and the cover that `what` gives for each pixel around (cx, cy) as far as `w`, `h`; it is given the distance of the pixel's middle.
    /// `solid`: the shape is of one colour and has no hole or hollow, so what lies between two full pixels of a line is full.
    #[inline(always)]
    fn paint(&mut self, (cx, cy): (i32, i32), w: i32, h: i32, solid: bool, what: impl Fn(i32, i32) -> (u8, i32)) {
        let span = |c: i32, half: i32, most: usize| ((c - half - 16 >> 4).clamp(0, most as i32), (c + half + 32 >> 4).clamp(0, most as i32));
        let (columns, rows) = (span(cx, w, WIDTH), span(cy, h, HEIGHT));
        let turned = self.order == Order::Panel;
        let (lines, (from, to), length) = if turned { (columns, rows, HEIGHT as i32) } else { (rows, columns, WIDTH as i32) };
        // column n is line 319 - n
        let line = |n: i32| if turned { WIDTH as i32 - 1 - n } else { n };
        let (first, last) = (self.first as i32, self.first as i32 + self.px.len() as i32 / length);
        let lines = if turned { (lines.0.max(line(last - 1)), lines.1.min(line(first) + 1)) } else { (lines.0.max(first), lines.1.min(last)) };
        for n in lines.0..lines.1 {
            let start = (line(n) - first) * length;
            let line = &mut self.px[(start + from) as usize..][..(to - from).max(0) as usize];
            let at = |i: usize| {
                let (along, across) = (16 * (from + i as i32) + 8, 16 * n + 8);
                if turned { what(across - cx, along - cy) } else { what(along - cx, across - cy) }
            };
            // from the start to the first full pixel, from the end to the last, and what is between
            let (mut first, mut last) = (0, line.len());
            while first < last {
                let (colour, cover) = at(first);
                if solid && cover == FULL {
                    break;
                }
                if cover > 0 {
                    line[first] = over(line[first], colour, cover);
                }
                first += 1;
            }
            while first < last {
                let (colour, cover) = at(last - 1);
                if cover == FULL {
                    line[first..last].fill(colour);
                    break;
                }
                if cover > 0 {
                    line[last - 1] = over(line[last - 1], colour, cover);
                }
                last -= 1;
            }
        }
    }
    /// All in tenths of the drawing's units, from its middle.
    fn disc(&mut self, x: i32, y: i32, r: i32, colour: u8) {
        let r = self.len(r);
        self.paint(self.at(x, y), r, r, true, |dx, dy| (colour, disc_cover(dx * dx + dy * dy, r)));
    }
    fn round(&mut self, x: i32, y: i32, w: i32, h: i32, r: i32, colour: u8) {
        let (hw, hh, r) = (self.len(w / 2), self.len(h / 2), self.len(r));
        self.paint(self.at(x + w / 2, y + h / 2), hw, hh, true, |dx, dy| {
            let (dx, dy) = ((dx.abs() - (hw - r)).max(0), (dy.abs() - (hh - r)).max(0));
            (colour, disc_cover(dx * dx + dy * dy, r))
        });
    }
    /// The part below `from` of a circle's line, with round ends: a smile.
    fn smile(&mut self, x: i32, y: i32, r: i32, thick: i32, (end_x, from): (i32, i32), colour: u8) {
        let (outer, inner, below) = (self.len(r + thick / 2), self.len(r - thick / 2), self.len(from));
        self.paint(self.at(x, y), outer, outer, false, |dx, dy| {
            if dy < below {
                return (colour, 0);
            }
            let d2 = dx * dx + dy * dy;
            (colour, disc_cover(d2, outer).min(FULL - disc_cover(d2, inner)))
        });
        for x in [x - end_x, x + end_x] {
            self.disc(x, y + from, thick / 2, colour);
        }
    }
    /// The eyelids: what of the eye lies above `upper` and below `lower`.
    fn lids(&mut self, x: i32, y: i32, r: i32, upper: i32, lower: i32) {
        let (r, upper, lower) = (self.len(r), self.len(upper), self.len(lower));
        let edge = |inside: i32| ((inside + 8) * FULL >> 4).clamp(0, FULL);
        let within = |lid: i32, dx: i32, dy: i32| (BODY, if lid == 0 { 0 } else { lid.min(disc_cover(dx * dx + dy * dy, r)) });
        self.paint(self.at(x, y), r, r, true, |dx, dy| within(edge(upper - dy), dx, dy));
        self.paint(self.at(x, y), r, r, true, |dx, dy| within(edge(dy - lower), dx, dy));
    }
    /// The ring: its whole way, then `full` / 256 of it from the top, clockwise.
    fn ring(&mut self, x: i32, y: i32, r: i32, thick: i32, full: i32) {
        let (outer, inner) = (self.len(r + thick / 2), self.len(r - thick / 2));
        let (ex, ey) = (sine(4 * full), -sine(4 * full + 256));
        self.paint(self.at(x, y), outer, outer, false, |dx, dy| {
            let d2 = dx * dx + dy * dy;
            if d2 <= (inner - 8) * (inner - 8) {
                return (WAY, 0);
            }
            // on the right of the line from the middle up; before the end
            let (right, before) = (dx >= 0, ex * dy - ey * dx <= 0);
            let filled = full >= 256 || full > 0 && if full <= 128 { right && before } else { right || before };
            (if filled { WHITE } else { WAY }, disc_cover(d2, outer).min(FULL - disc_cover(d2, inner)))
        });
    }
}

/// 1.2 pixels for a unit at the usual size.
fn painter(px: &mut [u8], first: usize, order: Order, size: i32) -> Painter<'_> {
    Painter { px, first, order, scale: 4915 * size >> 8 }
}
/// The ground and the face without its eye.
pub fn draw_face(px: &mut Pixels, order: Order, size: i32) {
    face(px, 0, order, size);
}
fn face(px: &mut [u8], first: usize, order: Order, size: i32) {
    px.fill(GROUND);
    let mut p = painter(px, first, order, size);
    // the shutter button, above the flash
    p.round(-575, -818, 210, 150, 45, WAY);
    // the body, rounder at the top, and the edge of the paper's door
    p.round(-680, -770, 1360, 1000, 230, BODY);
    p.round(-680, -100, 1360, 720, 130, BODY);
    p.round(-680, 63, 1360, 18, 9, WAY);
    // the slot the paper comes out of
    p.round(-560, 52, 1120, 40, 20, DARK);
    // the flash and its lamps, and the speaker: the same shape on both sides of the lens
    p.round(-635, -585, 250, 250, 70, DARK);
    for (x, y) in [(-568, -518), (-452, -518), (-568, -402), (-452, -402)] {
        p.disc(x, y, 38, LAMP);
    }
    p.round(385, -585, 250, 250, 70, WAY);
    p.round(402, -568, 216, 216, 53, BODY);
    for y in -1..=1 {
        for x in -1..=1 {
            p.disc(510 + 58 * x, -460 + 58 * y, 17, DARK);
        }
    }
    p.disc(-430, 300, 80, CHEEK);
    p.disc(430, 300, 80, CHEEK);
    p.smile(0, 270, 110, 35, (99, 48), DARK);
}
/// The eye and the ring, on a face that has none.
pub fn draw_eye(px: &mut Pixels, order: Order, look: &Look) {
    eye(px, 0, order, look);
}
fn eye(px: &mut [u8], first: usize, order: Order, look: &Look) {
    const Y: i32 = EYE_Y;
    let mut p = painter(px, first, order, look.size);
    if let Some(full) = look.ring {
        p.ring(0, Y, 362, 66, full);
    }
    p.disc(0, Y, 330, DARK);
    if look.eye > 30 {
        p.disc(0, Y, 280, WHITE);
        p.disc(0, Y, 170, IRIS);
        p.disc(0, Y, 90, DARK);
        p.disc(50, Y - 60, 40, WHITE);
        let shut = 560 * (256 - look.eye) >> 8;
        if shut > 0 {
            p.lids(0, Y, 280, -300 + shut * 68 / 100, 300 - shut / 2);
        }
    } else {
        p.disc(0, Y, 280, BODY);
        p.smile(0, Y - 60, 200, 40, (188, 69), DARK);
    }
}
/// Of some lines, from line `first` on, the eye alone, up to [`EYE_EDGE`] from its middle: the rest of `px` is of no use.
pub fn draw_eye_lines(px: &mut [u8], first: usize, order: Order, look: &Look) {
    eye(px, first, order, look);
}
/// The whole picture.
pub fn draw(px: &mut Pixels, order: Order, look: &Look) {
    draw_lines(px, 0, order, look);
}
/// Some of its lines, from line `first` on: for who has no room for all of them.
pub fn draw_lines(px: &mut [u8], first: usize, order: Order, look: &Look) {
    face(px, first, order, look.size);
    eye(px, first, order, look);
}
/// The whole picture, faster, in a `px` that holds an earlier picture of the usual size: `face` is [`draw_face`]'s, and what the eye and the ring cover comes from it.
pub fn redraw(px: &mut Pixels, face: &Pixels, order: Order, look: &Look) {
    const AROUND: i32 = 50;
    let (columns, rows) = ((EYE.0 - AROUND) as usize..(EYE.0 + AROUND) as usize, (EYE.1 - AROUND) as usize..(EYE.1 + AROUND) as usize);
    let (lines, along, pitch) = match order {
        Order::Rows => (rows, columns, WIDTH),
        Order::Panel => (WIDTH - columns.end..WIDTH - columns.start, rows, HEIGHT),
    };
    for line in lines {
        let there = line * pitch + along.start..line * pitch + along.end;
        px[there.clone()].copy_from_slice(&face[there]);
    }
    draw_eye(px, order, look);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn some_lines_are_those_of_the_picture() {
        for (order, length) in [(Order::Rows, WIDTH), (Order::Panel, HEIGHT)] {
            for look in looks().step_by(3) {
                let whole = picture(order, &look);
                for (n, lines) in whole.chunks(16 * length).enumerate() {
                    let mut px = vec![0; lines.len()];
                    draw_lines(&mut px, 16 * n, order, &look);
                    assert!(px == lines, "{order:?} {look:?} {n}");
                    if look.size != 256 {
                        continue;
                    }
                    px.fill(GROUND);
                    draw_eye_lines(&mut px, 16 * n, order, &look);
                    let middle = if order == Order::Rows { (EYE.1, EYE.0) } else { (WIDTH as i32 - EYE.0, EYE.1) };
                    for (i, (new, old)) in px.iter().zip(lines).enumerate() {
                        let (down, along) = ((16 * n + i / length) as i32 - middle.0, (i % length) as i32 - middle.1);
                        assert!(new == old || down * down + along * along > EYE_EDGE * EYE_EDGE, "{order:?} {look:?} {down} {along}");
                    }
                }
            }
        }
    }

    fn picture(order: Order, look: &Look) -> Box<Pixels> {
        let mut px: Box<Pixels> = vec![0; WIDTH * HEIGHT].try_into().unwrap();
        draw(&mut px, order, look);
        px
    }
    fn looks() -> impl Iterator<Item = Look> {
        (0..=256).step_by(16).flat_map(|t| [waking(t), jump(t)])
    }

    #[test]
    fn both_orders_are_the_same_picture() {
        for look in looks() {
            let (rows, panel) = (picture(Order::Rows, &look), picture(Order::Panel, &look));
            for y in 0..HEIGHT {
                for x in 0..WIDTH {
                    assert_eq!(rows[y * WIDTH + x], panel[(WIDTH - 1 - x) * HEIGHT + y], "{look:?} at {x}, {y}");
                }
            }
        }
    }
    #[test]
    fn redrawn_is_the_same_picture() {
        for order in [Order::Rows, Order::Panel] {
            let mut face: Box<Pixels> = vec![0; WIDTH * HEIGHT].try_into().unwrap();
            draw_face(&mut face, order, 256);
            let mut px = face.clone();
            for look in looks().filter(|l| l.size == 256) {
                redraw(&mut px, &face, order, &look);
                assert!(px == picture(order, &look), "{look:?}");
            }
        }
    }
    /// The screen's hardware takes no 255, and the rest of the palette is a program's to use.
    #[test]
    fn only_numbers_of_the_palette() {
        assert!(looks().all(|look| picture(Order::Rows, &look).iter().all(|&p| (p as usize) < USED)));
    }
    #[test]
    fn the_ring_fills() {
        let white = |full| picture(Order::Rows, &Look { eye: 0, ring: Some(full), size: 256 }).iter().filter(|&&p| p == WHITE).count() as i32;
        let all = white(256);
        for full in (0..=256).step_by(8) {
            assert!((white(full) - all * full / 256).abs() < all / 40, "{full}: {} of {all}", white(full));
        }
    }
    #[test]
    fn a_colour_over_another() {
        for cover in 0..=FULL {
            for (new, there) in [(BODY, GROUND), (GROUND, BODY)] {
                let got = colour(over(there, new, cover))[0] as i32;
                let (from, to) = (COLOURS[there as usize][0] as i32, COLOURS[new as usize][0] as i32);
                assert!((got - (from + (to - from) * cover / FULL)).abs() <= 1);
            }
        }
    }
}
