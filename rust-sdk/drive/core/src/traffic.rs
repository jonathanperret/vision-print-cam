//! Lanes for everybody: speed for the bends ahead, traffic lights, and the other cars.
use crate::city::EDGES;
use crate::fixed::{Rng, cos, heading, sin, sqrt, wrap};
use crate::map::{self, TILE};
use crate::render::CarView;

pub const CARS: usize = 14;
/// Where a car's middle stops on a junction's lane: with its nose just before the stop line.
pub const STOP: i32 = 2 * 256 + 180;
/// Steps of one round of the lights: green, yellow, red for all, then the other way.
const GREEN: u32 = 9 * 64;
const YELLOW: u32 = 2 * 64;
const PAUSE: u32 = 64;

/// 0 red, 1 yellow, 2 green for north-south and for east-west.
pub fn signal(time: u32) -> [u8; 2] {
    let half = GREEN + YELLOW + PAUSE;
    let t = time % (2 * half);
    let one = |t: u32| if t < GREEN { 2 } else if t < GREEN + YELLOW { 1 } else { 0 };
    if t < half { [one(t), 0] } else { [0, one(t - half)] }
}
/// The light for a car coming into junction lane `edge`.
pub fn light_for(edge: u16, time: u32) -> u8 {
    signal(time)[(EDGES[edge as usize].from & 1) as usize]
}

/// What may be driven now (1/256 m/s), given the bends in the next 48 m of a way. `side`: how much of a push to the side, 1/256 m/s2.
pub fn bend_speed(edge: u16, next: u16, s: i32, side: i32) -> i32 {
    let mut most = 40 * 256;
    let mut h = map::ahead(edge, next, s - 256).2;
    for i in 0..6 {
        let g = map::ahead(edge, next, s + (i + 1) * 5 * 256).2;
        let turn = wrap(g - h).abs();
        h = g;
        if turn > 200 {
            // radius = 5 m / angle; v2 = side * radius (angle in 65536ths: 10430 to the radian), braking 2 m/s2 until there
            let v2 = side as i64 * (5 * 256) as i64 * 10_430 / turn as i64 + (2 * 2 * 256 * i * 5 * 256) as i64;
            most = most.min(sqrt(v2 as u64) as i32);
        }
    }
    most
}

#[derive(Clone, Copy)]
pub struct Agent {
    pub edge: u16,
    pub next: u16,
    /// Along the lane, 1/256 m.
    pub s: i32,
    /// 1/256 m/s, and the speed it is heading for.
    pub v: i32,
    want: i32,
    /// Steps it has stood.
    stood: u16,
    colour: u8,
    van: bool,
    braking: bool,
    pub x: i32,
    pub z: i32,
    pub heading: i32,
}

pub struct Traffic {
    pub cars: [Agent; CARS],
    pub rng: Rng,
    /// Who may cross a junction without lights, by junction number: car + 1.
    holder: [u8; 64],
}

impl Traffic {
    pub fn new(seed: u32, player: (i32, i32)) -> Self {
        let blank = Agent { edge: 0, next: 0, s: 0, v: 0, want: 0, stood: 0, colour: 0, van: false, braking: false, x: -99_999, z: -99_999, heading: 0 };
        let mut t = Traffic { cars: [blank; CARS], rng: Rng(seed | 1), holder: [0; 64] };
        for i in 0..CARS {
            t.place(i, player, 30 * 256);
        }
        t
    }

    /// Puts car `i` on some lane at least `from` away from the player, not next to another car.
    fn place(&mut self, i: usize, player: (i32, i32), from: i32) {
        for _ in 0..30 {
            let edge = self.rng.below(EDGES.len() as u32) as u16;
            if EDGES[edge as usize].junction != 0 {
                continue;
            }
            let s = map::length(edge) / 2;
            let (x, z, h) = map::along(edge, s);
            let d = (x - player.0).abs().max((z - player.1).abs());
            if d < from || d > 210 * 256 || self.cars.iter().any(|c| (c.x - x).abs() + (c.z - z).abs() < 14 * 256) {
                continue;
            }
            let n = self.rng.next();
            let next = self.choose(edge);
            self.cars[i] = Agent {
                edge, next, s, v: 8 * 256, want: 8 * 256, stood: 0, colour: 1 + (n % 4) as u8, van: n >> 8 & 7 == 0, braking: false, x, z, heading: h,
            };
            return;
        }
    }
    fn choose(&mut self, edge: u16) -> u16 {
        let next = &EDGES[edge as usize].next;
        let n = next.iter().filter(|&&n| n != 0xffff).count() as u32;
        next[self.rng.below(n) as usize]
    }

    /// One step. `player`: x, z, heading, speed (1/256).
    pub fn step(&mut self, time: u32, player: (i32, i32, i32, i32)) {
        for i in 0..CARS {
            if time as usize % 8 == i % 8 {
                self.think(i, time, player);
            }
            let c = &mut self.cars[i];
            // 2 m/s2 up, 4 down (more when it must)
            if c.v < c.want {
                c.v = (c.v + 8).min(c.want);
            } else {
                c.v = (c.v - if c.want == 0 { 22 } else { 14 }).max(c.want);
            }
            c.braking = c.v > c.want || c.v == 0;
            c.s += c.v >> 6;
            let len = map::length(c.edge);
            if c.s >= len {
                let j = EDGES[c.edge as usize].junction as usize;
                if self.holder[j] == i as u8 + 1 {
                    self.holder[j] = 0;
                }
                let c = &mut self.cars[i];
                c.s -= len;
                c.edge = c.next;
                let next = self.choose(self.cars[i].edge);
                self.cars[i].next = next;
            }
            let c = &mut self.cars[i];
            // front and rear axle on the lane
            let (fx, fz, _) = map::ahead(c.edge, c.next, c.s + 330);
            let (rx, rz, _) = map::along(c.edge, c.s - 330);
            c.x = (fx + rx) / 2;
            c.z = (fz + rz) / 2;
            c.heading = heading(fx - rx, fz - rz);
        }
    }

    fn think(&mut self, i: usize, time: u32, player: (i32, i32, i32, i32)) {
        let c = self.cars[i];
        let e = &EDGES[c.edge as usize];
        let away = (c.x - player.0).abs().max((c.z - player.1).abs());
        // out of sight, or in a knot that does not come undone
        if away > 225 * 256 || c.stood > 45 * 8 || (c.stood > 25 * 8 && e.junction != 0 && c.s > STOP + 60) {
            let j = e.junction as usize;
            if self.holder[j] == i as u8 + 1 {
                self.holder[j] = 0;
            }
            self.place(i, (player.0, player.1), 130 * 256);
            return;
        }
        // 50 km/h where that is allowed, less in bends
        let limit = if e.limit > 50 { 17 * 256 } else { 11 * 256 + (i as i32 & 3) * 150 };
        let mut want = limit.min(bend_speed(c.edge, c.next, c.s, 2 * 256 + 128));
        // the junction ahead, or the one it is about to enter
        let entering = e.junction != 0 && c.s < STOP + 100;
        let coming = EDGES[c.next as usize].junction != 0 && e.junction == 0;
        if entering || coming {
            let (lane, to_stop) = if entering { (c.edge, STOP - c.s) } else { (c.next, map::length(c.edge) - c.s + STOP) };
            if to_stop < 34 * 256 && !self.may_go(i, lane, to_stop, time, player) {
                want = want.min(stop_speed(to_stop));
            }
        }
        want = want.min(self.behind(Some(i), Some(player), c.edge, c.next, c.s));
        let c = &mut self.cars[i];
        c.want = want;
        c.stood = if c.v == 0 { c.stood.saturating_add(1) } else { 0 };
    }

    /// Is anybody else on the junction of this lane?
    pub fn taken(&self, lane: u16) -> bool {
        let j = EDGES[lane as usize].junction;
        self.cars.iter().any(|c| EDGES[c.edge as usize].junction == j && c.s > STOP + 60 && c.s < map::length(c.edge) - 4 * 256)
    }
    /// Is somebody from a side street still on the junction of lane `lane`?
    pub fn crossing(&self, me: Option<usize>, lane: u16, player: Option<(i32, i32, i32, i32)>) -> bool {
        let e = &EDGES[lane as usize];
        let across = |c: &Agent| {
            let o = &EDGES[c.edge as usize];
            o.junction == e.junction && (o.from ^ e.from) & 1 == 1 && c.s > STOP + 60 && c.s < map::length(c.edge) - 6 * 256
        };
        player.is_some_and(|p| in_junction(lane, p) && wrap((p.2 - e.from as i32 * 0x4000) * 2).abs() > 0x4000)
            || self.cars.iter().enumerate().any(|(i, c)| Some(i) != me && across(c))
    }

    /// Is somebody coming towards a car at (x, z) that wants to turn left?
    pub fn oncoming(&self, me: Option<usize>, x: i32, z: i32, h: i32, player: Option<(i32, i32, i32, i32)>) -> bool {
        let (s, k) = (sin(h) >> 4, cos(h) >> 4);
        let towards = |ox: i32, oz: i32, oh: i32, v: i32| {
            let (dx, dz) = (ox - x, oz - z);
            wrap(oh - h - 0x8000).abs() < 0x1800
                && v > 256
                && dx.abs() + dz.abs() < 60 * 256
                && (4 * 256..46 * 256).contains(&((dx * s + dz * k) >> 10))
                && ((dx * k - dz * s) >> 10).abs() < 7 * 256
        };
        player.is_some_and(|p| towards(p.0, p.1, p.2, p.3)) || self.cars.iter().enumerate().any(|(i, o)| Some(i) != me && towards(o.x, o.z, o.heading, o.v))
    }

    /// The speed that keeps a distance to whoever is on the way ahead.
    pub fn behind(&self, me: Option<usize>, player: Option<(i32, i32, i32, i32)>, edge: u16, next: u16, s: i32) -> i32 {
        // two that wait for each other on a junction for a quarter of a minute: let one pass
        let ghost = me.is_some_and(|i| self.cars[i].stood > 15 * 8 && EDGES[edge as usize].junction != 0 && s > STOP + 60);
        // noses and tails of those near enough to matter, with their speeds
        let here = map::along(edge, s);
        let mut ends = [(0, 0, 0); 2 * CARS + 2];
        let mut n = 0;
        let mut add = |x: i32, z: i32, h: i32, v: i32| {
            if (x - here.0).abs() < 32 * 256 && (z - here.1).abs() < 32 * 256 {
                let (dx, dz) = ((sin(h) * 340) >> 14, (cos(h) * 340) >> 14);
                ends[n] = (x + dx, z + dz, v);
                ends[n + 1] = (x - dx, z - dz, v);
                n += 2;
            }
        };
        for (o, c) in self.cars.iter().enumerate() {
            if Some(o) != me && !ghost {
                add(c.x, c.z, c.heading, c.v);
            }
        }
        if let Some(p) = player {
            add(p.0, p.1, p.2, p.3);
        }
        for k in 1..=8 {
            let d = k * 3 * 256;
            let (x, z, _) = map::ahead(edge, next, s + d);
            for &(ox, oz, v) in &ends[..n] {
                let (dx, dz) = (ox - x, oz - z);
                if dx.abs() < 480 && dz.abs() < 480 && dx * dx + dz * dz < 480 * 480 {
                    return stop_speed(d - 5 * 256).max(if d > 7 * 256 { v } else { 0 });
                }
            }
        }
        40 * 256
    }

    /// May car `i` drive over the stop line of junction lane `lane`?
    fn may_go(&mut self, i: usize, lane: u16, to_stop: i32, time: u32, player: (i32, i32, i32, i32)) -> bool {
        let e = &EDGES[lane as usize];
        let c = self.cars[i];
        // how far it takes to stop at 3 m/s2
        let needs = c.v * c.v / (6 * 256);
        // turning left: those coming towards it go first, lights or not
        if e.turn == 3 && to_stop > -60 && to_stop < 12 * 256 && c.stood < 20 * 8 && self.oncoming(Some(i), c.x, c.z, c.heading, Some(player)) {
            return false;
        }
        if e.lights != 0 {
            match light_for(lane, time) {
                0 if to_stop > -60 => return false,
                1 if to_stop > needs => return false,
                _ => {}
            }
            if to_stop > -60 && to_stop < 12 * 256 && c.stood < 12 * 8 && self.crossing(Some(i), lane, Some(player)) {
                return false;
            }
            return true;
        }
        // no lights: one at a time; whoever waits long goes
        if to_stop < 8 * 256 {
            let me = i as u8 + 1;
            let h = &mut self.holder[e.junction as usize];
            if *h != 0 && *h != me {
                // is the holder still there?
                let o = &self.cars[*h as usize - 1];
                if EDGES[o.edge as usize].junction != e.junction && EDGES[o.next as usize].junction != e.junction {
                    *h = 0;
                }
            }
            if *h == 0 || c.stood > 8 * 8 {
                *h = me;
            }
            if *h != me || c.stood < 12 * 8 && to_stop > -60 && in_junction(lane, player) {
                return false;
            }
        }
        true
    }

    pub fn view(&self, i: usize, time: u32) -> CarView {
        let c = &self.cars[i];
        let blink = time / 22 & 1 == 0;
        let turn = match EDGES[c.edge as usize].junction {
            0 if map::length(c.edge) - c.s < TILE => EDGES[c.next as usize].turn,
            0 => 0,
            _ => EDGES[c.edge as usize].turn,
        };
        let y = map::height(c.x, c.z);
        let (dx, dz) = (sin(c.heading) >> 6, cos(c.heading) >> 6);
        CarView {
            x: c.x, y, z: c.z, heading: c.heading,
            // rise over 1 m, in angle steps
            pitch: (map::height(c.x + dx, c.z + dz) - y) * 41,
            colour: c.colour, van: c.van, brake: c.braking, left: blink && turn == 3, right: blink && turn == 1,
            ..CarView::default()
        }
    }
}
/// Is the player within 7 m of the middle of the junction of this lane?
fn in_junction(lane: u16, p: (i32, i32, i32, i32)) -> bool {
    let (x, z, _) = map::along(lane, 0);
    let (dx, dz) = crate::render::DIRS[(EDGES[lane as usize].from & 3) as usize];
    (p.0 - x - dx * 16 * 256).abs() < 7 * 256 && (p.1 - z - dz * 16 * 256).abs() < 7 * 256
}
/// The speed from which 2.5 m/s2 stop a car in `d` (1/256 m).
pub fn stop_speed(d: i32) -> i32 {
    if d <= 40 { 0 } else { sqrt(d as u64 * 5 * 256) as i32 }
}
