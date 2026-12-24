//! The sheet printed after a shift: the portrait as a postage stamp, the figures, and the player's pictures. 384 dots across, greys,
//! 0 black to 255 white.
use crate::album::{PORTRAIT, PRINT_H, PRINT_W};
use crate::game::Game;
use crate::{Pixels, WIDTH, palette::colour};
use core::fmt::Write;

pub const DOTS: i32 = 384;
const HEAD: i32 = 172;
const ROW: i32 = 146;

struct Paper<'a>(&'a mut dyn FnMut(i32, i32, u8));
impl Paper<'_> {
    /// `at`: 0 from x on, 1 around it, 2 up to it.
    fn write(&mut self, g: &Game, s: &str, x: i32, y: i32, big: bool, at: i32, grey: u8) {
        let w = s.chars().count() as i32 * if big { 10 } else { 7 };
        g.album.letters(s, x - w * at / 2, y, big, &mut |x, y| (self.0)(x, y, grey));
    }
    fn fill(&mut self, x: i32, y: i32, w: i32, h: i32, grey: u8) {
        for j in y..y + h {
            for i in x..x + w {
                (self.0)(i, j, grey);
            }
        }
    }
    /// A kept picture, `w` x `h`, with a thin frame.
    fn picture(&mut self, from: &[u8], x: i32, y: i32, w: i32, h: i32) {
        self.fill(x - 2, y - 2, w + 4, h + 4, 0);
        for j in 0..h {
            let row = &from[(j * PRINT_H as i32 / h) as usize * PRINT_W..][..PRINT_W];
            for i in 0..w {
                (self.0)(x + i, y + j, light(row[(i * PRINT_W as i32 / w) as usize]));
            }
        }
    }
}
/// A print head makes greys darker than a screen does.
fn light(v: u8) -> u8 {
    (45 + v as u32 * 210 / 255) as u8
}
/// Lines of the sheet.
pub fn lines(g: &Game) -> usize {
    (HEAD + match g.album.seen() {
        0 => 240,
        1 | 2 => ROW,
        _ => 2 * ROW,
    } + 24) as usize
}
/// Composes the sheet on white paper: `set(x, y, grey)`. `town`: the last view, for a shift without pictures.
pub fn compose(g: &Game, town: &Pixels, set: &mut dyn FnMut(i32, i32, u8)) {
    let end = lines(g) as i32;
    let p = &mut Paper(set);
    p.fill(0, 0, DOTS, 34, 0);
    p.write(g, g.tr("* WINDUP POST *", "* POSTE À RESSORT *"), DOTS / 2, 7, true, 1, 255);
    // the stamp: a toothed edge around the portrait, or around the postman's key
    let (x, y, w, h) = (206, 48, 166, 116);
    p.fill(x, y, w, h, 0);
    p.fill(x + 2, y + 2, w - 4, h - 4, 255);
    for i in 0..=w / 8 {
        for yy in [y - 2, y + h - 3] {
            p.fill(x + i * 8, yy, 4, 5, 255);
        }
    }
    for i in 0..=h / 8 {
        for xx in [x - 2, x + w - 3] {
            p.fill(xx, y + i * 8, 5, 4, 255);
        }
    }
    if g.album.portrait {
        p.picture(&g.album.print[PORTRAIT], x + 17, y + 9, 132, 98);
    } else {
        let (cx, cy) = (x + w / 2, y + h / 2);
        for (dx, dy) in [(-22, -14), (22, -14)] {
            for r in -20..=20i32 {
                for c in -20..=20i32 {
                    if (100..=400).contains(&(r * r + c * c)) {
                        (p.0)(cx + dx + c, cy + dy + r, 0);
                    }
                }
            }
        }
        p.fill(cx - 4, cy - 14, 8, 50, 0);
    }
    let mut row = 72;
    let mut say = |p: &mut Paper, label: &str, n: u32| {
        let mut s = Number { b: [0; 10], n: 0 };
        let _ = write!(s, "{n}");
        p.write(g, label, 12, row - 11, false, 0, 0);
        p.write(g, core::str::from_utf8(&s.b[..s.n]).unwrap_or(""), 186, row - 14, true, 2, 0);
        row += 30;
    };
    say(p, g.tr("DELIVERED", "LIVRAISONS"), g.delivered);
    say(p, g.tr("SCORE", "SCORE"), g.score);
    say(p, g.tr("BEST", "RECORD"), g.best);
    say(p, g.tr("PICTURES HUNG", "PHOTOS"), g.album.hung as u32);
    match g.album.seen() {
        0 => {
            // the town, one dot for a pixel
            p.fill(30, HEAD, 324, 226, 0);
            for j in 0..222 {
                for i in 0..WIDTH {
                    let c = colour(town[j * WIDTH + i]);
                    let y = (77 * c.0 as u32 + 150 * c.1 as u32 + 29 * c.2 as u32) >> 8;
                    (p.0)(32 + i as i32, HEAD + 2 + j as i32, light(y as u8));
                }
            }
        }
        1 => p.picture(&g.album.print[0], 104, HEAD + 4, 176, 132),
        n => {
            for i in 0..n {
                let x = if n == 3 && i == 2 { 104 } else { 10 + (i as i32 % 2) * 188 };
                p.picture(&g.album.print[i], x, HEAD + 4 + i as i32 / 2 * ROW, 176, 132);
            }
        }
    }
    p.write(g, g.tr("carried by clockwork through a town of toys", "livré par ressort dans une ville de jouets"), DOTS / 2, end - 18, false, 1, 0);
}
struct Number {
    b: [u8; 10],
    n: usize,
}
impl Write for Number {
    fn write_str(&mut self, s: &str) -> core::fmt::Result {
        for (to, &c) in self.b[self.n..].iter_mut().zip(s.as_bytes()) {
            *to = c;
            self.n += 1;
        }
        Ok(())
    }
}
