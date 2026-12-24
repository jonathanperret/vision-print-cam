//! The vehicles, built from boxes. Each part has a layer (drawn in that order) and within a layer the furthest comes first.
use crate::palette::{BODY, PART, part::*};
use crate::race::Racer;
use crate::render::{Frame, Pen, ROUND};
use drive_core::fixed::{cos, sin};

/// The racer's own colour, in the place of a part's.
const BODYWORK: u8 = 100;

/// Layer, colour, bottom (x0 x1 z0 z1) and its height, top and its height; 1/256 m.
struct Part(u8, u8, [i16; 4], i16, [i16; 4], i16);
/// Radius, half the width, and where: x (both sides), z.
struct Wheel(i16, i16, i16, i16);

struct Model {
    parts: &'static [Part],
    wheels: &'static [Wheel],
    /// Half length and half width, for the shadow.
    size: (i32, i32),
    /// A driver's seat: height and z.
    seat: Option<(i16, i16)>,
}

static MODELS: [Model; 8] = [
    // the little car
    Model {
        parts: &[
            Part(1, BODYWORK, [-215, 215, -420, 420], 70, [-205, 205, -410, 400], 235),
            Part(2, CHROME, [-200, 200, -450, -415], 90, [-200, 200, -450, -415], 140),
            Part(2, CHROME, [-200, 200, 415, 450], 90, [-200, 200, 415, 450], 140),
            Part(2, YELLOW, [-185, -115, 405, 424], 155, [-185, -115, 400, 416], 220),
            Part(2, YELLOW, [115, 185, 405, 424], 155, [115, 185, 400, 416], 220),
            Part(2, RED, [-200, -140, -432, -412], 155, [-200, -140, -428, -408], 220),
            Part(2, RED, [140, 200, -432, -412], 155, [140, 200, -428, -408], 220),
            Part(3, GLASS, [-190, 190, -330, 190], 235, [-150, 150, -270, 80], 375),
            Part(4, WHITE, [-158, 158, -280, 90], 375, [-140, 140, -260, 70], 405),
        ],
        wheels: &[Wheel(92, 45, 195, 270), Wheel(92, 45, 195, -270)],
        size: (440, 230), seat: None,
    },
    // the dumper
    Model {
        parts: &[
            Part(1, METAL, [-170, 170, -560, 540], 130, [-170, 170, -560, 540], 230),
            Part(2, YELLOW, [-250, 250, 240, 600], 220, [-250, 250, 240, 580], 420),
            Part(3, GLASS, [-230, 60, 260, 560], 420, [-220, 50, 280, 510], 620),
            Part(3, METAL, [100, 230, 280, 540], 420, [100, 230, 280, 540], 500),
            Part(4, YELLOW, [-240, 80, 250, 550], 620, [-240, 80, 250, 550], 660),
            Part(2, BODYWORK, [-260, 260, -560, 170], 270, [-340, 340, -680, 220], 580),
            Part(3, EARTH, [-310, 310, -640, 180], 580, [-120, 140, -340, -60], 760),
            Part(4, BODYWORK, [-340, 340, 190, 225], 580, [-340, 340, 200, 235], 700),
        ],
        wheels: &[Wheel(170, 75, 260, 390), Wheel(170, 75, 260, -330)],
        size: (640, 340), seat: None,
    },
    // the buggy
    Model {
        parts: &[
            Part(1, METAL, [-120, 120, -430, 420], 110, [-120, 120, -430, 420], 160),
            Part(2, BODYWORK, [-130, 130, 40, 480], 150, [-90, 90, 30, 300], 300),
            Part(2, BODYWORK, [-160, 160, -240, 60], 150, [-160, 160, -240, 60], 240),
            Part(2, CHROME, [-130, 130, -430, -260], 170, [-100, 100, -410, -270], 330),
            Part(4, METAL, [-150, -125, -250, -222], 240, [-130, -105, -210, -182], 560),
            Part(4, METAL, [125, 150, -250, -222], 240, [105, 130, -210, -182], 560),
            Part(4, METAL, [-150, -125, 30, 58], 240, [-130, -105, -20, 8], 560),
            Part(4, METAL, [125, 150, 30, 58], 240, [105, 130, -20, 8], 560),
            Part(5, BODYWORK, [-140, 140, -220, 20], 560, [-140, 140, -220, 20], 585),
            Part(5, YELLOW, [-200, 200, -480, -360], 440, [-200, 200, -500, -380], 465),
        ],
        wheels: &[Wheel(110, 45, 240, 360), Wheel(150, 75, 260, -320)],
        size: (460, 300), seat: Some((240, -90)),
    },
    // the bathtub
    Model {
        parts: &[
            Part(1, WHITE, [-150, 150, -360, 360], 130, [-235, 235, -470, 470], 380),
            Part(1, BODYWORK, [-216, 216, -442, 442], 260, [-226, 226, -456, 456], 310),
            Part(2, WHITE, [-250, 250, -490, 490], 380, [-255, 255, -495, 495], 410),
            Part(3, FOAM, [-205, 205, -440, 440], 408, [-205, 205, -440, 440], 414),
            Part(4, CHROME, [-90, 90, 440, 480], 410, [-90, 90, 440, 480], 450),
            Part(4, CHROME, [-20, 20, 400, 480], 450, [-20, 20, 360, 480], 560),
            Part(4, YELLOW, [-60, 60, 170, 310], 414, [-50, 50, 180, 290], 480),
            Part(4, YELLOW, [-36, 36, 240, 320], 480, [-32, 32, 244, 312], 550),
            Part(4, RED, [-20, 20, 318, 354], 496, [-16, 16, 312, 346], 518),
        ],
        wheels: &[Wheel(80, 32, 170, 320), Wheel(80, 32, 170, 0), Wheel(80, 32, 170, -320)],
        size: (480, 250), seat: Some((330, -230)),
    },
    // the snow scooter
    Model {
        parts: &[
            Part(1, TYRE, [-90, 90, -420, 120], 0, [-90, 90, -460, 160], 150),
            Part(1, METAL, [-200, -140, 160, 480], 0, [-200, -140, 160, 560], 40),
            Part(1, METAL, [140, 200, 160, 480], 0, [140, 200, 160, 560], 40),
            Part(1, METAL, [-175, 175, 290, 330], 40, [-120, 120, 290, 330], 170),
            Part(2, BODYWORK, [-150, 150, 0, 460], 140, [-100, 100, 0, 260], 340),
            Part(2, TYRE, [-90, 90, -440, 0], 150, [-80, 80, -400, 0], 270),
            Part(3, GLASS, [-90, 90, 130, 200], 335, [-80, 80, 80, 100], 470),
            Part(2, RED, [-70, 70, -470, -440], 170, [-70, 70, -470, -440], 230),
        ],
        wheels: &[], size: (500, 210), seat: Some((270, -170)),
    },
    // the hovercraft
    Model {
        parts: &[
            Part(1, TYRE, [-270, 270, -520, 480], 10, [-330, 330, -560, 540], 160),
            Part(2, BODYWORK, [-310, 310, -540, 520], 160, [-260, 260, -520, 420], 260),
            Part(3, GLASS, [-170, 170, -60, 330], 260, [-130, 130, -40, 200], 450),
            Part(4, WHITE, [-140, 140, -60, 210], 450, [-130, 130, -50, 190], 480),
            Part(3, METAL, [-60, 60, -440, -300], 260, [-60, 60, -440, -300], 440),
            Part(3, YELLOW, [-210, -190, -560, -470], 260, [-210, -190, -560, -470], 640),
            Part(3, YELLOW, [190, 210, -560, -470], 260, [190, 210, -560, -470], 640),
            Part(4, YELLOW, [-210, 210, -560, -470], 640, [-210, 210, -560, -470], 665),
        ],
        wheels: &[], size: (560, 330), seat: None,
    },
    // the speedboat
    Model {
        parts: &[
            Part(1, WHITE, [-130, 130, -500, 300], -30, [-240, 240, -520, 380], 180),
            Part(1, WHITE, [-130, 130, 300, 420], -30, [-240, 240, 380, 480], 180),
            Part(1, WHITE, [-70, 70, 420, 520], 30, [-150, 150, 480, 680], 190),
            Part(2, BODYWORK, [-240, 240, 60, 480], 180, [-220, 220, 80, 460], 230),
            Part(2, BODYWORK, [-150, 150, 480, 680], 188, [-110, 110, 470, 620], 228),
            Part(2, BODYWORK, [-240, 240, -520, 60], 180, [-240, 240, -520, 60], 215),
            Part(3, GLASS, [-190, 190, 60, 130], 225, [-160, 160, 0, 30], 370),
            Part(3, TYRE, [-80, 80, -600, -470], 120, [-80, 80, -620, -480], 400),
            Part(4, RED, [-85, 85, -620, -480], 400, [-70, 70, -600, -490], 440),
        ],
        wheels: &[], size: (600, 240), seat: Some((215, -170)),
    },
    // the helicopter
    Model {
        parts: &[
            Part(1, METAL, [-200, -170, -300, 340], 0, [-200, -170, -300, 340], 28),
            Part(1, METAL, [170, 200, -300, 340], 0, [170, 200, -300, 340], 28),
            Part(1, METAL, [-190, 190, 120, 150], 28, [-120, 120, 120, 150], 160),
            Part(1, METAL, [-190, 190, -160, -130], 28, [-120, 120, -160, -130], 160),
            Part(2, BODYWORK, [-170, 170, -260, 180], 150, [-190, 190, -280, 160], 460),
            Part(2, GLASS, [-160, 160, 180, 400], 170, [-180, 180, 160, 260], 450),
            Part(2, BODYWORK, [-60, 60, -760, -270], 330, [-50, 50, -760, -270], 440),
            Part(2, YELLOW, [-14, 14, -860, -720], 340, [-14, 14, -900, -800], 640),
            Part(3, BODYWORK, [-120, 120, -240, 120], 460, [-70, 70, -160, 60], 540),
            Part(4, METAL, [-24, 24, -70, -22], 540, [-24, 24, -70, -22], 620),
        ],
        wheels: &[], size: (560, 220), seat: None,
    },
];

pub fn size(kind: u8) -> (i32, i32) {
    MODELS[kind as usize].size
}

/// Colours of a box, S E N W top, from three shades.
fn shades(c: u8, who: u8) -> [u8; 5] {
    let (a, b, d) = if c == BODYWORK { (BODY + who * 3, BODY + who * 3 + 1, BODY + who * 3 + 2) } else { (PART + c * 2, PART + c * 2 + 1, PART + c * 2 + 1) };
    // of parts with two shades, the back is light: it is what one mostly sees
    [if c == BODYWORK { b } else { a }, d, d, b, a]
}

pub fn draw(pen: &mut Pen, f: &Frame, r: &Racer, time: u32) {
    let m = &MODELS[r.kind as usize];
    let far = f.o[2] > 75 * 256;
    // order: by layer, then from far to near
    // (one number for order and part, which is quick to sort)
    let mut order = [0i32; 24];
    let mut n = 0;
    let rank = |layer: u8, z: i32, i: u8| (layer as i32 * 4096 - (z - f.o[2]).clamp(-2000, 2000)) << 8 | i as i32;
    for (i, p) in m.parts.iter().enumerate() {
        let c = |a: usize, b: usize| (p.2[a] as i32 + p.2[b] as i32 + p.4[a] as i32 + p.4[b] as i32) / 4;
        let z = f.at(c(0, 1), (p.3 as i32 + p.5 as i32) / 2, c(2, 3))[2];
        order[n] = rank(p.0, z, i as u8);
        n += 1;
    }
    for (i, w) in m.wheels.iter().enumerate() {
        for side in 0..2 {
            let z = f.at(if side == 0 { -(w.2 as i32) } else { w.2 as i32 }, w.0 as i32, w.3 as i32)[2];
            order[n] = rank(1, z, 100 + (i * 2 + side) as u8);
            n += 1;
        }
    }
    if let Some((y, z)) = m.seat {
        // the driver belongs to the fourth layer: under a roof, behind or before what else stands there
        order[n] = rank(4, f.at(0, y as i32 + 100, z as i32)[2], 200);
        n += 1;
    }
    for i in 1..n {
        let (k, mut j) = (order[i], i);
        while j > 0 && order[j - 1] > k {
            order[j] = order[j - 1];
            j -= 1;
        }
        order[j] = k;
    }
    for i in order[..n].iter().map(|&k| k as u8) {
        if i == 200 {
            if let Some((y, z)) = m.seat {
                person(pen, f, y as i32, z as i32, r, time, far);
            }
            continue;
        }
        if i >= 100 {
            let w = &m.wheels[(i as usize - 100) / 2];
            let x = if i & 1 == 0 { -(w.2 as i32) } else { w.2 as i32 };
            let g = f.moved(x, w.0 as i32, w.3 as i32);
            wheel(pen, &if w.3 > 0 { g.turned(r.steer >> 4) } else { g }, w.0 as i32, w.1 as i32, i & 1 == 1, far);
            continue;
        }
        let p = &m.parts[i as usize];
        pen.taper(f, &p.2.map(i32::from), p.3 as i32, &p.4.map(i32::from), p.5 as i32, shades(p.1, r.who));
    }
    let metal = PART + 2 * METAL + 1;
    match r.kind {
        // what turns: the rotors, the fan
        7 => {
            for a in [time as i32 * 5200, time as i32 * 5200 + 0x4000] {
                let (s, c) = (sin(a), cos(a));
                let q = |l: i32, w: i32| f.at((s * l + c * w) >> 14, 625, -46 + ((c * l - s * w) >> 14));
                pen.face(&[q(-820, -34), q(-820, 34), q(820, 34), q(820, -34)], metal, false, false);
            }
            let t = time as i32 * 7000;
            let q = |a: i32, w: i32| f.at(24, 560 + ((sin(a) * w) >> 14), -830 + ((cos(a) * w) >> 14));
            pen.face(&[q(t, 170), q(t + 0x3800, 24), q(t + 0x8000, 170), q(t + 0xb800, 24)], metal, false, false);
        }
        5 => {
            for a in [time as i32 * 3100, time as i32 * 3100 + 0x4000] {
                let q = |a: i32, w: i32| f.at((sin(a) * w) >> 14, 455 + ((cos(a) * w) >> 14), -515);
                pen.face(&[q(a - 0x300, 175), q(a + 0x300, 175), q(a + 0x7d00, 175), q(a + 0x8300, 175)], metal, false, false);
            }
        }
        _ => {}
    }
}

fn wheel(pen: &mut Pen, f: &Frame, r: i32, half: i32, right: bool, far: bool) {
    let (tyre, dark, hub) = (PART + 2 * TYRE, PART + 2 * TYRE + 1, PART + 2 * CHROME);
    let k = r * 3 / 4;
    if far {
        pen.taper(f, &[-half, half, -k, k], -r, &[-half, half, -k, k], r, [dark, tyre, dark, tyre, tyre]);
        return;
    }
    // two crossed boxes make the tread, the disc outside closes it
    pen.taper(f, &[-half, half, -r, r], -r * 2 / 5, &[-half, half, -r, r], r * 2 / 5, [dark, tyre, dark, tyre, dark]);
    pen.taper(f, &[-half, half, -k, k], -k, &[-half, half, -k, k], k, [dark, tyre, dark, tyre, dark]);
    pen.taper(f, &[-half, half, -r * 2 / 5, r * 2 / 5], -r, &[-half, half, -r * 2 / 5, r * 2 / 5], r, [dark, tyre, dark, tyre, dark]);
    let x = if right { half + 2 } else { -half - 2 };
    let s = if right { 1 } else { -1 };
    let disc = |k: i32| ROUND.map(|p| f.at(x, p.1 * k / 16, s * p.0 * k / 16));
    pen.face(&disc(r), tyre, true, false);
    pen.face(&disc(r / 2), hub, true, false);
}

/// A driver: shoulders, a head too big for them, a helmet in the vehicle's colour. `y`: the seat.
fn person(pen: &mut Pen, f: &Frame, y: i32, z: i32, r: &Racer, time: u32, far: bool) {
    let body = shades(BODYWORK, r.who);
    let nod = if r.air > 6 { 30 } else { (sin(time as i32 * 900 + r.who as i32 * 9000) * 6) >> 14 };
    pen.taper(f, &[-85, 85, z - 60, z + 60], y, &[-100, 100, z - 50, z + 50], y + 150, [PART + 2 * WHITE; 5].map(|c| c + 1));
    let f = &f.moved(0, y + 150 + nod, z).turned(r.steer >> 4);
    pen.taper(f, &[-85, 85, -80, 90], 0, &[-85, 85, -80, 90], 110, shades(SKIN, 0));
    pen.taper(f, &[-98, 98, -100, 70], 70, &[-70, 70, -70, 50], 210, body);
    if !far {
        pen.taper(f, &[-80, 80, 88, 104], 60, &[-80, 80, 80, 98], 100, [PART + 2 * TYRE; 5]);
    }
}
