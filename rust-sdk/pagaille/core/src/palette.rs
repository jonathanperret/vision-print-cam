//! The 256 colours, made again for each circuit. What stands on the land has four steps of haze; vehicles and instruments have none.
use crate::tracks::Theme;

pub type Rgb = (u8, u8, u8);
pub const HAZE: usize = 4;
/// Three grounds in five shades: `GROUND + m * 20 + shade * 4 + haze`.
pub const GROUND: u8 = 0;
/// Two road colours in three shades: `ROAD + r * 12 + shade * 4 + haze`.
pub const ROAD: u8 = 60;
/// `KERB + 4 * k`: two kerbs, two waters, white, the shadow of the road's middle.
pub const KERB: u8 = 84;
pub const WATER: u8 = 92;
pub const WHITE_LINE: u8 = 100;
pub const BLACK_LINE: u8 = 104;
/// Things: `THING + 4 * mat + haze`.
pub const THING: u8 = 108;
pub mod mat {
    pub const TRUNK: u8 = 0;
    pub const LEAF: u8 = 1;
    pub const LEAF_DARK: u8 = 2;
    pub const STONE: u8 = 3;
    pub const STONE_DARK: u8 = 4;
    pub const WALL: u8 = 5;
    pub const WALL_DARK: u8 = 6;
    pub const ROOF: u8 = 7;
    pub const ROOF_DARK: u8 = 8;
    pub const WHITE: u8 = 9;
    pub const BLACK: u8 = 10;
    pub const RED: u8 = 11;
    pub const YELLOW: u8 = 12;
    pub const GREEN: u8 = 13;
}
/// Six racers' colours, each light, middle, dark.
pub const BODY: u8 = 164;
/// Parts of vehicles, each light then dark: `PART + 2 * p`.
pub const PART: u8 = 182;
pub mod part {
    pub const GLASS: u8 = 0;
    pub const TYRE: u8 = 1;
    pub const METAL: u8 = 2;
    pub const CHROME: u8 = 3;
    pub const WHITE: u8 = 4;
    pub const SKIN: u8 = 5;
    pub const YELLOW: u8 = 6;
    pub const RED: u8 = 7;
    pub const FOAM: u8 = 8;
    pub const EARTH: u8 = 9;
    pub const COUNT: usize = 10;
}
pub const SHADOW: u8 = 202;
pub const DUST: u8 = 203;
/// From the top down.
pub const SKY: u8 = 204;
pub const SKIES: usize = 12;
pub const HILLS: u8 = 216;
pub const CLOUD: u8 = 217;
pub mod hud {
    pub const BLACK: u8 = 220;
    pub const WHITE: u8 = 221;
    pub const GREY: u8 = 222;
    pub const PANEL: u8 = 223;
    pub const YELLOW: u8 = 224;
    pub const RED: u8 = 225;
    pub const GREEN: u8 = 226;
    pub const BLUE: u8 = 227;
    pub const LIGHT: u8 = 228;
    pub const SKIN: u8 = 229;
    pub const HAIR: u8 = 230;
    pub const BROWN: u8 = 231;
    pub const ORANGE: u8 = 232;
}
pub static BODIES: [Rgb; 6] = [(236, 40, 44), (250, 196, 32), (40, 112, 236), (60, 190, 84), (244, 116, 24), (190, 80, 210)];

pub fn mix(a: Rgb, b: Rgb, t: i32) -> Rgb {
    let m = |x: u8, y: u8| ((x as i32 * (256 - t) + y as i32 * t) >> 8) as u8;
    (m(a.0, b.0), m(a.1, b.1), m(a.2, b.2))
}
/// Brighter or darker: 256 is as is.
fn lit(c: Rgb, l: i32) -> Rgb {
    let m = |x: u8| ((x as i32 * l) >> 8).min(255) as u8;
    (m(c.0), m(c.1), m(c.2))
}

pub fn build(t: &Theme, p: &mut [Rgb; 256]) {
    *p = [(0, 0, 0); 256];
    let mut hazy = |first: u8, c: Rgb| {
        for (i, h) in [0, 70, 140, 205].into_iter().enumerate() {
            p[first as usize + i] = mix(c, t.haze, h);
        }
    };
    for m in 0..3 {
        for (s, l) in [292, 274, 256, 226, 190].into_iter().enumerate() {
            hazy(GROUND + (m * 20 + s * 4) as u8, lit(t.ground[m], l));
        }
    }
    for r in 0..2 {
        for (s, l) in [276, 256, 224].into_iter().enumerate() {
            hazy(ROAD + (r * 12 + s * 4) as u8, lit(t.road[r], l));
        }
        hazy(KERB + r as u8 * 4, t.kerb[r]);
        hazy(WATER + r as u8 * 4, t.water[r]);
    }
    hazy(WHITE_LINE, (244, 244, 244));
    hazy(BLACK_LINE, (28, 28, 32));
    let things = [
        (104, 76, 52), t.leaf, lit(t.leaf, 184), t.stone, lit(t.stone, 176), (236, 222, 194), (186, 170, 148), (190, 78, 52), (142, 56, 42),
        (246, 246, 248), (34, 32, 36), (226, 44, 40), (252, 206, 48), (96, 210, 80),
    ];
    for (i, c) in things.into_iter().enumerate() {
        hazy(THING + i as u8 * 4, c);
    }
    for (i, c) in BODIES.into_iter().enumerate() {
        for (k, l) in [276, 224, 164].into_iter().enumerate() {
            p[BODY as usize + i * 3 + k] = lit(c, l);
        }
    }
    let parts: [Rgb; part::COUNT] = [(120, 176, 208), (52, 52, 58), (132, 136, 146), (220, 226, 234), (246, 246, 244), (244, 188, 148), (252, 208, 40), (232, 36, 32), (150, 214, 244), (138, 98, 62)];
    for (i, c) in parts.into_iter().enumerate() {
        p[PART as usize + i * 2] = c;
        p[PART as usize + i * 2 + 1] = lit(c, 180);
    }
    p[SHADOW as usize] = (20, 24, 32);
    p[DUST as usize] = mix(t.road[0], (255, 255, 255), 90);
    for i in 0..SKIES {
        p[SKY as usize + i] = mix(t.sky, t.haze, (i * 256 / (SKIES - 1)) as i32);
    }
    p[HILLS as usize] = mix(t.hills, t.haze, 90);
    p[CLOUD as usize] = if t.stars { (250, 250, 230) } else { mix(t.haze, (255, 255, 255), 170) };
    for (i, c) in [
        (hud::BLACK, (0, 0, 0)), (hud::WHITE, (255, 255, 255)), (hud::GREY, (120, 124, 134)), (hud::PANEL, (28, 32, 48)), (hud::YELLOW, (255, 216, 48)), (hud::RED, (232, 44, 44)),
        (hud::GREEN, (92, 220, 96)), (hud::BLUE, (44, 92, 200)), (hud::LIGHT, (200, 206, 218)), (hud::SKIN, (246, 194, 156)), (hud::HAIR, (250, 220, 110)), (hud::BROWN, (112, 70, 40)),
        (hud::ORANGE, (250, 140, 30)),
    ] {
        p[i as usize] = c;
    }
}
