//! The picture: the ground from tiles, then everything that stands on it as polygons, seen from above. What is higher is nearer to the
//! eye: buildings lean away from the middle.
use crate::game::{Car, Driver, Game, Screen, SPRING, along};
use crate::palette::*;
use crate::tiles::TILES;
use crate::town::{Building, TILE, tile};
use crate::{HEIGHT, Pixels, STEPS, WIDTH, hud};
use core::fmt::Write;
use drive_core::fixed::{cos, heading, hypot, sin};
use drive_core::raster::{P2, Raster, rect};

/// Rows of the town; the panel is below.
const VIEW: i32 = 222;
/// How high the eye is, pixels.
const EYE: i32 = 420;

const ROOFS: [[u8; 5]; 7] = [
    [A0, A1, A2, A3, A4], [B0, B1, B2, B3, B4], [C0, C1, C2, C3, C4], [D0, D1, D2, D3, D4], [E0, E1, E2, E3, E4], [F0, F1, F2, F3, F4], [G0, G1, G2, G3, G4],
];
const TIN: [(u8, u8); 7] = [(RED, RED2), (GREEN, GREEN2), (BLUE, BLUE2), (ORANGE, ORANGE2), (VIOLET, VIOLET2), (CREAM, CREAM2), (MINT, GREEN2)];

struct View<'a> {
    b: &'a mut Pixels,
    r: Raster,
    /// The top left corner of the picture, pixels.
    x: i32,
    y: i32,
}
/// Something that stands somewhere, turned.
#[derive(Clone, Copy)]
struct Place {
    /// On the screen, 1/16 pixel.
    x: i32,
    y: i32,
    s: i32,
    c: i32,
}
impl Place {
    /// `right` and `front` in 1/16 pixel.
    fn at(&self, right: i32, front: i32) -> P2 {
        (self.x + ((right * self.c + front * self.s) >> 14), self.y + ((right * self.s - front * self.c) >> 14))
    }
}
impl View<'_> {
    fn place(&self, x: i32, y: i32, heading: i32) -> Place {
        Place { x: (x >> 12) - self.x * 16, y: (y >> 12) - self.y * 16, s: sin(heading), c: cos(heading) }
    }
    /// A box of a turned thing, pixels: left, back, right, front.
    fn slab(&mut self, p: &Place, l: i32, b: i32, r: i32, f: i32, colour: u8) {
        self.r.fill(self.b, &[p.at(l * 16, f * 16), p.at(r * 16, f * 16), p.at(r * 16, b * 16), p.at(l * 16, b * 16)], colour, false);
    }
    /// The same with the corners cut.
    fn pill(&mut self, p: &Place, l: i32, b: i32, r: i32, f: i32, cut: i32, colour: u8, sparse: bool) {
        let (l, b, r, f, c) = (l * 16, b * 16, r * 16, f * 16, cut * 16);
        let q = [(l + c, f), (r - c, f), (r, f - c), (r, b + c), (r - c, b), (l + c, b), (l, b + c), (l, f - c)].map(|(x, y)| p.at(x, y));
        self.r.fill(self.b, &q, colour, sparse);
    }
    fn disc(&mut self, x: i32, y: i32, r: i32, colour: u8) {
        let (d, x, y) = (r * 16 * 5 / 12, x, y);
        let r = r * 16;
        let q = [(-d, -r), (d, -r), (r, -d), (r, d), (d, r), (-d, r), (-r, d), (-r, -d)].map(|(a, b)| (x + a, y + b));
        self.r.fill(self.b, &q, colour, false);
    }

    fn ground(&mut self, g: &Game) {
        let mut y = 0;
        while y < VIEW {
            let wy = self.y + y;
            let rows = (TILE - (wy & 31)).min(VIEW - y);
            let mut x = 0;
            while x < WIDTH as i32 {
                let wx = self.x + x;
                let n = (TILE - (wx & 31)).min(WIDTH as i32 - x) as usize;
                let t = &TILES[g.town.at(wx, wy).min(tile::BLOCK) as usize];
                for r in 0..rows {
                    let from = (((wy & 31) + r) * TILE + (wx & 31)) as usize;
                    let to = (y + r) as usize * WIDTH + x as usize;
                    self.b[to..to + n].copy_from_slice(&t[from..from + n]);
                }
                x += n as i32;
            }
            y += rows;
        }
    }
    /// A place on the screen (pixels) at a height, 1/16 pixel.
    fn lift(&self, x: i32, y: i32, h: i32) -> P2 {
        let k = (EYE << 8) / (EYE - h);
        let (cx, cy) = (WIDTH as i32 / 2, VIEW / 2);
        ((cx << 4) + (((x - cx) * k) >> 4), (cy << 4) + (((y - cy) * k) >> 4))
    }
    /// A wall from a to b on the ground, with its storeys and windows.
    fn wall(&mut self, a: (i32, i32), b: (i32, i32), h: i32, base: u8, glass: u8, tiles: i32) {
        // the polygon filler takes either way round
        let q = [self.lift(a.0, a.1, 0), self.lift(b.0, b.1, 0), self.lift(b.0, b.1, h), self.lift(a.0, a.1, h)];
        self.r.fill(self.b, &q, base, false);
        if tiles > 8 {
            return; // the skirting board
        }
        let mut z = 10;
        while z + 14 < h {
            for i in 0..tiles {
                let part = |k: i32| (a.0 + (b.0 - a.0) * (i * 32 + k) / (tiles * 32), a.1 + (b.1 - a.1) * (i * 32 + k) / (tiles * 32));
                let (s, t) = (part(9), part(23));
                let q = [self.lift(s.0, s.1, z), self.lift(t.0, t.1, z), self.lift(t.0, t.1, z + 12), self.lift(s.0, s.1, z + 12)];
                self.r.fill(self.b, &q, glass, false);
            }
            z += 26;
        }
    }
    fn building(&mut self, b: &Building) {
        let [roof, edge, lit, dark, glass] = ROOFS[b.style as usize];
        let (x0, y0) = (b.x as i32 * TILE - self.x, b.y as i32 * TILE - self.y);
        let (x1, y1) = (x0 + b.w as i32 * TILE, y0 + b.h as i32 * TILE);
        let (inset, h) = (if b.style == 6 { 0 } else { 4 }, b.height as i32);
        let (x0, y0, x1, y1) = (x0 + inset, y0 + inset, x1 - inset, y1 - inset);
        let (cx, cy) = (WIDTH as i32 / 2, VIEW / 2);
        if y1 < cy {
            self.wall((x0, y1), (x1, y1), h, lit, glass, b.w as i32);
        }
        if y0 > cy {
            self.wall((x0, y0), (x1, y0), h, dark, glass, b.w as i32);
        }
        if x1 < cx {
            self.wall((x1, y0), (x1, y1), h, lit, glass, b.h as i32);
        }
        if x0 > cx {
            self.wall((x0, y0), (x0, y1), h, dark, glass, b.h as i32);
        }
        let (p, q) = (self.lift(x0, y0, h), self.lift(x1, y1, h));
        let (l, t, r, u) = (p.0 >> 4, p.1 >> 4, q.0 >> 4, q.1 >> 4);
        self.flat(l, t, r, u, edge);
        self.flat(l + 3, t + 3, r - 3, u - 3, roof);
        if b.style == 6 {
            return;
        }
        // a shape painted on the lid, as on wooden blocks: ring, diamond, cross
        let (x, y) = ((p.0 + q.0) / 2, (p.1 + q.1) / 2);
        let m = ((q.0 - p.0).min(q.1 - p.1) / 16 * 3 / 10).min(28);
        match b.style % 3 {
            0 => {
                self.disc(x, y, m, edge);
                self.disc(x, y, m * 5 / 8, roof);
            }
            1 => {
                for (k, colour) in [(m * 16, edge), (m * 9, roof)] {
                    self.r.fill(self.b, &[(x, y - k), (x + k, y), (x, y + k), (x - k, y)], colour, false);
                }
            }
            _ => {
                let (x, y, n) = (x >> 4, y >> 4, m / 3);
                self.flat(x - m, y - n, x + m, y + n, edge);
                self.flat(x - n, y - m, x + n, y + m, edge);
            }
        }
    }
    fn flat(&mut self, l: i32, t: i32, r: i32, u: i32, colour: u8) {
        let (t, u) = (t.max(0), u.min(VIEW));
        if t < u && l < r {
            rect(self.b, l, t, r - l, u - t, colour);
        }
    }

    fn car(&mut self, c: &Car) {
        let k = c.kind();
        let (w, l) = (k.wide, k.long);
        let p = self.place(c.x, c.y, c.heading);
        let shade = Place { x: p.x + 56, y: p.y + 56, ..p };
        self.pill(&shade, -w, -l, w, l, 3, BLACK, true);
        for f in [l - 6, 5 - l] {
            self.slab(&p, -w - 1, f - 3, w + 1, f + 3, TYRE);
        }
        let (paint, dark) = TIN[c.colour as usize];
        match c.kind {
            0 => {
                // round, two-coloured
                self.pill(&p, -w, -l, w, l, 6, dark, false);
                self.pill(&p, 1 - w, 2 - l, w - 1, l - 1, 5, paint, false);
                self.pill(&p, 3 - w, -8, w - 3, 5, 3, GLASS, false);
                self.pill(&p, 4 - w, -5, w - 4, 2, 2, CREAM, false);
            }
            1 => {
                // long nose, fins, a stripe
                self.slab(&p, -w, -l, w, 4 - l, dark);
                self.pill(&p, 1 - w, 1 - l, w - 1, l, 4, paint, false);
                self.slab(&p, -2, 1 - l, 2, l - 1, CREAM);
                self.pill(&p, 3 - w, -10, w - 3, 3, 3, GLASS, false);
                self.slab(&p, 4 - w, -7, w - 4, -2, paint);
            }
            2 => {
                // a box with a loaf on its roof
                self.pill(&p, -w, -l, w, l, 2, dark, false);
                self.slab(&p, 1 - w, l - 8, w - 1, l - 4, GLASS);
                self.slab(&p, 1 - w, 1 - l, w - 1, l - 9, CREAM);
                self.pill(&p, -5, -11, 5, 5, 4, ORANGE2, false);
                self.pill(&p, -4, -10, 3, 4, 3, BRASS, false);
            }
            3 => {
                self.pill(&p, -w, -l, w, l, 3, dark, false);
                self.slab(&p, 2 - w, 3 - l, w - 2, l - 6, paint);
                self.slab(&p, 1 - w, l - 5, w - 1, l - 2, GLASS);
                for f in [-18, -6, 6] {
                    self.slab(&p, -5, f, 5, f + 7, CREAM);
                }
                // its two poles
                self.slab(&p, -4, -l - 5, -3, 0, DARK);
                self.slab(&p, 3, -l - 5, 4, 0, DARK);
            }
            _ => {
                // big back wheels, a chimney
                self.slab(&p, -w - 2, 1 - l, w + 2, 12 - l, TYRE);
                self.pill(&p, -5, -l, 5, l, 2, paint, false);
                self.slab(&p, -7, 2 - l, 7, 0, dark);
                self.slab(&p, -4, 4 - l, 4, -3, CREAM);
                self.slab(&p, -1, 5, 2, 8, BLACK);
            }
        }
        if c.kind != 4 {
            self.slab(&p, 2 - w, l - 2, 5 - w, l, HEART);
            self.slab(&p, w - 5, l - 2, w - 2, l, HEART);
        }
        // the key on its back turns as it rolls; an empty car has none
        if c.driver != Driver::Nobody {
            let half = 2 + (sin(c.key * 2).abs() >> 12);
            self.slab(&p, -1, -l - 5, 1, -l, BRASS2);
            self.pill(&p, -half, -l - 8, half, -l - 4, 1, BRASS, false);
        }
    }
    /// A tin figure from above: feet, shoulders, head.
    fn figure(&mut self, x: i32, y: i32, heading: i32, stride: i32, coat: u8, sleeve: u8, hat: u8) -> Place {
        let p = self.place(x, y, heading);
        let shade = Place { x: p.x + 32, y: p.y + 32, ..p };
        self.pill(&shade, -6, -4, 6, 4, 2, BLACK, true);
        self.slab(&p, -4, -3 + stride, -1, 3 + stride, TYRE);
        self.slab(&p, 1, -3 - stride, 4, 3 - stride, TYRE);
        self.slab(&p, -7, -1 - stride, -4, 3 - stride, sleeve);
        self.slab(&p, 4, -1 + stride, 7, 3 + stride, sleeve);
        self.pill(&p, -5, -3, 5, 3, 2, coat, false);
        self.pill(&p, -3, -3, 3, 4, 2, SKIN, false);
        self.pill(&p, -3, -3, 3, 2, 2, hat, false);
        p
    }
    fn vacuum(&mut self, x: i32, y: i32, heading: i32, dizzy: bool, clock: u32) {
        let p = self.place(x, y, heading);
        let shade = (p.x + 48, p.y + 48);
        self.disc(shade.0, shade.1, 12, DARK);
        // brushes
        let turn = clock as i32 * 2600;
        for side in [-9, 9] {
            let (cx, cy) = p.at(side * 16, 9 * 16);
            let b = Place { x: cx, y: cy, s: sin(turn * side.signum()), c: cos(turn * side.signum()) };
            self.slab(&b, -5, -1, 5, 1, INK);
            self.slab(&b, -1, -5, 1, 5, INK);
        }
        self.disc(p.x, p.y, 12, VAC2);
        self.disc(p.x, p.y, 10, VAC);
        self.slab(&p, -7, 5, 7, 8, GLASS);
        let lamp = if dizzy { HEART } else if clock / 12 % 2 == 0 { WARN } else { MINT };
        self.disc(p.x, p.y, 4, lamp);
    }
    fn parcel(&mut self, x: i32, y: i32, heading: i32) {
        let p = self.place(x, y, heading);
        self.slab(&p, -6, -5, 6, 5, CARD3);
        self.slab(&p, -5, -4, 5, 4, CREAM);
        self.slab(&p, -1, -5, 1, 5, RED);
        self.slab(&p, -6, -1, 6, 1, RED);
    }
}

struct Line {
    b: [u8; 32],
    n: usize,
}
impl Write for Line {
    fn write_str(&mut self, s: &str) -> core::fmt::Result {
        for &c in s.as_bytes() {
            if self.n < self.b.len() {
                self.b[self.n] = c;
                self.n += 1;
            }
        }
        Ok(())
    }
}
fn line(a: core::fmt::Arguments) -> Line {
    let mut l = Line { b: [0; 32], n: 0 };
    let _ = l.write_fmt(a);
    l
}
impl Line {
    fn str(&self) -> &str {
        core::str::from_utf8(&self.b[..self.n]).unwrap_or("")
    }
}
fn centred(b: &mut Pixels, s: &str, y: i32, big: bool, colour: u8) {
    let font = if big { &hud::BIG } else { &hud::BOLD };
    let x = 160 - hud::width(s, font) / 2;
    hud::text(b, s, x + 1, y + 1, font, BLACK);
    hud::text(b, s, x, y, font, colour);
}

impl Game {
    /// Draws the town and the panel; returns the number of polygons.
    pub fn draw(&self, b: &mut Pixels) -> u32 {
        let (x, y) = ((self.cam_x >> 16) - 160, (self.cam_y >> 16) - VIEW / 2);
        let mut v = View { b, r: Raster::new(), x, y };
        v.ground(self);
        let playing = matches!(self.screen, Screen::Play | Screen::Pause);
        let seen = |wx: i32, wy: i32| {
            let (dx, dy) = ((wx >> 16) - x, (wy >> 16) - y);
            dx > -40 && dx < WIDTH as i32 + 40 && dy > -40 && dy < VIEW + 40
        };
        if playing {
            // the place to go: a ring that breathes, with the parcel or a letter box
            let (jx, jy) = (self.job.x << 16, self.job.y << 16);
            if seen(jx, jy) {
                let p = v.place(jx, jy, 0);
                let r = 20 + (sin(self.clock as i32 * 1024) >> 12);
                v.disc(p.x, p.y, r, if self.job.carrying { MINT } else { HEART });
                v.disc(p.x, p.y, r - 3, FELT);
                if self.job.carrying {
                    v.pill(&p, -8, -6, 8, 8, 3, RED2, false);
                    v.pill(&p, -7, -3, 7, 7, 2, RED, false);
                    v.slab(&p, -5, 1, 5, 3, BLACK);
                } else {
                    v.parcel(jx, jy, self.clock as i32 * 200);
                }
            }
        }
        for f in self.folk.iter().filter(|f| seen(f.x, f.y)) {
            let (coat, dark) = TIN[f.look as usize];
            if f.down > 0 {
                // on their back, rocking, stars around
                let p = v.place(f.x, f.y, f.heading + (sin(f.down as i32 * 1500) >> 2));
                v.pill(&p, -5, -11, 5, 2, 2, coat, false);
                v.slab(&p, -4, -15, -1, -11, TYRE);
                v.slab(&p, 1, -15, 4, -11, TYRE);
                v.pill(&p, -4, 1, 4, 9, 2, SKIN, false);
                for k in 0..3 {
                    let (dx, dy) = along(12 * 16, f.down as i32 * 900 + k * 21845);
                    v.disc(p.x + dx, p.y + dy, 2, HEART);
                }
            } else {
                let stride = sin((self.clock as i32 + f.look as i32 * 9) * 2000) >> 13;
                v.figure(f.x, f.y, f.heading, stride, coat, dark, dark);
            }
        }
        for c in self.cars.iter().filter(|c| seen(c.x, c.y)) {
            v.car(c);
        }
        for m in self.marbles.iter().filter(|m| m.life > 0) {
            let p = v.place(m.x, m.y, 0);
            v.disc(p.x, p.y, 4, BLUE2);
            v.disc(p.x - 8, p.y - 8, 2, SHINE);
        }
        for d in self.vacuums.iter().filter(|d| d.on && seen(d.x, d.y)) {
            v.vacuum(d.x, d.y, d.heading, d.dizzy > 0, self.clock);
        }
        if playing && self.riding.is_none() {
            // the postman: brass and blue, a satchel, and a key in the back
            let stride = if self.walking { sin(self.clock as i32 * 3600) >> 12 } else { 0 };
            let p = v.figure(self.x, self.y, self.heading, stride.clamp(-3, 3), BLUE, BRASS, BLUE2);
            v.slab(&p, -2, 1, 2, 3, BRASS);
            let half = 2 + (sin(self.clock as i32 * 700).abs() >> 12);
            v.slab(&p, -1, -6, 1, -3, BRASS2);
            v.pill(&p, -half, -9, half, -6, 1, BRASS, false);
            if self.job.carrying {
                let (dx, dy) = along(9 << 16, self.heading);
                v.parcel(self.x + dx, self.y + dy, self.heading);
            }
        }
        // buildings from the edges to the middle: the nearer one covers
        let mut order = [(0i32, 0u8); 32];
        let mut n = 0;
        for (i, q) in self.town.buildings[..self.town.count].iter().enumerate() {
            let (x0, y0) = (q.x as i32 * TILE - x, q.y as i32 * TILE - y);
            let (x1, y1) = (x0 + q.w as i32 * TILE, y0 + q.h as i32 * TILE);
            if x1 > 0 && y1 > 0 && x0 < WIDTH as i32 && y0 < VIEW && n < order.len() {
                let dx = (x0 - 160).max(160 - x1).max(0);
                let dy = (y0 - VIEW / 2).max(VIEW / 2 - y1).max(0);
                order[n] = (-(dx + dy), i as u8);
                n += 1;
            }
        }
        order[..n].sort_unstable();
        for &(_, i) in &order[..n] {
            v.building(&self.town.buildings[i as usize]);
        }
        if playing {
            self.arrow(&mut v);
        }
        let polygons = v.r.polygons;
        self.panel(b);
        self.words(b);
        polygons
    }
    /// Points from the postman to the place to go.
    fn arrow(&self, v: &mut View) {
        let (dx, dy) = (self.job.x - (self.x >> 16), self.job.y - (self.y >> 16));
        if hypot(dx, dy) < 90 {
            return;
        }
        let a = heading(dx, -dy);
        let (ox, oy) = along(46 << 16, a);
        let p = v.place(self.x + ox, self.y + oy, a);
        for (grow, colour) in [(2, BLACK), (0, if self.job.carrying { MINT } else { HEART })] {
            let g = grow * 16;
            let q = [p.at(0, 160 + g * 2), p.at(112 + g, -80 - g), p.at(0, -32 - g), p.at(-112 - g, -80 - g)];
            v.r.fill(v.b, &[q[0], q[1], q[2]], colour, false);
            v.r.fill(v.b, &[q[0], q[2], q[3]], colour, false);
        }
    }
    fn panel(&self, b: &mut Pixels) {
        rect(b, 0, VIEW, 320, HEIGHT as i32 - VIEW, INK);
        rect(b, 0, VIEW, 320, 1, BRASS);
        // the mainspring
        let left = (self.spring.max(0) * 92 / (SPRING * STEPS)).min(92);
        let low = self.spring < 15 * STEPS;
        rect(b, 6, VIEW + 5, 96, 9, BLACK);
        rect(b, 8, VIEW + 7, left, 5, if low && self.clock / 16 % 2 == 0 { WARN } else if low { RED2 } else { BRASS });
        for i in (0..left).step_by(6) {
            rect(b, 8 + i, VIEW + 7, 1, 5, BRASS2);
        }
        // marbles
        rect(b, 113, VIEW + 6, 7, 7, BLUE);
        rect(b, 114, VIEW + 7, 2, 2, SHINE);
        hud::text(b, line(format_args!("{}", self.pouch)).str(), 124, VIEW + 3, &hud::BOLD, WHITE);
        // how untidy
        for i in 0..4 {
            let on = i < self.level();
            let x = 150 + i * 13;
            rect(b, x, VIEW + 5, 10, 9, if on { VAC } else { DARK });
            rect(b, x + 3, VIEW + 8, 4, 3, if on && self.clock / 12 % 2 == 0 { WARN } else { BLACK });
        }
        hud::text(b, line(format_args!("x{}", (self.streak + 1).min(9))).str(), 212, VIEW + 3, &hud::BOLD, MINT);
        let s = line(format_args!("{:06}", self.score));
        hud::text(b, s.str(), 314 - hud::width(s.str(), &hud::BOLD), VIEW + 3, &hud::BOLD, WHITE);
    }
    fn words(&self, b: &mut Pixels) {
        let mut card = |y: i32, h: i32| {
            rect(b, 38, y, 244, h, INK);
            rect(b, 40, y + 2, 240, h - 4, BRASS);
            rect(b, 42, y + 4, 236, h - 8, RUG3);
        };
        match self.screen {
            Screen::Title => {
                card(28, 160);
                centred(b, "WINDUP POST", 40, true, HEART);
                centred(b, "Parcels for a town of toys", 62, false, WHITE);
                for (i, s) in ["UP go   DOWN stop, back", "BACK, PRINT  turn", "M  in and out of a car", "SHUTTER  marble / horn", "Mess calls the vacuums!"].iter().enumerate() {
                    centred(b, s, 84 + i as i32 * 15, false, CREAM);
                }
                if self.clock / 32 % 3 != 0 {
                    centred(b, "SHUTTER to start", 166, false, MINT);
                }
            }
            Screen::Pause => {
                card(80, 58);
                centred(b, "PAUSE", 90, true, HEART);
                centred(b, "any key: go on", 114, false, WHITE);
            }
            Screen::Over => {
                card(50, 118);
                centred(b, "WOUND DOWN", 62, true, HEART);
                centred(b, line(format_args!("{} delivered", self.delivered)).str(), 88, false, WHITE);
                centred(b, line(format_args!("score {}", self.score)).str(), 106, false, WHITE);
                centred(b, line(format_args!("best {}", self.best)).str(), 122, false, CREAM);
                centred(b, "SHUTTER: wind up again", 146, false, MINT);
            }
            Screen::Play => {
                if self.message_left > 0 {
                    centred(b, self.message, 8, true, if self.level() > 0 { WARN } else { WHITE });
                }
            }
        }
    }
}
