//! ROCKS: rocks drift in from the right; UP/DOWN steer the ship, SHUTTER (held) fires. Big rocks split in two. Three ships;
//! the rocks get faster every 250 points. Positions are in 1/16 pixel.
use crate::{Shell, fx::Rng, pressed, ui};
use alloc::{format, vec::Vec};
use apx::display::{Idx, Rgb};
use apx::sound::{self, Note, Tone, Wave, note};
use apx::time::Instant;
use apx::{Key, println};
use embedded_graphics::{
    mono_font::ascii::{FONT_7X13, FONT_10X20},
    prelude::*,
    primitives::{Circle, PrimitiveStyle, PrimitiveStyleBuilder, Triangle},
};

const SHIP_X: i32 = 40;
const TOP: i32 = 22 * 16;
const BOTTOM: i32 = 222 * 16;

struct Rock {
    x: i32,
    y: i32,
    vx: i32,
    vy: i32,
    r: i32,
    tint: u8,
    seed: u32,
}
struct Shot {
    x: i32,
    y: i32,
}
struct Spark {
    x: i32,
    y: i32,
    vx: i32,
    vy: i32,
    life: u8,
    colour: Idx,
}

#[derive(PartialEq)]
enum Phase {
    Ready(Instant),
    Playing,
    Over(Instant),
}

static LEVEL_UP: [Note; 4] = [note(784, 70), note(988, 70), note(1175, 70), note(1568, 160)];
static GAME_OVER: [Note; 6] = [note(523, 160), note(494, 160), note(466, 160), note(440, 320), note(0, 80), note(220, 400)];

struct Game {
    rng: Rng,
    phase: Phase,
    y: i32,
    vy: i32,
    lives: u32,
    score: u32,
    level: u32,
    invulnerable: u32,
    cooldown: u32,
    spawn: i32,
    frame: u32,
    rocks: Vec<Rock>,
    shots: Vec<Shot>,
    sparks: Vec<Spark>,
    stars: Vec<(i32, i32, i32)>,
}

impl Game {
    fn new(seed: u32) -> Self {
        let mut rng = Rng::new(seed);
        let stars = (0..70).map(|i| (rng.range(0, 319), rng.range(22, 221), 1 + i % 3)).collect();
        Game {
            rng,
            phase: Phase::Ready(Instant::now()),
            y: 120 * 16,
            vy: 0,
            lives: 3,
            score: 0,
            level: 1,
            invulnerable: 0,
            cooldown: 0,
            spawn: 30,
            frame: 0,
            rocks: Vec::new(),
            shots: Vec::new(),
            sparks: Vec::new(),
            stars,
        }
    }

    fn burst(&mut self, x: i32, y: i32, n: u32, colours: &[Idx]) {
        for i in 0..n {
            let a = self.rng.next();
            let speed = 8 + self.rng.below(40) as i32;
            let (s, c) = (crate::fx::sin(a), crate::fx::cos(a));
            self.sparks.push(Spark { x, y, vx: c * speed >> 14, vy: s * speed >> 14, life: 12 + self.rng.below(18) as u8, colour: colours[i as usize % colours.len()] });
        }
    }

    fn step(&mut self, sh: &Shell) {
        self.frame += 1;
        let playing = self.phase == Phase::Playing;
        // Ship
        if playing {
            if sh.held(Key::Up) {
                self.vy -= 6;
            }
            if sh.held(Key::Down) {
                self.vy += 6;
            }
        }
        self.vy = self.vy * 7 / 8;
        self.y = (self.y + self.vy).clamp(TOP + 8 * 16, BOTTOM - 8 * 16);
        if self.cooldown > 0 {
            self.cooldown -= 1;
        }
        if playing && sh.held(Key::Shutter) && self.cooldown == 0 {
            self.shots.push(Shot { x: (SHIP_X + 12) * 16, y: self.y });
            self.cooldown = 6;
            sound::play(1, Tone::new(Wave::Pulse, 1400, 70).slide_to(500).volume(70));
        }
        self.invulnerable = self.invulnerable.saturating_sub(1);

        // Rocks come in faster as the level rises.
        if playing {
            self.spawn -= 1;
            if self.spawn <= 0 {
                let r = self.rng.range(7, 18);
                let speed = 18 + self.rng.range(0, 20) + self.level as i32 * 6;
                let tint = self.rng.below(4) as u8;
                let seed = self.rng.next();
                let y = self.rng.range(TOP + r * 16, BOTTOM - r * 16);
                let vy = self.rng.range(-6, 6);
                self.rocks.push(Rock { x: (330 + r) * 16, y, vx: -speed, vy, r, tint, seed });
                self.spawn = (46 - self.level as i32 * 4).max(12) + self.rng.range(0, 20);
            }
        }
        for r in &mut self.rocks {
            r.x += r.vx;
            r.y += r.vy;
            if r.y < TOP + r.r * 16 || r.y > BOTTOM - r.r * 16 {
                r.vy = -r.vy;
            }
        }
        for s in &mut self.shots {
            s.x += 9 * 16;
        }

        // Shots against rocks.
        let mut broken: Vec<usize> = Vec::new();
        self.shots.retain(|s| {
            if s.x > 330 * 16 {
                return false;
            }
            for (i, r) in self.rocks.iter().enumerate() {
                let (dx, dy) = ((s.x - r.x) >> 4, (s.y - r.y) >> 4);
                if dx * dx + dy * dy < r.r * r.r && !broken.contains(&i) {
                    broken.push(i);
                    return false;
                }
            }
            true
        });
        broken.sort_unstable_by(|a, b| b.cmp(a));
        for i in broken {
            let r = self.rocks.swap_remove(i);
            let before = self.score / 250;
            self.score += if r.r >= 12 { 25 } else { 10 };
            self.burst(r.x, r.y, 10, &[ui::YELLOW, ui::ACCENT, Idx(22)]);
            sound::play(2, Tone::new(Wave::Noise, 2400, 220).slide_to(150).volume(150));
            if r.r >= 12 {
                for dir in [-1, 1] {
                    let seed = self.rng.next();
                    self.rocks.push(Rock { x: r.x, y: r.y, vx: r.vx - 6, vy: dir * 14, r: r.r * 3 / 5, tint: r.tint, seed });
                }
            }
            if self.score / 250 > before {
                self.level += 1;
                sound::melody(0, &LEVEL_UP, Wave::Square, 110);
            }
        }
        self.rocks.retain(|r| r.x > -(r.r + 10) * 16);

        // Rocks against the ship.
        if playing && self.invulnerable == 0 {
            let hit = self.rocks.iter().position(|r| {
                let (dx, dy) = ((SHIP_X * 16 - r.x) >> 4, (self.y - r.y) >> 4);
                let d = r.r + 7;
                dx * dx + dy * dy < d * d
            });
            if let Some(i) = hit {
                let r = self.rocks.swap_remove(i);
                self.burst(SHIP_X * 16, self.y, 28, &[ui::RED, ui::ACCENT, ui::YELLOW, ui::WHITE]);
                let _ = r;
                self.lives -= 1;
                self.invulnerable = 75;
                sound::play(2, Tone::new(Wave::Noise, 700, 500).slide_to(40).volume(220));
                sound::play(3, Tone::new(Wave::Saw, 220, 400).slide_to(55).volume(120));
                if self.lives == 0 {
                    self.phase = Phase::Over(Instant::now());
                    sound::melody(0, &GAME_OVER, Wave::Triangle, 170);
                }
            }
        }
        if playing && self.frame % 30 == 0 {
            self.score += 1;
        }

        for p in &mut self.sparks {
            p.x += p.vx;
            p.y += p.vy;
            p.vy += 1;
            p.life = p.life.saturating_sub(1);
        }
        self.sparks.retain(|p| p.life > 0);
    }

    fn draw(&self, sh: &mut Shell, best: u32) {
        let fps = sh.fps_text();
        let f = &mut sh.board.frame;
        let _ = f.clear(ui::BLACK);
        for &(x, y, layer) in &self.stars {
            let x = (x - (self.frame as i32 * layer) / 2).rem_euclid(320);
            f.set(x, y, Idx(15 + layer as u8));
        }
        for r in &self.rocks {
            let (x, y) = (r.x >> 4, r.y >> 4);
            let base = 20 + r.tint * 2;
            let st = PrimitiveStyleBuilder::new().fill_color(Idx(base)).stroke_color(Idx(base + 1)).stroke_width(2).build();
            let _ = Circle::with_center(Point::new(x, y), (2 * r.r) as u32).into_styled(st).draw(f);
            for k in 0..3u32 {
                let a = r.seed.wrapping_add(k * 21_845).wrapping_add(self.frame * 300);
                let (cx, cy) = (x + crate::fx::cos(a) * r.r / 2 / 16384, y + crate::fx::sin(a) * r.r / 2 / 16384);
                let _ = Circle::with_center(Point::new(cx, cy), (r.r / 3).max(2) as u32).into_styled(PrimitiveStyle::with_fill(Idx(base + 1))).draw(f);
            }
        }
        for s in &self.shots {
            ui::fill(f, (s.x >> 4) - 4, (s.y >> 4) - 1, 8, 2, ui::YELLOW);
        }
        let blink = self.invulnerable > 0 && (self.invulnerable / 4) % 2 == 0;
        if self.lives > 0 && !blink {
            let (x, y) = (SHIP_X, self.y >> 4);
            let flame = 6 + (self.frame % 3) as i32 * 3;
            let _ = Triangle::new(Point::new(x - 10, y - 4), Point::new(x - 10 - flame, y), Point::new(x - 10, y + 4))
                .into_styled(PrimitiveStyle::with_fill(if self.frame % 2 == 0 { ui::ACCENT } else { ui::YELLOW }))
                .draw(f);
            let _ = Triangle::new(Point::new(x - 10, y - 8), Point::new(x + 12, y), Point::new(x - 10, y + 8))
                .into_styled(PrimitiveStyle::with_fill(ui::TEXT))
                .draw(f);
            ui::fill(f, x - 4, y - 2, 6, 4, ui::BLUE);
        }
        for p in &self.sparks {
            ui::fill(f, p.x >> 4, p.y >> 4, 2, 2, p.colour);
        }

        ui::header(f, "ROCKS", "");
        ui::text(f, &format!("SCORE {}  LEVEL {}", self.score, self.level), 80, 4, &FONT_7X13, ui::TEXT);
        let _ = fps;
        for i in 0..self.lives as i32 {
            let x = 304 - i * 14;
            let _ = Triangle::new(Point::new(x - 5, 6), Point::new(x + 6, 10), Point::new(x - 5, 14)).into_styled(PrimitiveStyle::with_fill(ui::TEXT)).draw(f);
        }
        match self.phase {
            Phase::Ready(_) => {
                ui::text_center(f, "GET READY", 160, 96, &FONT_10X20, ui::ACCENT);
                ui::text_center(f, "UP/DOWN steer   SHUTTER fire", 160, 124, &FONT_7X13, ui::TEXT);
            }
            Phase::Over(_) => {
                ui::fill(f, 70, 70, 180, 96, ui::SHADOW);
                ui::frame_rect(f, 70, 70, 180, 96, ui::ACCENT);
                ui::text_center(f, "GAME OVER", 160, 80, &FONT_10X20, ui::RED);
                ui::text_center(f, &format!("SCORE {}", self.score), 160, 108, &FONT_7X13, ui::TEXT);
                ui::text_center(f, &format!("BEST {}", best), 160, 124, &FONT_7X13, ui::DIM);
                ui::text_center(f, "SHUTTER again", 160, 144, &FONT_7X13, ui::ACCENT);
            }
            Phase::Playing => {}
        }
        ui::footer(f, "UP/DOWN steer  SHUTTER fire (hold)  BACK menu");
    }
}

pub fn run(sh: &mut Shell) {
    sh.enter(3);
    let mut pal = ui::base_palette();
    pal.gradient(16, 19, &[Rgb::new(40, 44, 60), Rgb::new(200, 210, 230)]); // stars by layer
    for (i, (a, b)) in [((104, 88, 72), (150, 130, 106)), ((90, 84, 96), (136, 128, 146)), ((120, 76, 56), (170, 116, 84)), ((80, 96, 88), (124, 146, 132))]
        .into_iter()
        .enumerate()
    {
        pal.set(20 + 2 * i as u8, Rgb::new(a.0, a.1, a.2));
        pal.set(21 + 2 * i as u8, Rgb::new(b.0, b.1, b.2));
    }
    sh.board.display.set_palette(&pal);
    let mut best = 0;
    let mut game = Game::new(apx::time::ticks() | 3);
    loop {
        let ev = sh.begin();
        if pressed(&ev, Key::Back) {
            return;
        }
        match game.phase {
            Phase::Ready(since) if since.ms_since() > 1500 => game.phase = Phase::Playing,
            Phase::Over(since) if since.ms_since() > 1000 && pressed(&ev, Key::Shutter) => {
                game = Game::new(apx::time::ticks() | 3);
            }
            _ => {}
        }
        let over_before = matches!(game.phase, Phase::Over(_));
        game.step(sh);
        if !over_before && matches!(game.phase, Phase::Over(_)) {
            best = best.max(game.score);
            println!("VPC-DEMO: ROCKS game over, score {}, level {}, best {}", game.score, game.level, best);
        }
        game.draw(sh, best);
        sh.end();
    }
}
