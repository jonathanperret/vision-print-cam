//! The toy town: 64 x 64 tiles of 32 pixels, 8 x 8 crossings, a ribbon for a river. Always the same town.
use drive_core::fixed::Rng;

pub const N: usize = 64;
pub const TILE: i32 = 32;
/// First tile of each road (two tiles wide), west to east and north to south.
pub const ROADS_X: [i32; 8] = [2, 11, 18, 27, 35, 42, 51, 60];
pub const ROADS_Y: [i32; 8] = [2, 9, 18, 25, 34, 43, 50, 60];
/// Rows of the river, crossed by every north-south road on a ruler.
const RIVER: core::ops::Range<i32> = 29..32;
/// Stretches of road left out: (crossing x, crossing y, true = the one going south, false = the one going east).
const CLOSED: [(usize, usize, bool); 7] =
    [(1, 1, false), (4, 2, false), (3, 5, true), (5, 1, true), (2, 6, false), (5, 5, false), (1, 4, true)];

pub mod tile {
    pub const RUG: u8 = 0;
    pub const RUG_FLOWER: u8 = 1;
    pub const PAVEMENT: u8 = 2;
    pub const YARD: u8 = 3;
    pub const JUNCTION: u8 = 4;
    pub const ROAD_N: u8 = 5; // north half of an east-west road
    pub const ROAD_S: u8 = 6;
    pub const ROAD_W: u8 = 7; // west half of a north-south road
    pub const ROAD_E: u8 = 8;
    pub const BRIDGE_W: u8 = 9;
    pub const BRIDGE_E: u8 = 10;
    /// From here on nothing can go there.
    pub const RIVER: u8 = 11;
    pub const BLOCK: u8 = 12;
    pub const COUNT: usize = 13;
}

/// A building, in tiles; `height` in pixels.
#[derive(Clone, Copy, Default)]
pub struct Building {
    pub x: u8,
    pub y: u8,
    pub w: u8,
    pub h: u8,
    pub height: u8,
    pub style: u8,
}

pub struct Town {
    pub tiles: [[u8; N]; N],
    pub buildings: [Building; 200],
    pub count: usize,
}

/// Steps to the north, east, south, west.
pub const DIRS: [(i32, i32); 4] = [(0, -1), (1, 0), (0, 1), (-1, 0)];

/// Is there a road from this crossing in this direction?
pub fn open(x: usize, y: usize, dir: usize) -> bool {
    let (x, y, south) = match dir {
        0 if y > 0 => (x, y - 1, true),
        1 if x < 7 => (x, y, false),
        2 if y < 7 => (x, y, true),
        3 if x > 0 => (x - 1, y, false),
        _ => return false,
    };
    !CLOSED.contains(&(x, y, south))
}
/// The middle of a crossing, in pixels.
pub fn crossing(x: usize, y: usize) -> (i32, i32) {
    ((ROADS_X[x] + 1) * TILE, (ROADS_Y[y] + 1) * TILE)
}

impl Town {
    pub fn build(&mut self) {
        let mut rng = Rng(0x51ed_270b);
        self.tiles = [[tile::PAVEMENT; N]; N];
        self.count = 0;
        // what lies between the roads
        for j in 0..7 {
            for i in 0..7 {
                let (x0, x1) = (ROADS_X[i] + 3, ROADS_X[i + 1] - 1);
                let (y0, y1) = (ROADS_Y[j] + 3, ROADS_Y[j + 1] - 1);
                if j == 3 {
                    continue; // the river
                }
                let park = rng.below(6) == 0;
                for y in y0..y1 {
                    for x in x0..x1 {
                        self.tiles[y as usize][x as usize] = if !park {
                            tile::YARD
                        } else if rng.below(4) == 0 {
                            tile::RUG_FLOWER
                        } else {
                            tile::RUG
                        };
                    }
                }
                if park {
                    continue;
                }
                let cut = |rng: &mut Rng, a: i32, b: i32| if b - a >= 4 && rng.below(4) != 0 { a + (b - a) / 2 } else { b };
                let (cx, cy) = (cut(&mut rng, x0, x1), cut(&mut rng, y0, y1));
                for (ya, yb) in [(y0, cy), (cy, y1)] {
                    for (xa, xb) in [(x0, cx), (cx, x1)] {
                        if xa < xb && ya < yb && rng.below(8) != 0 {
                            let height = 36 + rng.below(6) as u8 * 16;
                            let style = rng.below(6) as u8;
                            self.add(Building { x: xa as u8, y: ya as u8, w: (xb - xa) as u8, h: (yb - ya) as u8, height, style });
                        }
                    }
                }
            }
        }
        for y in RIVER {
            self.tiles[y as usize] = [tile::RIVER; N];
        }
        // roads
        for j in 0..8 {
            for i in 0..8 {
                let (x, y) = (ROADS_X[i], ROADS_Y[j]);
                for (dx, dy) in [(0, 0), (1, 0), (0, 1), (1, 1)] {
                    self.tiles[(y + dy) as usize][(x + dx) as usize] = tile::JUNCTION;
                }
                if i < 7 {
                    let shut = !open(i, j, 1);
                    for x in x + 2..ROADS_X[i + 1] {
                        self.tiles[y as usize][x as usize] = if shut { tile::RUG } else { tile::ROAD_N };
                        self.tiles[y as usize + 1][x as usize] = if shut { tile::RUG_FLOWER } else { tile::ROAD_S };
                    }
                }
                if j < 7 {
                    let shut = !open(i, j, 2);
                    for y in y + 2..ROADS_Y[j + 1] {
                        let (w, e) = match (shut, RIVER.contains(&y)) {
                            (true, true) => (tile::RIVER, tile::RIVER),
                            (true, false) => (tile::RUG_FLOWER, tile::RUG),
                            (false, true) => (tile::BRIDGE_W, tile::BRIDGE_E),
                            (false, false) => (tile::ROAD_W, tile::ROAD_E),
                        };
                        self.tiles[y as usize][x as usize] = w;
                        self.tiles[y as usize][x as usize + 1] = e;
                    }
                }
            }
        }
        // the skirting board all around
        let n = N as u8;
        for (x, y, w, h) in [(0, 0, n, 1), (0, n - 1, n, 1), (0, 1, 1, n - 2), (n - 1, 1, 1, n - 2)] {
            self.add(Building { x, y, w, h, height: 50, style: 6 });
        }
    }
    fn add(&mut self, b: Building) {
        for y in b.y..b.y + b.h {
            for x in b.x..b.x + b.w {
                self.tiles[y as usize][x as usize] = tile::BLOCK;
            }
        }
        self.buildings[self.count] = b;
        self.count += 1;
    }
    /// The tile at a place in pixels.
    #[inline]
    pub fn at(&self, x: i32, y: i32) -> u8 {
        let (x, y) = ((x >> 5) as usize, (y >> 5) as usize);
        if x < N && y < N { self.tiles[y][x] } else { tile::BLOCK }
    }
    pub fn solid(&self, x: i32, y: i32) -> bool {
        self.at(x, y) >= tile::RIVER
    }
}
