//! The eight circuits: a closed line through a few points, what the land around it looks like, and how heavy things are there.
use crate::palette::Rgb;
use crate::world::obj;

pub struct Theme {
    pub sky: Rgb,
    /// The horizon, which everything far away fades into.
    pub haze: Rgb,
    /// Two kinds of ground, and steep ground.
    pub ground: [Rgb; 3],
    pub road: [Rgb; 2],
    pub kerb: [Rgb; 2],
    pub water: [Rgb; 2],
    pub leaf: Rgb,
    pub stone: Rgb,
    pub hills: Rgb,
    pub stars: bool,
}
pub struct Track {
    pub name: &'static str,
    pub place: &'static str,
    /// Metres, on a square of 640.
    pub points: &'static [(i16, i16)],
    /// Ramps: where, in hundredths of the lap, and how high, in decimetres.
    pub jumps: &'static [(u8, u8)],
    pub theme: Theme,
    /// Hills: how high, in metres, and how wide, in cells.
    pub rough: (i32, i32),
    /// A mountain: x, z, radius, height, metres.
    pub mountain: Option<(i32, i32, i32, i32)>,
    /// Water (or lava) up to this height, 1/256 m.
    pub sea: i32,
    /// All of it on the water.
    pub afloat: bool,
    /// Half the width of the road, 1/256 m.
    pub half: i32,
    /// 1/65536 m/s2.
    pub gravity: i32,
    /// Hold of the ground, percent.
    pub grip: i32,
    pub laps: i32,
    /// What stands about: solid things, and what flies off when run into.
    pub solid: &'static [u8],
    pub soft: &'static [u8],
    /// Things on a hundred cells.
    pub dense: u32,
    /// Vehicles that can enter, a bit each, and the one proposed.
    pub allowed: u16,
    pub proposed: u8,
    /// What the commentators say first.
    pub intro: [&'static str; 2],
}

const DRY: i32 = i32::MIN;
const fn g(v: f64) -> i32 {
    (v * 65536.0) as i32
}
use crate::vehicles::{ALL, FLOATS, LAND};

pub static TRACKS: [Track; 8] = [
    Track {
        name: "LE BOCAGE", place: "Normandie",
        points: &[(110, 120), (100, 330), (170, 500), (300, 540), (375, 430), (300, 320), (400, 250), (530, 300), (560, 160), (430, 90), (260, 80)],
        jumps: &[(20, 30), (72, 36)],
        theme: Theme {
            sky: (64, 132, 220), haze: (190, 216, 232), ground: [(88, 160, 56), (108, 174, 62), (134, 112, 70)], road: [(128, 112, 92), (115, 101, 83)],
            kerb: [(232, 232, 220), (196, 48, 40)], water: [(48, 104, 176), (58, 118, 188)], leaf: (52, 124, 44), stone: (150, 146, 138), hills: (108, 152, 130), stars: false,
        },
        rough: (17, 13), mountain: None, sea: DRY, afloat: false, half: 1660, gravity: g(12.0), grip: 100, laps: 2,
        solid: &[obj::TREE, obj::TREE, obj::TREE, obj::HOUSE], soft: &[obj::COW, obj::COW, obj::CRATE], dense: 13, allowed: LAND, proposed: 0,
        intro: ["Bienvenue en Normandie ! Attention,\nles vaches ont la priorité.", "Il ne pleut pas. Profitez-en,\nça ne va pas durer."],
    },
    Track {
        name: "LE LAC AUX CANARDS", place: "Haute-Savoie",
        points: &[(320, 80), (160, 110), (90, 270), (190, 390), (110, 520), (260, 570), (400, 510), (370, 350), (500, 330), (560, 180), (450, 80)],
        jumps: &[],
        theme: Theme {
            sky: (76, 150, 226), haze: (204, 224, 236), ground: [(76, 146, 64), (92, 158, 72), (146, 140, 128)], road: [(96, 164, 204), (86, 148, 184)],
            kerb: [(240, 240, 240), (224, 96, 32)], water: [(36, 108, 172), (44, 120, 184)], leaf: (36, 104, 56), stone: (150, 150, 152), hills: (128, 150, 178), stars: false,
        },
        rough: (30, 9), mountain: None, sea: 0, afloat: true, half: 2300, gravity: g(12.0), grip: 100, laps: 2,
        solid: &[obj::FIR, obj::FIR, obj::TREE, obj::HOUSE], soft: &[obj::BUOY], dense: 22, allowed: FLOATS, proposed: 6,
        intro: ["Tout le monde a son maillot ?\nLe lac est à huit degrés.", "Les canards ont signé une pétition.\nPersonne ne l'a lue."],
    },
    Track {
        name: "LE COL DU NEZ QUI COULE", place: "Alpes",
        points: &[(100, 100), (90, 260), (205, 330), (100, 430), (130, 560), (290, 550), (340, 420), (470, 460), (560, 350), (430, 270), (540, 180), (450, 80), (270, 130)],
        jumps: &[(12, 34), (47, 40), (90, 30)],
        theme: Theme {
            sky: (92, 146, 208), haze: (222, 232, 242), ground: [(232, 238, 248), (218, 228, 244), (142, 142, 156)], road: [(176, 196, 222), (158, 176, 200)],
            kerb: [(208, 40, 40), (250, 250, 250)], water: [(120, 180, 220), (132, 190, 226)], leaf: (56, 108, 84), stone: (128, 130, 144), hills: (168, 186, 214), stars: false,
        },
        rough: (34, 12), mountain: None, sea: DRY, afloat: false, half: 1660, gravity: g(12.0), grip: 48, laps: 2,
        solid: &[obj::FIR, obj::FIR, obj::FIR, obj::ROCK, obj::HOUSE], soft: &[obj::SNOWMAN], dense: 19, allowed: LAND, proposed: 4,
        intro: ["Il fait moins douze. Monique refuse\nd'enlever ses moufles.", "Rappel : on ne lèche pas\nle poteau de départ, Gégé."],
    },
    Track {
        name: "LA GRANDE DUNE", place: "Sahara",
        points: &[(90, 320), (140, 490), (320, 560), (500, 520), (560, 370), (440, 260), (550, 130), (380, 80), (290, 200), (170, 110)],
        jumps: &[(15, 40), (40, 40), (66, 34)],
        theme: Theme {
            sky: (70, 140, 216), haze: (240, 222, 180), ground: [(226, 184, 106), (216, 172, 94), (182, 124, 72)], road: [(190, 142, 84), (171, 128, 76)],
            kerb: [(240, 236, 220), (40, 120, 160)], water: [(48, 150, 190), (58, 160, 198)], leaf: (72, 144, 60), stone: (184, 130, 84), hills: (222, 176, 116), stars: false,
        },
        rough: (28, 10), mountain: None, sea: DRY, afloat: false, half: 1780, gravity: g(12.0), grip: 78, laps: 2,
        solid: &[obj::CACTUS, obj::PALM, obj::ROCK], soft: &[obj::CRATE, obj::CRATE, obj::COW], dense: 8, allowed: LAND, proposed: 2,
        intro: ["Du sable, du sable et, là-bas,\nah non, c'est du sable.", "Quelqu'un a apporté un seau ?\nMoi, j'ai la pelle."],
    },
    Track {
        name: "LE VOLCAN PAS ÉTEINT", place: "quelque part au chaud",
        points: &[(130, 180), (80, 340), (150, 490), (310, 480), (420, 570), (555, 470), (505, 320), (560, 180), (420, 85), (300, 150)],
        jumps: &[(25, 36), (58, 44), (83, 36)],
        theme: Theme {
            sky: (84, 48, 60), haze: (196, 110, 72), ground: [(92, 78, 78), (82, 70, 72), (64, 54, 58)], road: [(132, 116, 108), (119, 104, 97)],
            kerb: [(252, 208, 64), (32, 28, 32)], water: [(248, 112, 24), (252, 152, 36)], leaf: (110, 88, 60), stone: (72, 62, 66), hills: (104, 56, 54), stars: false,
        },
        rough: (20, 9), mountain: Some((325, 325, 130, 74)), sea: -3 * 256, afloat: false, half: 1660, gravity: g(12.0), grip: 92, laps: 2,
        solid: &[obj::ROCK, obj::SPIRE, obj::ROCK], soft: &[obj::CRATE], dense: 13, allowed: LAND, proposed: 1,
        intro: ["Le volcan est éteint, m'a dit\nle monsieur qui courait très vite.", "Crème solaire indice huit mille\nobligatoire."],
    },
    Track {
        name: "LE LAGON BLEU-VERT", place: "Polynésie",
        points: &[(320, 70), (170, 90), (80, 230), (180, 350), (90, 480), (230, 570), (390, 510), (540, 560), (570, 400), (420, 350), (430, 230), (560, 160), (460, 70)],
        jumps: &[(33, 30), (70, 30)],
        theme: Theme {
            sky: (40, 148, 226), haze: (196, 236, 240), ground: [(240, 220, 160), (112, 184, 80), (170, 150, 110)], road: [(224, 196, 136), (202, 176, 122)],
            kerb: [(250, 250, 250), (232, 72, 120)], water: [(32, 172, 188), (48, 188, 200)], leaf: (48, 152, 56), stone: (150, 130, 110), hills: (90, 170, 160), stars: false,
        },
        rough: (15, 10), mountain: None, sea: 0, afloat: false, half: 2000, gravity: g(12.0), grip: 92, laps: 2,
        solid: &[obj::PALM, obj::PALM, obj::PALM, obj::ROCK], soft: &[obj::CRATE, obj::BUOY], dense: 17, allowed: FLOATS & !(1 << 6), proposed: 5,
        intro: ["Sable chaud, eau tiède,\ncoups de klaxon : les vacances !", "J'ai dit à Gégé qu'on travaillait.\nIl a gardé ses palmes."],
    },
    Track {
        name: "LA LUNE", place: "à gauche en sortant",
        points: &[(100, 160), (95, 400), (220, 540), (420, 560), (555, 450), (430, 350), (520, 215), (400, 85), (240, 100)],
        jumps: &[(22, 26), (55, 30), (85, 26)],
        theme: Theme {
            sky: (4, 4, 12), haze: (52, 52, 64), ground: [(166, 166, 172), (152, 152, 160), (112, 112, 122)], road: [(204, 200, 188), (184, 180, 169)],
            kerb: [(240, 208, 48), (40, 40, 48)], water: [(60, 60, 70), (66, 66, 76)], leaf: (120, 120, 130), stone: (130, 130, 138), hills: (100, 100, 110), stars: true,
        },
        rough: (22, 9), mountain: None, sea: DRY, afloat: false, half: 1780, gravity: g(4.8), grip: 80, laps: 2,
        solid: &[obj::ROCK, obj::ROCK, obj::SPIRE], soft: &[obj::ALIEN, obj::CRATE], dense: 9, allowed: LAND, proposed: 3,
        intro: ["Un petit pas pour l'homme,\nun grand tonneau pour la baignoire.", "On ne m'entend pas, Gégé :\nil n'y a pas d'air. Pratique."],
    },
    Track {
        name: "MARS ET ÇA REPART", place: "la planète, pas le mois",
        points: &[(80, 300), (120, 480), (250, 420), (330, 560), (500, 550), (565, 400), (420, 330), (560, 220), (470, 90), (320, 180), (180, 80)],
        jumps: &[(8, 36), (38, 40), (64, 36), (92, 36)],
        theme: Theme {
            sky: (120, 60, 44), haze: (228, 158, 110), ground: [(196, 92, 52), (184, 82, 46), (128, 56, 40)], road: [(222, 142, 92), (200, 128, 83)],
            kerb: [(80, 220, 120), (40, 40, 60)], water: [(90, 200, 90), (110, 214, 100)], leaf: (110, 70, 130), stone: (138, 66, 50), hills: (160, 82, 58), stars: false,
        },
        rough: (30, 9), mountain: None, sea: DRY, afloat: false, half: 1780, gravity: g(6.4), grip: 84, laps: 2,
        solid: &[obj::SPIRE, obj::ROCK, obj::CRYSTAL], soft: &[obj::ALIEN, obj::ALIEN, obj::CRATE], dense: 11, allowed: ALL & !(1 << 6), proposed: 7,
        intro: ["La planète rouge ! Ils auraient pu\npasser un coup d'éponge.", "Les petits hommes verts vendent\ndes merguez au virage trois."],
    },
];
