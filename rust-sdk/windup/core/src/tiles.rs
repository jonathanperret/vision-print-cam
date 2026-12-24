//! The ground, painted by the compiler: 32 x 32 pixels a tile.
use crate::palette::*;
use crate::town::tile;

pub type Tile = [u8; 1024];
pub static TILES: [Tile; tile::COUNT] = {
    let mut t = [[0; 1024]; tile::COUNT];
    let mut k = 0;
    while k < tile::COUNT {
        let mut i = 0;
        while i < 1024 {
            t[k][i] = paint(k as u8, i as i32 % 32, i as i32 / 32);
            i += 1;
        }
        k += 1;
    }
    t
};
const fn grain(x: i32, y: i32) -> i32 {
    (x * 7 + y * 13 + (x * y) % 11 * 5) % 23
}
const fn card(x: i32, y: i32) -> u8 {
    if grain(x, y) == 0 { CARD2 } else { CARD }
}
/// `edge`: pixels from the kerb; `along`: down the road.
const fn road(x: i32, y: i32, edge: i32, along: i32) -> u8 {
    if edge < 2 {
        CARD3
    } else if edge == 31 && along % 16 < 9 {
        TAPE
    } else {
        card(x, y)
    }
}
const fn paint(kind: u8, x: i32, y: i32) -> u8 {
    match kind {
        tile::RUG | tile::RUG_FLOWER => {
            let (dx, dy) = (x - 16, y - 16);
            let d = dx * dx + dy * dy;
            if kind == tile::RUG_FLOWER && d < 12 {
                HEART
            } else if kind == tile::RUG_FLOWER && d < 90 && (dx * dx * dy * dy < d * 7 || d < 40) {
                PETAL
            } else if (x + y) % 16 == 0 || (x - y + 32) % 16 == 0 {
                RUG2
            } else if (x ^ y) & 3 == 0 {
                RUG3
            } else {
                RUG
            }
        }
        tile::PAVEMENT => {
            if (x == 15 || y == 15) && (x + y) % 6 < 3 { STITCH } else if (x + 2 * y) % 9 == 0 { FELT2 } else { FELT }
        }
        tile::YARD => {
            if (x / 8 + y / 8) & 1 == 0 { YARD } else { YARD2 }
        }
        tile::ROAD_N => road(x, y, y, x),
        tile::ROAD_S => road(x, y, 31 - y, x),
        tile::ROAD_W => road(x, y, x, y),
        tile::ROAD_E => road(x, y, 31 - x, y),
        tile::BRIDGE_W => {
            if x < 3 { INK } else if y % 4 == 0 && x < (if y % 16 == 0 { 16 } else { 9 }) { INK } else if x == 31 { RULER2 } else { RULER }
        }
        tile::BRIDGE_E => {
            if x > 28 { INK } else if y % 4 == 0 && x > (if y % 16 == 0 { 15 } else { 22 }) { INK } else { RULER }
        }
        tile::RIVER => {
            let w = (x + [0, 1, 2, 3, 3, 2, 1, 0][(y / 4 % 8) as usize] * 2 + y) % 16;
            if w < 2 { SATIN2 } else if w == 8 { SATIN3 } else { SATIN }
        }
        tile::BLOCK => YARD2,
        _ => card(x, y),
    }
}
