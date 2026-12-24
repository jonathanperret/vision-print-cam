//! The 256 colours. Materials of the town have five shades of haze each; time of day only changes the palette.

pub type Rgb = (u8, u8, u8);
/// Steps of haze for the town's materials.
pub const HAZE: usize = 5;

/// Materials of the town; the palette index is `m * 5 + haze`.
pub mod mat {
    pub const GRASS_A: u8 = 0;
    pub const GRASS_B: u8 = 1;
    pub const FOREST: u8 = 2;
    pub const FIELD: u8 = 3;
    pub const EARTH: u8 = 4;
    pub const ASPHALT: u8 = 5;
    pub const PAVE: u8 = 6;
    pub const PAVING: u8 = 7;
    pub const PLAZA: u8 = 8;
    pub const LINE: u8 = 9;
    pub const WATER: u8 = 10;
    pub const STONE: u8 = 11;
    pub const STONE_DARK: u8 = 12;
    /// Five wall colours, each lit then in shade.
    pub const WALL: u8 = 13;
    pub const ROOF: u8 = 23;
    pub const ROOF_DARK: u8 = 24;
    pub const SLATE: u8 = 25;
    pub const SLATE_DARK: u8 = 26;
    pub const WINDOW: u8 = 27;
    /// Windows with somebody at home: lit at night.
    pub const WINDOW_LIT: u8 = 28;
    pub const LEAF: u8 = 29;
    pub const LEAF_DARK: u8 = 30;
    pub const FIR: u8 = 31;
    pub const FIR_DARK: u8 = 32;
    pub const TRUNK: u8 = 33;
    pub const METAL: u8 = 34;
    /// Asphalt and pavement under a street lamp.
    pub const POOL: u8 = 35;
    pub const RED: u8 = 36;
    pub const BLUE: u8 = 37;
    pub const SHADOW: u8 = 38;
    pub const LAMP: u8 = 39;
    pub const COUNT: usize = 40;
}
/// Colours of cars, lamps and people: two shades of haze each, from 200.
pub const CAR: usize = 200;
pub mod paint {
    /// Five body colours, lit then in shade.
    pub const BODY: u8 = 0;
    pub const GLASS: u8 = 10;
    pub const TYRE: u8 = 11;
    pub const TAIL: u8 = 12;
    pub const BRAKE: u8 = 13;
    pub const AMBER: u8 = 14;
    pub const HEAD: u8 = 15;
    pub const COUNT: usize = 16;
}
/// Sky from the top down (6), then cloud, sun, far hills (2).
pub const SKY: u8 = 232;
pub const CLOUD: u8 = 238;
pub const SUN: u8 = 239;
pub const HILL: u8 = 240;
/// Fixed colours for the instruments.
pub mod hud {
    pub const BLACK: u8 = 242;
    pub const WHITE: u8 = 243;
    pub const GREY: u8 = 244;
    pub const PANEL: u8 = 245;
    pub const YELLOW: u8 = 246;
    pub const RED: u8 = 247;
    pub const GREEN: u8 = 248;
    pub const BLUE: u8 = 249;
    pub const ORANGE: u8 = 250;
    pub const DARK: u8 = 251;
    pub const LIGHT: u8 = 252;
    pub const SKIN: u8 = 253;
}

static TOWN: [Rgb; mat::COUNT] = [
    (112, 166, 76), (101, 155, 70), (62, 108, 56), (206, 184, 92), (168, 142, 80), (92, 94, 102), (172, 170, 166), (188, 180, 164), (208, 194, 162),
    (244, 244, 240), (74, 138, 196), (178, 172, 160), (140, 134, 126),
    (240, 222, 184), (204, 184, 148), (206, 120, 92), (166, 92, 70), (228, 186, 104), (188, 148, 78), (168, 188, 204), (130, 148, 166), (246, 244, 238), (204, 204, 204),
    (190, 84, 62), (150, 62, 46), (106, 114, 130), (80, 86, 100), (74, 96, 122), (96, 124, 152), (92, 158, 66), (62, 122, 50), (54, 112, 66), (36, 84, 50),
    (116, 84, 56), (70, 74, 80), (100, 102, 108), (206, 64, 56), (56, 104, 178), (64, 66, 74), (214, 214, 206),
];
static CARS: [Rgb; paint::COUNT] = [
    (214, 52, 44), (160, 34, 30), (58, 116, 200), (40, 82, 150), (240, 238, 232), (190, 190, 190), (246, 190, 50), (200, 148, 34), (72, 150, 112), (48, 110, 80),
    (58, 74, 92), (34, 34, 38), (150, 26, 26), (255, 60, 40), (255, 170, 30), (250, 248, 230),
];
static HUD: [Rgb; 12] = [(12, 12, 16), (255, 255, 255), (130, 134, 142), (34, 38, 50), (255, 214, 64), (236, 70, 58), (88, 206, 98), (86, 160, 240), (255, 150, 50),
    (22, 24, 32), (206, 210, 218), (236, 190, 156)];

/// The light at one time of day: sky top, horizon, factor on everything (256 = 1), how much lamps show (0..256).
struct Light {
    top: Rgb,
    horizon: Rgb,
    factor: (i32, i32, i32),
    lamps: i32,
}
/// Hours 0..24 by keys; between them the light changes evenly.
static HOURS: [(i32, Light); 8] = [
    (0, Light { top: (10, 14, 38), horizon: (34, 42, 76), factor: (72, 84, 128), lamps: 256 }),
    (5, Light { top: (14, 20, 50), horizon: (52, 58, 96), factor: (80, 90, 134), lamps: 256 }),
    (7, Light { top: (92, 132, 196), horizon: (244, 192, 150), factor: (226, 196, 180), lamps: 90 }),
    (9, Light { top: (78, 146, 226), horizon: (190, 218, 238), factor: (256, 250, 240), lamps: 0 }),
    (17, Light { top: (78, 142, 220), horizon: (196, 216, 230), factor: (256, 250, 238), lamps: 0 }),
    (19, Light { top: (74, 82, 150), horizon: (250, 170, 104), factor: (236, 184, 156), lamps: 120 }),
    (21, Light { top: (18, 24, 60), horizon: (74, 66, 104), factor: (92, 94, 138), lamps: 256 }),
    (24, Light { top: (10, 14, 38), horizon: (34, 42, 76), factor: (72, 84, 128), lamps: 256 }),
];

fn mix(a: Rgb, b: Rgb, t: i32) -> Rgb {
    let m = |x: u8, y: u8| (x as i32 + (((y as i32 - x as i32) * t) >> 8)) as u8;
    (m(a.0, b.0), m(a.1, b.1), m(a.2, b.2))
}

/// How much lamps show at `minutes` of the day, 0..256.
pub fn lamps(minutes: i32) -> i32 {
    light(minutes).lamps
}
fn light(minutes: i32) -> Light {
    let m = minutes.rem_euclid(1440);
    let i = HOURS.windows(2).position(|w| m < w[1].0 * 60).unwrap_or(HOURS.len() - 2);
    let (a, b) = (&HOURS[i], &HOURS[i + 1]);
    let t = (m - a.0 * 60) * 256 / ((b.0 - a.0) * 60);
    let l = |x: i32, y: i32| x + (((y - x) * t) >> 8);
    let (f, g) = (a.1.factor, b.1.factor);
    Light { top: mix(a.1.top, b.1.top, t), horizon: mix(a.1.horizon, b.1.horizon, t), factor: (l(f.0, g.0), l(f.1, g.1), l(f.2, g.2)), lamps: l(a.1.lamps, b.1.lamps) }
}

/// The keys' icons smoothed where what is behind them is known: from here, two shades for each of these (letters, behind).
pub const ICON_SHADES: u8 = 224;
pub const ICON_PAIRS: [(u8, u8); 3] = [(hud::LIGHT, hud::PANEL), (hud::WHITE, hud::PANEL), (hud::YELLOW, hud::BLUE)];

/// The palette at `minutes` after midnight.
pub fn build(minutes: i32, out: &mut [Rgb; 256]) {
    let l = light(minutes);
    let shine = |c: Rgb| {
        let m = |v: u8, f: i32| ((v as i32 * f) >> 8).min(255) as u8;
        (m(c.0, l.factor.0), m(c.1, l.factor.1), m(c.2, l.factor.2))
    };
    for m in 0..mat::COUNT {
        let mut c = shine(TOWN[m]);
        let glow = match m as u8 {
            mat::WINDOW_LIT => Some((255, 214, 122)),
            mat::POOL => Some((140, 128, 96)),
            mat::LAMP => Some((255, 240, 190)),
            _ => None,
        };
        if let Some(g) = glow {
            c = mix(c, g, l.lamps);
        }
        for h in 0..HAZE {
            // bright things show through haze better
            let t = [0, 26, 74, 134, 196][h] * if glow.is_some() { 3 } else { 4 } / 4;
            out[m * HAZE + h] = mix(c, l.horizon, t);
        }
    }
    for p in 0..paint::COUNT {
        let c = if p as u8 >= paint::BRAKE || p as u8 == paint::TAIL && l.lamps > 60 { mix(CARS[p], (255, 40, 30), if p as u8 == paint::TAIL { 90 } else { 0 }) } else { shine(CARS[p]) };
        out[CAR + p * 2] = c;
        out[CAR + p * 2 + 1] = mix(c, l.horizon, 96);
    }
    for i in 0..6 {
        out[SKY as usize + i] = mix(l.top, l.horizon, (i * i * 256 / 25) as i32);
    }
    out[CLOUD as usize] = mix(shine((250, 250, 252)), l.horizon, 70);
    out[SUN as usize] = if l.lamps == 256 { (232, 234, 220) } else { (255, 240, 176) };
    out[HILL as usize] = mix(shine((92, 126, 120)), l.horizon, 120);
    out[HILL as usize + 1] = mix(shine((82, 122, 92)), l.horizon, 84);
    for (i, c) in HUD.iter().enumerate() {
        out[hud::BLACK as usize + i] = *c;
    }
    for (i, (colour, behind)) in ICON_PAIRS.into_iter().enumerate() {
        for (n, t) in [85, 171].into_iter().enumerate() {
            out[ICON_SHADES as usize + 2 * i + n] = mix(out[behind as usize], out[colour as usize], t);
        }
    }
}
