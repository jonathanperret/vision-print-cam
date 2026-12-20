//! SPACE: a starfield coming at you and a wireframe solid turning on three axes, all in integer arithmetic (Q14 sines from a
//! table, one divide per projected point). SHUTTER changes the solid, UP/DOWN the speed, M stops or starts the turning.
use crate::{Shell, fx, fx::Rng, pressed, ui};
use alloc::{format, vec::Vec};
use apx::Key;
use apx::display::{Idx, Rgb};
use apx::sound::{self, Tone, Wave};
use embedded_graphics::{
    mono_font::ascii::FONT_7X13,
    prelude::*,
    primitives::{Circle, Line, PrimitiveStyle},
};

struct Solid {
    name: &'static str,
    points: Vec<[i32; 3]>,
    edges: Vec<(usize, usize)>,
}

/// Edges are the pairs of points at the shortest distance (within 8 %): true of these three solids.
fn solid(name: &'static str, points: Vec<[i32; 3]>) -> Solid {
    let d2 = |a: &[i32; 3], b: &[i32; 3]| (0..3).map(|i| (a[i] - b[i]) * (a[i] - b[i])).sum::<i32>();
    let mut shortest = i32::MAX;
    for i in 0..points.len() {
        for j in i + 1..points.len() {
            shortest = shortest.min(d2(&points[i], &points[j]));
        }
    }
    let mut edges = Vec::new();
    for i in 0..points.len() {
        for j in i + 1..points.len() {
            if d2(&points[i], &points[j]) * 100 <= shortest * 108 {
                edges.push((i, j));
            }
        }
    }
    Solid { name, points, edges }
}

fn solids() -> [Solid; 3] {
    let mut cube = Vec::new();
    for i in 0..8 {
        cube.push([if i & 1 != 0 { 80 } else { -80 }, if i & 2 != 0 { 80 } else { -80 }, if i & 4 != 0 { 80 } else { -80 }]);
    }
    let octa = Vec::from([[120, 0, 0], [-120, 0, 0], [0, 120, 0], [0, -120, 0], [0, 0, 120], [0, 0, -120]]);
    // (0, +-1, +-phi) and its cyclic permutations; phi = 1.618 -> 106 / 66
    let (a, b) = (66, 106);
    let mut ico = Vec::new();
    for s1 in [-1, 1] {
        for s2 in [-1, 1] {
            ico.push([0, s1 * a, s2 * b]);
            ico.push([s1 * a, s2 * b, 0]);
            ico.push([s2 * b, 0, s1 * a]);
        }
    }
    [solid("CUBE", cube), solid("OCTAHEDRON", octa), solid("ICOSAHEDRON", ico)]
}

#[derive(Clone, Copy)]
struct Star {
    x: i32,
    y: i32,
    z: i32,
}

pub fn run(sh: &mut Shell) {
    sh.enter(2);
    let mut pal = ui::base_palette();
    pal.gradient(16, 31, &[Rgb::new(30, 34, 50), Rgb::new(255, 255, 255)]); // stars, far to near
    pal.gradient(32, 63, &[Rgb::new(255, 220, 120), Rgb::new(236, 110, 40), Rgb::new(80, 20, 40)]); // edges, near to far
    sh.board.display.set_palette(&pal);
    let solids = solids();
    let mut which = 2;
    let mut rng = Rng::new(apx::time::ticks() | 7);
    let mut stars: Vec<Star> = (0..240).map(|_| Star { x: rng.range(-4000, 4000), y: rng.range(-3000, 3000), z: rng.range(16, 1024) }).collect();
    let mut speed = 6;
    let mut spinning = true;
    let (mut ax, mut ay, mut az) = (0u32, 0u32, 0u32);
    let mut screen: Vec<(i32, i32, i32)> = Vec::new();
    loop {
        let ev = sh.begin();
        if pressed(&ev, Key::Back) {
            return;
        }
        if pressed(&ev, Key::Shutter) {
            which = (which + 1) % solids.len();
            sound::play(2, Tone::new(Wave::Saw, 180, 160).slide_to(900).volume(110));
        }
        if pressed(&ev, Key::Up) {
            speed = (speed + 2).min(24);
        }
        if pressed(&ev, Key::Down) {
            speed = (speed - 2).max(0);
        }
        if pressed(&ev, Key::M) {
            spinning = !spinning;
        }
        if spinning {
            ax = ax.wrapping_add(310);
            ay = ay.wrapping_add(470);
            az = az.wrapping_add(130);
        }

        let f = &mut sh.board.frame;
        let _ = f.clear(ui::BLACK);
        for s in stars.iter_mut() {
            s.z -= speed;
            if s.z < 16 {
                *s = Star { x: rng.range(-4000, 4000), y: rng.range(-3000, 3000), z: 1024 };
            }
            let (sx, sy) = (160 + s.x * 24 / s.z, 120 + s.y * 24 / s.z);
            let c = Idx(16 + (15 - (s.z * 15 / 1024)) as u8);
            f.set(sx, sy, c);
            if s.z < 200 {
                f.set(sx + 1, sy, c);
                f.set(sx, sy + 1, c);
                f.set(sx + 1, sy + 1, c);
            }
        }

        let solid = &solids[which];
        let (sx_, cx_) = (fx::sin(ax), fx::cos(ax));
        let (sy_, cy_) = (fx::sin(ay), fx::cos(ay));
        let (sz_, cz_) = (fx::sin(az), fx::cos(az));
        screen.clear();
        for p in &solid.points {
            let (x, y, z) = (p[0], p[1], p[2]);
            let (y, z) = ((y * cx_ - z * sx_) >> 14, (y * sx_ + z * cx_) >> 14);
            let (x, z) = ((x * cy_ + z * sy_) >> 14, (-x * sy_ + z * cy_) >> 14);
            let (x, y) = ((x * cz_ - y * sz_) >> 14, (x * sz_ + y * cz_) >> 14);
            let d = z + 420;
            screen.push((160 + x * 300 / d, 128 + y * 300 / d, z));
        }
        // Far edges first, so near ones are drawn over them.
        let mut order: Vec<(i32, usize, usize)> = solid.edges.iter().map(|&(a, b)| (screen[a].2 + screen[b].2, a, b)).collect();
        order.sort_unstable_by(|p, q| q.0.cmp(&p.0));
        for (depth, a, b) in order {
            let c = Idx(32 + ((depth + 260).clamp(0, 519) * 31 / 520) as u8);
            let _ = Line::new(Point::new(screen[a].0, screen[a].1), Point::new(screen[b].0, screen[b].1))
                .into_styled(PrimitiveStyle::with_stroke(c, 2))
                .draw(f);
        }
        for &(x, y, z) in &screen {
            let c = Idx(32 + ((z + 130).clamp(0, 259) * 31 / 260) as u8);
            let _ = Circle::with_center(Point::new(x, y), 6).into_styled(PrimitiveStyle::with_fill(c)).draw(f);
        }

        let fps = sh.fps_text();
        let f = &mut sh.board.frame;
        ui::header(f, "SPACE", &fps);
        ui::text(f, &format!("{}  {} EDGES  SPEED {}{}", solid.name, solid.edges.len(), speed, if spinning { "" } else { "  STOPPED" }), 8, 26, &FONT_7X13, ui::DIM);
        ui::footer(f, "SHUTTER solid  UP/DOWN speed  M turn  BACK menu");
        sh.end();
    }
}
