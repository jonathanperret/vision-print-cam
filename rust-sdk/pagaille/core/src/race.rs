//! A race: up to six vehicles on a circuit, how they move, who is where, and what they run into.
use crate::vehicles::{KINDS, Medium};
use crate::world::{CELL, N, Obj, World, obj, self_at};
use alloc::vec::Vec;
use drive_core::fixed::{Rng, cos, div, heading, hypot, mul, q, sin, wrap};

pub const RACERS: usize = 6;
/// Steps the turbo lasts when full.
pub const TURBO: i32 = 64 * 3;

#[derive(Clone, Copy, Default, Debug)]
pub struct Controls {
    /// -65536 (left) to 65536.
    pub steer: i32,
    pub gas: bool,
    pub brake: bool,
    pub turbo: bool,
}

/// Lengths 1/65536 m, speeds 1/65536 m/s.
#[derive(Clone, Copy, Default)]
pub struct Racer {
    pub kind: u8,
    /// Place on the grid, which is also its colour and name: 0 is the player.
    pub who: u8,
    pub x: i32,
    pub y: i32,
    pub z: i32,
    pub vx: i32,
    pub vy: i32,
    pub vz: i32,
    /// 1/256 of an angle step.
    pub heading: i32,
    pub pitch: i32,
    pub roll: i32,
    pub steer: i32,
    /// Forward speed, and sideways.
    pub speed: i32,
    pub slide: i32,
    /// Steps off the ground, and how many the last hop took.
    pub air: u32,
    pub on_road: bool,
    pub wet: bool,
    pub turbo: i32,
    pub boosting: bool,
    /// The last point of the road passed, laps done (-1 before the start line), and how far to the right of the middle, 1/256 m.
    pub at: usize,
    pub lap: i32,
    pub side: i32,
    pub finish: Option<u32>,
    pub lap_start: u32,
    pub best: u32,
    /// Of the others: where across the road they like to be, how good they are, percent.
    lane: i32,
    skill: i32,
    /// Steps without getting anywhere.
    pub stuck: u32,
    /// Place now, 0 first.
    pub place: usize,
    /// Turns over itself after a big bump, steps left.
    pub spin: i32,
}

/// Something knocked into the air.
#[derive(Clone, Copy, Default)]
pub struct Debris {
    pub kind: u8,
    pub x: i32,
    pub y: i32,
    pub z: i32,
    vx: i32,
    vy: i32,
    vz: i32,
    pub left: u32,
}

/// What the commentators and the speaker may care about.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Event {
    /// The player ran into something solid, how hard (0..3).
    Crash(u8, u8),
    /// The player sent this flying.
    Knocked(u8),
    /// Two vehicles touched, the player's one of them.
    Bump(u8),
    /// The player landed after so many steps.
    Landed(u32),
    Splash,
    Lap(i32),
    Finished,
    Overtook(u8),
    Overtaken(u8),
    Rescued,
}

pub struct Race {
    pub racers: [Racer; RACERS],
    pub count: usize,
    pub laps: i32,
    pub time: u32,
    pub gone: Vec<bool>,
    pub debris: [Debris; 6],
    next_debris: usize,
    pub events: [Option<Event>; 6],
    /// Percent added to the others' speed.
    pub level: i32,
    rng: Rng,
}

impl Race {
    pub fn new() -> Self {
        Race { racers: [Racer::default(); RACERS], count: 0, laps: 1, time: 0, gone: Vec::new(), debris: [Debris::default(); 6], next_debris: 0, events: [None; 6], level: 0, rng: Rng(1) }
    }

    /// Puts everybody on the grid, the player last.
    pub fn line_up(&mut self, w: &World, kinds: &[u8], level: i32, seed: u32) {
        self.count = kinds.len();
        self.laps = w.track.laps;
        self.time = 0;
        self.level = level;
        self.rng = Rng(seed | 1);
        self.gone.clear();
        self.gone.resize(N * N, false);
        self.debris = [Debris::default(); 6];
        self.events = [None; 6];
        let n = w.road.len();
        for i in 0..self.count {
            let row = if i == 0 { self.count - 1 } else { i - 1 };
            let at = n - 2 - row;
            let side = if self.count == 1 { 0 } else if row % 2 == 0 { -800 } else { 800 };
            let skill = if i == 0 { 0 } else { crate::vehicles::DRIVERS[i - 1].1 };
            let mut r = Racer { kind: kinds[i], who: i as u8, lap: -1, turbo: TURBO / 2, lane: [0, -500, 450, 0, -250, 600][i], skill, place: row, ..Racer::default() };
            r.put(w, at, side);
            self.racers[i] = r;
        }
    }

    fn event(&mut self, e: Event) {
        if let Some(s) = self.events.iter_mut().find(|s| s.is_none()) {
            *s = Some(e);
        }
    }

    /// One 64th of a second. `player`: None lets the player's vehicle drive itself.
    pub fn step(&mut self, w: &World, player: Option<Controls>) {
        self.events = [None; 6];
        self.time += 1;
        let lead = self.racers[0].progress(w);
        for i in 0..self.count {
            let mut r = self.racers[i];
            let (c, percent) = match player.filter(|_| i == 0) {
                Some(c) => (c, 100),
                None => {
                    // the others wait a little for the player, and hurry a little when behind
                    let gap = if player.is_some() { (lead - r.progress(w)).clamp(-14, 14) } else { 0 };
                    (r.pilot(w, &mut self.rng, self.time), 95 + self.level + r.skill + gap * 6 / 10)
                }
            };
            let was = (r.air, r.wet);
            r.drive(w, &c, percent);
            let bumped = self.obstacles(w, &mut r);
            if i == 0 {
                if was.0 > 24 && r.air == 0 {
                    self.event(Event::Landed(was.0));
                }
                if r.wet && !was.1 && r.speed.abs() > q(6.0) && matches!(KINDS[r.kind as usize].medium, Medium::Wheels) {
                    self.event(Event::Splash);
                }
                if let Some((kind, hard)) = bumped {
                    self.event(Event::Crash(kind, hard));
                }
            }
            let laps = r.lap;
            r.follow(w);
            if r.lap > laps {
                self.lap(&mut r, i);
            }
            // nobody stays in a hole for long
            let slow = r.speed.abs() < q(2.0) && c.gas;
            r.stuck = if slow || r.side.abs() > 60 * 256 { r.stuck + 1 } else { 0 };
            if r.stuck > 64 * 3 {
                r.rescue(w);
                if i == 0 {
                    self.event(Event::Rescued);
                }
            }
            self.racers[i] = r;
        }
        self.touch();
        self.rank(w);
        for d in self.debris.iter_mut().filter(|d| d.left > 0) {
            d.left -= 1;
            d.vy -= w.track.gravity >> 6;
            d.x += d.vx >> 6;
            d.y += d.vy >> 6;
            d.z += d.vz >> 6;
            let floor = w.height(d.x >> 8, d.z >> 8) << 8;
            if d.y < floor {
                d.y = floor;
                d.vy = d.vy.abs() / 2;
                d.vx = d.vx * 3 / 4;
                d.vz = d.vz * 3 / 4;
            }
        }
    }

    fn lap(&mut self, r: &mut Racer, i: usize) {
        if r.lap > 0 && r.finish.is_none() {
            let t = self.time - r.lap_start;
            r.best = if r.best == 0 { t } else { r.best.min(t) };
            if r.lap >= self.laps {
                r.finish = Some(self.time);
            }
            if i == 0 {
                self.event(if r.finish.is_some() { Event::Finished } else { Event::Lap(r.lap) });
            }
        }
        r.lap_start = self.time;
    }

    fn rank(&mut self, w: &World) {
        let mut key = [0i64; RACERS];
        for i in 0..self.count {
            let r = &self.racers[i];
            key[i] = match r.finish {
                Some(t) => (1 << 40) - t as i64,
                // to the metre: how far along the piece of road it is on
                None => r.progress(w) as i64 * 4096 + r.along(w) as i64,
            };
        }
        let before = self.racers[0].place;
        for i in 0..self.count {
            self.racers[i].place = (0..self.count).filter(|&j| key[j] > key[i] || (key[j] == key[i] && j < i)).count();
        }
        let now = self.racers[0].place;
        if self.time > 64 * 6 && self.racers[0].finish.is_none() && now != before {
            let other = |p: usize| self.racers[1..self.count].iter().find(|r| r.place == p).map_or(1, |r| r.who);
            self.event(if now < before { Event::Overtook(other(now + 1)) } else { Event::Overtaken(other(now - 1)) });
        }
    }

    /// Solid things stop, soft things fly. Says what was hit, and how hard.
    fn obstacles(&mut self, w: &World, r: &mut Racer) -> Option<(u8, u8)> {
        let (x, z) = (r.x >> 8, r.z >> 8);
        let mut hit = None;
        for cz in (z - 1500).max(0) / CELL..=((z + 1500) / CELL).min(N as i32 - 1) {
            for cx in (x - 1500).max(0) / CELL..=((x + 1500) / CELL).min(N as i32 - 1) {
                let k = cz as usize * N + cx as usize;
                let o: Obj = w.objs[k];
                if o.kind == obj::NONE || self.gone[k] {
                    continue;
                }
                let (ox, oz) = (cx * CELL + o.x as i32 * 16, cz * CELL + o.z as i32 * 16);
                let (dx, dz) = (x - ox, z - oz);
                let reach = o.radius() + 330;
                if dx.abs() > reach || dz.abs() > reach {
                    continue;
                }
                let d = hypot(dx, dz).max(1);
                if d > reach || (r.y >> 8) - w.height(ox, oz) > o.height() {
                    continue;
                }
                if o.soft() {
                    self.gone[k] = true;
                    let up = q(5.0) + (r.speed.abs() >> 2);
                    self.debris[self.next_debris] = Debris {
                        kind: o.kind, x: ox << 8, y: w.height(ox, oz) << 8, z: oz << 8,
                        vx: r.vx * 5 / 4, vy: mul(up, w.track.gravity / 24 + q(0.5)), vz: r.vz * 5 / 4, left: 64 * 4,
                    };
                    self.next_debris = (self.next_debris + 1) % self.debris.len();
                    r.vx = r.vx * 7 / 8;
                    r.vz = r.vz * 7 / 8;
                    if r.who == 0 {
                        self.event(Event::Knocked(o.kind));
                    }
                    continue;
                }
                let (nx, nz) = ((dx << 14) / d, (dz << 14) / d);
                r.x = (ox + ((nx * reach) >> 14)) << 8;
                r.z = (oz + ((nz * reach) >> 14)) << 8;
                let into = ((r.vx as i64 * nx as i64 + r.vz as i64 * nz as i64) >> 14) as i32;
                if into < 0 {
                    let back = -into * 3 / 2;
                    r.vx += ((back as i64 * nx as i64) >> 14) as i32;
                    r.vz += ((back as i64 * nz as i64) >> 14) as i32;
                    if -into > q(2.0) {
                        let hard = (-into / q(7.0)).min(3) as u8;
                        if hard >= 2 {
                            r.vy = r.vy.max(q(3.0));
                            r.spin = 48;
                        }
                        hit = Some((o.kind, hard));
                    }
                }
            }
        }
        hit
    }

    /// Vehicles push each other, the heavy ones more.
    fn touch(&mut self) {
        for i in 0..self.count {
            for j in i + 1..self.count {
                let (a, b) = (self.racers[i], self.racers[j]);
                let (dx, dz) = ((b.x - a.x) >> 8, (b.z - a.z) >> 8);
                let reach = 760;
                if dx.abs() > reach || dz.abs() > reach || (a.y - b.y).abs() > q(2.0) {
                    continue;
                }
                let d = hypot(dx, dz).max(1);
                if d >= reach {
                    continue;
                }
                let (nx, nz) = ((dx << 14) / d, (dz << 14) / d);
                let (ma, mb) = (KINDS[a.kind as usize].mass, KINDS[b.kind as usize].mass);
                let part = |v: i32, m: i32| v * m / (ma + mb);
                let push = |v: i32, n: i32| ((v as i64 * n as i64) >> 14) as i32;
                let gap = (reach - d) << 7;
                let into = (((a.vx - b.vx) as i64 * nx as i64 + (a.vz - b.vz) as i64 * nz as i64) >> 14) as i32;
                // in 1/64 of the units, for the products
                let kick = if into > 0 { into / 64 * 90 / 64 } else { 0 };
                let ra = &mut self.racers[i];
                ra.x -= push(part(gap, mb), nx);
                ra.z -= push(part(gap, mb), nz);
                ra.vx -= push(part(kick, mb) * 64, nx);
                ra.vz -= push(part(kick, mb) * 64, nz);
                let o = &mut self.racers[j];
                o.x += push(part(gap, ma), nx);
                o.z += push(part(gap, ma), nz);
                o.vx += push(part(kick, ma) * 64, nx);
                o.vz += push(part(kick, ma) * 64, nz);
                if i == 0 && into > q(1.5) {
                    self.event(Event::Bump(b.who));
                }
            }
        }
    }

    /// The player's horn: whoever is close ahead moves over.
    pub fn horn(&mut self, w: &World) {
        let (me, mine) = (self.racers[0], self.racers[0].progress(w));
        for r in &mut self.racers[1..self.count] {
            if (0..4).contains(&(r.progress(w) - mine)) {
                r.lane = if me.side > r.side { -w.track.half * 2 / 3 } else { w.track.half * 2 / 3 };
            }
        }
    }
}
impl Default for Race {
    fn default() -> Self {
        Self::new()
    }
}

impl Racer {
    pub fn angle(&self) -> i32 {
        self.heading >> 8 & 0xffff
    }
    pub fn kmh(&self) -> i32 {
        // a kind lie: everything feels faster than it is
        mul(self.speed.abs(), q(4.4)) >> 16
    }
    /// Points of the road passed since the first start.
    pub fn progress(&self, w: &World) -> i32 {
        self.lap * w.road.len() as i32 + self.at as i32
    }
    /// 1/256 m beyond the point passed last.
    fn along(&self, w: &World) -> i32 {
        let s = &w.road[self.at];
        let (dx, dz) = ((self.x >> 8) - s.x, (self.z >> 8) - s.z);
        ((dx as i64 * sin(s.heading) as i64 + dz as i64 * cos(s.heading) as i64) >> 14).clamp(-2000, 4000) as i32
    }
    fn put(&mut self, w: &World, at: usize, side: i32) {
        let s = &w.road[at];
        let (x, z) = self_at(s, side);
        (self.x, self.z, self.y) = (x << 8, z << 8, w.height(x, z) << 8);
        self.heading = s.heading << 8;
        (self.vx, self.vy, self.vz, self.speed, self.slide, self.air, self.stuck, self.spin) = (0, 0, 0, 0, 0, 0, 0, 0);
        self.at = at;
        self.side = side;
    }
    pub fn rescue(&mut self, w: &World) {
        self.put(w, self.at, self.lane.clamp(-300, 300));
        self.y += q(3.0); // put down by a crane nobody sees
    }

    /// Finds the point of the road just passed, looking only a little ahead: cutting across the fields does not count.
    fn follow(&mut self, w: &World) {
        let n = w.road.len();
        let (x, z) = (self.x >> 8, self.z >> 8);
        let far = |i: usize| {
            let s = &w.road[i % n];
            let (dx, dz) = ((x - s.x) as i64, (z - s.z) as i64);
            dx * dx + dz * dz
        };
        let (mut best, mut least) = (0i32, far(self.at));
        for k in -2..=4i32 {
            let d = far((self.at as i32 + n as i32 + k) as usize);
            if d < least {
                (best, least) = (k, d);
            }
        }
        let to = self.at as i32 + best;
        if to >= n as i32 {
            self.lap += 1;
        } else if to < 0 {
            self.lap -= 1;
        }
        self.at = to.rem_euclid(n as i32) as usize;
        let s = &w.road[self.at];
        self.side = (((x - s.x) as i64 * cos(s.heading) as i64 - (z - s.z) as i64 * sin(s.heading) as i64) >> 14) as i32;
        self.on_road = self.side.abs() < w.track.half + 200;
    }

    /// The other drivers' heads.
    fn pilot(&mut self, w: &World, rng: &mut Rng, time: u32) -> Controls {
        let n = w.road.len();
        if (time + self.who as u32 * 50) % 400 == 0 {
            self.lane = rng.below(w.track.half as u32) as i32 - w.track.half / 2;
        }
        let v = self.speed >> 16;
        let s = &w.road[(self.at + 2 + v.max(0) as usize / 14) % n];
        let (x, z) = self_at(s, self.lane);
        let off = wrap(heading(x - (self.x >> 8), z - (self.z >> 8)) - self.angle());
        let want = w.road[(self.at + 1) % n].speed + self.skill / 2;
        Controls { steer: (off * 14).clamp(-65536, 65536), gas: v < want.max(3) && (off.abs() < 0x2800 || v < 5), brake: v > want + 3, turbo: false }
    }

    fn drive(&mut self, w: &World, c: &Controls, percent: i32) {
        let k = &KINDS[self.kind as usize];
        let a = self.angle();
        let (s, co) = (sin(a) as i64, cos(a) as i64);
        let mut f = ((self.vx as i64 * s + self.vz as i64 * co) >> 14) as i32;
        let mut r = ((self.vx as i64 * co - self.vz as i64 * s) >> 14) as i32;
        let (gh, gx, gz) = w.ground(self.x >> 8, self.z >> 8);
        self.wet = w.wet(self.x >> 8, self.z >> 8);
        let flying = k.medium == Medium::Air;
        let loose = self.air > 3 && !flying;
        // what is under it: percent of its speed, of its hold
        let (fast, hold) = match (k.medium, self.wet) {
            (Medium::Air, _) => (100, 100),
            (Medium::Hover, _) => (if self.on_road { 100 } else { k.rough }, 100),
            (Medium::Boat, true) | (Medium::Tub, true) => (if self.on_road { 100 } else { 80 }, 80),
            (Medium::Boat, false) => (k.rough, 60),
            (Medium::Wheels, true) => (22, 60),
            (_, false) => (if self.on_road { 100 } else { k.rough }, if self.on_road { w.track.grip } else { w.track.grip * 3 / 4 }),
        };
        let mut top = (k.top / 100) * fast / 100 * percent;
        let mut pull = k.pull;
        self.boosting = c.turbo && self.turbo > 0;
        if self.boosting {
            self.turbo -= 1;
            top = top / 4 * 5;
            pull = pull / 4 * 9;
        } else if self.turbo < TURBO {
            // fills by itself, slowly, and with hops and slides
            self.turbo += ((self.air > 6 && !flying) || (r.abs() > q(5.0) && self.on_road)) as i32 + (w.road.len() + self.at * 3).is_multiple_of(5) as i32;
        }
        // steering: a key is all or nothing, the wheel is not
        let quick = if c.steer.abs() < self.steer.abs() || (c.steer ^ self.steer) < 0 { 9000 } else { 5200 };
        self.steer += (c.steer - self.steer).clamp(-quick, quick);
        if !loose {
            if c.gas && !c.brake {
                if f < top {
                    f += mul(pull, div(top - f, top).min(q(1.0)) / 4 * 3 + q(0.25)) >> 6;
                }
            } else {
                f -= f >> 7;
            }
            if f > top {
                f -= (f - top) >> 5;
            }
            if c.brake {
                if f > q(0.5) {
                    f = (f - (q(17.0) * hold.max(50) / 100 >> 6)).max(0);
                } else if f > -q(7.0) {
                    f -= q(6.0) >> 6;
                }
            }
            r -= mul(r, k.grip / 100 * hold) >> 6;
            if !flying {
                // downhill helps, uphill does not
                let along = ((gx as i64 * s + gz as i64 * co) >> 14) as i32;
                let across = ((gx as i64 * co - gz as i64 * s) >> 14) as i32;
                f -= mul(w.track.gravity / 4 * 3, along) >> 6;
                r -= mul(w.track.gravity / 5 * 2, across) >> 6;
                if !c.gas && !c.brake && f.abs() < q(0.6) && along.abs() < q(0.3) {
                    f = 0;
                }
            }
        }
        self.speed = f;
        self.slide = r;
        self.vx = ((f as i64 * s + r as i64 * co) >> 14) as i32;
        self.vz = ((f as i64 * co - r as i64 * s) >> 14) as i32;
        // turning: little when slow, less when very fast, a bit in the air
        let bite = div(f.abs().min(q(7.0)), q(7.0));
        let calm = q(1.0) - div(f.abs().min(q(40.0)), q(40.0)) / 3;
        let mut yaw = mul(mul(mul(k.turn, self.steer), bite), calm);
        if f < 0 {
            yaw = -yaw;
        }
        if loose {
            yaw /= 3;
        }
        if hold < 60 && !loose {
            yaw = yaw / 8 * 7;
        }
        self.heading = (self.heading + mul(yaw, 10430 * 4)) & 0xff_ffff;

        self.x += self.vx >> 6;
        self.z += self.vz >> 6;
        let edge = (q(16.0), q(624.0));
        if self.x < edge.0 || self.x > edge.1 {
            self.x = self.x.clamp(edge.0, edge.1);
            self.vx = 0;
        }
        if self.z < edge.0 || self.z > edge.1 {
            self.z = self.z.clamp(edge.0, edge.1);
            self.vz = 0;
        }
        // up and down
        let ground = gh << 8;
        let rise = mul(gx, self.vx) + mul(gz, self.vz);
        if flying {
            // over the ground here and a little further on
            let ahead = w.height((self.x + self.vx / 2) >> 8, (self.z + self.vz / 2) >> 8) << 8;
            let want = ground.max(ahead) + q(4.2);
            self.vy += ((want - self.y) * 5 - self.vy * 4) >> 6;
            self.y = (self.y + (self.vy >> 6)).max(ground + q(0.8));
            self.air = 0;
        } else {
            self.vy -= w.track.gravity >> 6;
            self.y += self.vy >> 6;
            if self.y <= ground {
                self.y = ground;
                // steep things ahead throw it up, but not to the moon
                self.vy = rise.min(w.track.gravity / 4 * 3);
                self.air = 0;
            } else if self.y > ground + q(0.22) {
                self.air += 1;
            }
        }
        // how it lies
        let slope = |v: i32| mul(v.clamp(-q(1.0), q(1.0)), 9000);
        let (along, across) = (((gx as i64 * s + gz as i64 * co) >> 14) as i32, ((gx as i64 * co - gz as i64 * s) >> 14) as i32);
        let (pitch, roll) = if flying {
            (-mul(f, 130), mul(mul(self.steer, f), 170))
        } else if loose {
            (slope(div(self.vy, f.abs().max(q(8.0))) / 2), mul(self.steer, 900))
        } else {
            let lean = mul(mul(self.steer, f), 36);
            (slope(along) + if c.gas { 200 } else { 0 } - if c.brake && f > q(2.0) { 700 } else { 0 }, slope(-across) + if k.medium == Medium::Wheels { -lean } else { lean * 2 })
        };
        self.pitch += (pitch - self.pitch) >> 3;
        self.roll += (roll - self.roll) >> 3;
        self.spin = (self.spin - 1).max(0);
    }
}
