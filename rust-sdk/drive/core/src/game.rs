//! The drive itself: keys to pedals and wheel, the helping hand that keeps the lane, errands, the menu.
use crate::car::{Car, Controls};
use crate::city::{EDGES, MASK, NAMES, STREET};
use crate::fixed::{Rng, cos, hypot, mul, q, sin, wrap};
use crate::map::{self, OnLane, Surface, TILE};
use crate::palette::{self, Rgb};
use crate::render::{Camera, CarView, Renderer, Scene};
use crate::traffic::{self, CARS, STOP, Traffic, light_for, signal, stop_speed};
use crate::{Pixels, hud};

/// The keys that are down, as bits; the same bits as `apx`'s `KeySet`. One key or several.
#[derive(Clone, Copy, PartialEq, Eq, Default, Debug)]
pub struct Held(pub u8);
impl Held {
    pub const UP: u8 = 1;
    pub const DOWN: u8 = 2;
    pub const BACK: u8 = 4;
    pub const M: u8 = 8;
    pub const SHUTTER: u8 = 16;
    pub const PRINT: u8 = 32;
    pub const POWER: u8 = 64;
    pub fn has(self, key: u8) -> bool {
        self.0 & key != 0
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Screen {
    Title,
    Drive,
    Menu,
}

/// Lines of the menu.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Item {
    Go,
    Trip,
    Help,
    Light,
    Pedals,
    Tow,
    Postcard,
}
pub static ITEMS: [Item; 7] = [Item::Go, Item::Trip, Item::Help, Item::Light, Item::Pedals, Item::Tow, Item::Postcard];

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Settings {
    /// Errands instead of just driving about.
    pub errands: bool,
    /// 0 none, 1 keeps the lane and the distance, 2 drives by itself.
    pub help: u8,
    /// 0 day, 1 dusk, 2 night, 3 a whole day in twelve minutes.
    pub light: u8,
    /// UP is an accelerator to hold instead of choosing a cruising speed.
    pub pedals: bool,
}

/// Something to hear once.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Cue {
    Click,
    Deny,
    /// 1 light .. 3 hard.
    Bump(u8),
    Tick(bool),
    Parcel,
    Delivered,
    Bell,
}
/// What sounds all the time.
#[derive(Clone, Copy, Default, PartialEq, Eq, Debug)]
pub struct SoundState {
    pub engine_hz: u16,
    /// 0..255.
    pub engine: u8,
    pub road: u8,
    pub skid: u8,
    pub horn: bool,
}

#[derive(Clone, Copy, Debug)]
pub struct Errand {
    pub x: i32,
    pub z: i32,
    /// Street name.
    pub name: u8,
    /// The parcel is in the car.
    pub loaded: bool,
}

/// Points kept of the way driven, for the postcard: a point every 24 m, in 4 m.
pub const TRAIL: usize = 1024;

pub struct Game {
    pub screen: Screen,
    pub settings: Settings,
    pub item: usize,
    pub car: Car,
    pub traffic: Traffic,
    /// Steps since the start.
    pub time: u32,
    /// Time of day, 1/64 s.
    pub clock: i32,
    /// km/h to hold.
    pub cruise: i32,
    /// Seen from behind (0), or from the driver's seat (1).
    pub view: u8,
    pub errand: Option<Errand>,
    pub delivered: u32,
    /// The way chosen at the next junction: 0 none, 1 right, 3 left.
    pub turn: u8,
    /// Metres to the next junction, if one is near, and the way the lane takes there.
    pub junction: Option<(i32, u8)>,
    pub message: Option<(&'static str, u32)>,
    pub sign: (u8, u32),
    pub trail: [[u8; 2]; TRAIL],
    pub trail_len: usize,
    /// The postcard line was chosen: the image prints, if it can.
    pub wants_postcard: bool,
    pub can_print: bool,
    pub cues: [Option<Cue>; 4],
    pub lane: Option<(OnLane, u16)>,
    chosen: bool,
    wheel: i32,
    manual: u32,
    gas: i32,
    cam: i32,
    last: Held,
    since: u32,
    rng: Rng,
    pub renderer: Renderer,
    pub glyphs: hud::Glyphs,
    drove: bool,
    horn: bool,
    backwards: bool,
    /// Steps without a lane while driving by itself.
    lost: u32,
}

const HOUR: i32 = 3600 * 64;
const DAY: i32 = 24 * HOUR;
const START: (i32, i32, i32) = (q(466.0), q(380.0), 0);

impl Game {
    pub const fn blank_trail() -> [[u8; 2]; TRAIL] {
        [[0; 2]; TRAIL]
    }
    pub fn new(seed: u32) -> Self {
        let car = Car::at(START.0, START.1, START.2);
        let mut glyphs = hud::Glyphs::blank();
        glyphs.load();
        Game {
            screen: Screen::Title,
            settings: Settings { errands: false, help: 1, light: 0, pedals: false },
            item: 0,
            traffic: Traffic::new(seed, (car.x >> 8, car.z >> 8)),
            car,
            time: 0,
            clock: 10 * HOUR,
            cruise: 40,
            view: 0,
            errand: None,
            delivered: 0,
            turn: 0,
            junction: None,
            message: None,
            sign: (0, 0),
            trail: Self::blank_trail(),
            trail_len: 0,
            wants_postcard: false,
            can_print: false,
            cues: [None; 4],
            lane: None,
            chosen: false,
            wheel: 0,
            manual: 0,
            gas: 0,
            cam: 0,
            last: Held(0),
            since: 0,
            rng: Rng(seed ^ 0x5bd1_e995 | 1),
            renderer: Renderer::new(),
            glyphs,
            drove: false,
            horn: false,
            backwards: false,
            lost: 0,
        }
    }

    pub fn minutes(&self) -> i32 {
        self.clock / (HOUR / 60)
    }
    pub fn cue(&mut self, c: Cue) {
        if let Some(slot) = self.cues.iter_mut().find(|s| s.is_none()) {
            *slot = Some(c);
        }
    }
    pub fn say(&mut self, text: &'static str) {
        self.message = Some((text, self.time + 160));
    }
    fn set_clock(&mut self) {
        self.clock = [10 * HOUR, 18 * HOUR + HOUR * 2 / 3, 22 * HOUR, 6 * HOUR][self.settings.light as usize];
    }
    pub fn items(&self) -> usize {
        ITEMS.len() - !self.can_print as usize
    }

    /// 1/64 s with these keys down.
    pub fn step(&mut self, held: Held) {
        self.cues = [None; 4];
        self.time += 1;
        let new = Held(held.0 & !self.last.0);
        let gone = Held(self.last.0 & !held.0);
        self.since = if held == self.last { self.since + 1 } else { 0 };
        let before = self.clock / HOUR;
        // a minute in ten seconds, or a day in twelve minutes
        self.clock += if self.settings.light == 3 { 120 } else { 6 };
        if self.clock >= DAY {
            self.clock -= DAY;
        }
        if self.clock / HOUR != before && self.screen == Screen::Drive {
            self.cue(Cue::Bell);
        }
        self.horn = false;
        match self.screen {
            Screen::Title => {
                self.drive(Held(0), Held(0), 2);
                if new.0 & !Held::POWER != 0 {
                    self.screen = Screen::Menu;
                    self.cue(Cue::Click);
                }
            }
            Screen::Menu => self.menu(new),
            Screen::Drive => {
                if gone.has(Held::POWER) {
                    self.screen = Screen::Menu;
                    self.item = 0;
                    self.cue(Cue::Click);
                } else {
                    if new.has(Held::PRINT) {
                        self.view ^= 1;
                        self.cue(Cue::Click);
                    }
                    self.horn = held.has(Held::SHUTTER);
                    self.drive(held, new, self.settings.help);
                }
            }
        }
        self.last = held;
    }

    fn menu(&mut self, new: Held) {
        let n = self.items();
        if new.has(Held::UP) {
            self.item = (self.item + n - 1) % n;
        }
        if new.has(Held::DOWN) {
            self.item = (self.item + 1) % n;
        }
        let go = new.has(Held::SHUTTER) || new.has(Held::M);
        let item = ITEMS[self.item];
        if go && matches!(item, Item::Go) {
            if !self.drove {
                self.begin();
            }
            self.screen = Screen::Drive;
        } else if go && item == Item::Tow {
            if !self.drove {
                self.begin();
            }
            self.tow();
            self.screen = Screen::Drive;
        } else if item == Item::Postcard {
            // held on purpose: the image watches PRINT here
            self.wants_postcard = true;
        } else if go || new.has(Held::PRINT) || new.has(Held::BACK) {
            let back = new.has(Held::BACK);
            let s = &mut self.settings;
            match item {
                Item::Trip => s.errands ^= true,
                Item::Help => s.help = if back { s.help + 2 } else { s.help + 1 } % 3,
                Item::Light => {
                    s.light = if back { s.light + 3 } else { s.light + 1 } % 4;
                    self.set_clock();
                }
                Item::Pedals => s.pedals ^= true,
                _ => {}
            }
            if item == Item::Trip {
                self.errand = None;
            }
        }
        if item != Item::Postcard {
            self.wants_postcard = false;
        }
        if new.0 != 0 {
            self.cue(Cue::Click);
        }
    }

    /// From the title into the player's own drive.
    fn begin(&mut self) {
        self.drove = true;
        self.car = Car::at(START.0, START.1, START.2);
        self.car.driven = 0;
        self.traffic = Traffic::new(self.time ^ 0x1234_5678, (self.car.x >> 8, self.car.z >> 8));
        self.cruise = 0;
        self.lane = None;
        self.trail_len = 0;
        self.cam = 0;
        self.say(if self.settings.pedals { "GARDE HAUT ENFONCÉ POUR ROULER" } else { "APPUIE SUR HAUT POUR ROULER" });
    }

    /// Puts the car on the nearest lane, standing.
    fn tow(&mut self) {
        let (x, z, ..) = self.player();
        let mut best = (i32::MAX, 0, 0, 0);
        for id in 0..EDGES.len() as u16 {
            if EDGES[id as usize].junction == 0 {
                let (lx, lz, h) = map::along(id, map::length(id) / 2);
                let d = hypot(lx - x, lz - z);
                let taken = self.traffic.cars.iter().any(|c| (c.x - lx).abs() + (c.z - lz).abs() < 12 * 256);
                if d < best.0 && !taken {
                    best = (d, lx, lz, h);
                }
            }
        }
        let driven = self.car.driven;
        self.car = Car::at(best.1 << 8, best.2 << 8, best.3);
        self.car.driven = driven;
        self.cam = best.3;
        self.lane = None;
        self.cruise = 0;
        self.wheel = 0;
        self.lost = 0;
        self.say("DE RETOUR SUR LA ROUTE");
    }

    fn player(&self) -> (i32, i32, i32, i32) {
        (self.car.x >> 8, self.car.z >> 8, self.car.angle(), self.car.vx >> 8)
    }

    fn drive(&mut self, held: Held, new: Held, help: u8) {
        let (x, z, h, v) = self.player();
        self.follow(help > 0);
        let auto = help == 2;
        let left = held.has(Held::BACK);
        let right = held.has(Held::M);

        // near a junction the steering keys choose the way, elsewhere they steer
        let choosing = help > 0 && !auto && self.lane.is_some() && self.junction.is_some_and(|j| j.0 < 60) && self.manual == 0;
        if choosing {
            if new.has(Held::BACK) || new.has(Held::M) {
                let to = if new.has(Held::BACK) { 3 } else { 1 };
                self.turn = if self.turn != 0 && self.turn != to { 0 } else { to };
                if self.turn != 0 && !self.can_turn(self.turn) {
                    self.turn = 0;
                    self.cue(Cue::Deny);
                    self.say(if to == 3 { "PAS DE ROUTE À GAUCHE" } else { "PAS DE ROUTE À DROITE" });
                }
                self.plan();
            }
        } else if left || right {
            self.manual = 24;
        }
        self.manual = self.manual.saturating_sub(1);
        // the wheel: over in a third of a second
        let to = if choosing { 0 } else { (right as i32 - left as i32) * 65_536 };
        let rate = if to != 0 { 3_000 } else { 4_000 };
        self.wheel += (to - self.wheel).clamp(-rate, rate);
        let mut c = Controls { steer: mul(self.wheel, self.car.most_steer()), ..Controls::default() };

        // speed
        let mut want = if auto { 13 * 256 } else { self.cruise * 256 * 10 / 36 };
        if !auto && !self.settings.pedals {
            if new.has(Held::UP) || (held.has(Held::UP) && self.since > 30 && self.since % 40 == 0) {
                let now = self.cruise.max(self.car.kmh());
                self.cruise = [30, 40, 50, 70, 90].into_iter().find(|&k| k > now).unwrap_or(90);
                self.cue(Cue::Click);
            }
            if self.manual > 0 && self.wheel.abs() > 40_000 {
                want = want.min(8 * 256); // slower while turning by hand
            }
        }
        if self.manual == 0 && help > 0 {
            if let Some((on, next)) = self.lane {
                self.lost = 0;
                let far = 700 + v * v / (24 * 256);
                let (tx, tz) = map::ahead(on.edge, next, on.along + far);
                c.steer = self.car.steer_to(tx, tz);
                want = want.min(traffic::bend_speed(on.edge, next, on.along, 3 * 256 + 200));
                want = want.min(self.traffic.behind(None, None, on.edge, next, on.along));
                let e = &EDGES[on.edge as usize];
                let (lane, to_stop) = if e.junction != 0 { (on.edge, STOP - on.along) } else { (next, map::length(on.edge) - on.along + STOP) };
                let j = &EDGES[lane as usize];
                let left = j.turn == 3 && self.traffic.oncoming(None, x, z, h, None);
                if auto && j.lights == 0 && j.junction != 0 && to_stop > -60 && to_stop < 14 * 256 && (left || self.traffic.taken(lane)) {
                    want = want.min(stop_speed(to_stop));
                }
                if j.lights != 0 && to_stop > -60 {
                    let light = light_for(lane, self.time);
                    let wait = auto && to_stop < 12 * 256
                        && (EDGES[lane as usize].turn == 3 && self.traffic.oncoming(None, x, z, h, None) || self.traffic.crossing(None, lane, None));
                    if auto && (light == 0 || light == 1 && to_stop > v * v / (6 * 256) || wait) {
                        want = want.min(stop_speed(to_stop));
                    }
                }
            } else if auto {
                want = want.min(5 * 256);
                self.lost += 1;
                if self.lost > 64 * 4 {
                    self.tow();
                }
            }
        }
        if let Some((on, _)) = self.lane {
            let e = &EDGES[on.edge as usize];
            if !auto && e.lights != 0 && light_for(on.edge, self.time) == 0 && v > 256 && (STOP..STOP + 300).contains(&on.along) {
                self.say("LE FEU ÉTAIT ROUGE");
            }
        }

        if held.has(Held::DOWN) && !auto {
            // brakes; pressed again when standing still, backwards
            if new.has(Held::DOWN) && self.car.stopped() {
                self.backwards = true;
            }
            if !self.backwards {
                c.brake = (self.since as i32 * 1500 + 14_000).min(65_536);
                self.cruise = self.car.kmh() / 10 * 10;
            } else {
                c.reverse = true;
                self.cruise = 0;
                if self.car.vx > -q(2.8) {
                    c.gas = q(0.4);
                }
                c.steer = mul(self.wheel, self.car.most_steer());
            }
        } else {
            self.backwards = false;
            if self.car.vx < -q(0.3) {
                c.brake = 30_000;
            } else if self.settings.pedals && !auto {
                c.gas = if held.has(Held::UP) { 65_536 } else { 0 };
                // the helping hand still brakes for bends and cars
                let most = if self.manual == 0 && help > 0 { self.held_back() } else { 40 * 256 };
                if v > most {
                    c.gas = 0;
                    c.brake = ((v - most) * 60).min(40_000);
                }
            } else {
                let off = want - v;
                if off > -180 && want > 0 {
                    c.gas = (off * 160 + 9_000 + v * 3).clamp(0, 44_000);
                } else {
                    c.brake = ((-off - 100).max(if want == 0 { 80 } else { 0 }) * 70).min(48_000);
                }
            }
        }
        self.gas += (c.gas - self.gas).clamp(-9_000, 2_600);
        c.gas = self.gas;

        // the other cars, and this one
        self.traffic.step(self.time, (x, z, h, v));
        let mut others = [(0, 0, 0); CARS];
        for (o, c) in others.iter_mut().zip(&self.traffic.cars) {
            *o = (c.x, c.z, c.heading);
        }
        self.car.step(&c, &others, self.time);
        if self.car.bump > q(0.6) {
            self.cue(Cue::Bump(if self.car.bump > q(7.0) { 3 } else if self.car.bump > q(3.0) { 2 } else { 1 }));
            if self.car.bump > q(2.0) {
                self.cruise = 0;
                self.wheel = 0;
            }
            for c in &mut self.traffic.cars {
                if (c.x - x).abs() < 6 * 256 && (c.z - z).abs() < 6 * 256 {
                    c.v = 0;
                }
            }
        }
        let (l, r) = self.blinking();
        if (l || r) && self.time % 22 == 0 {
            self.cue(Cue::Tick(self.time / 22 % 2 == 0));
        }

        // the camera swings round behind
        self.cam += wrap(self.car.angle() - self.cam) * 5 >> 7;
        self.cam &= 0xffff;
        // signs and the trail
        if let Some(t) = map::tile_at(x, z) {
            let n = STREET[t];
            if n != 0 && n != self.sign.0 && self.car.surface == Surface::Road {
                self.sign = (n, self.time + 170);
            }
        }
        if self.car.driven / 24 != 0 && (self.car.driven / 24) as usize > self.trail_len {
            self.trail[self.trail_len % TRAIL] = [(x >> 10) as u8, (z >> 10) as u8];
            self.trail_len += 1;
        }
        if self.screen == Screen::Drive && self.settings.errands {
            self.errands();
        }
    }

    /// The speed for bends and cars ahead.
    fn held_back(&self) -> i32 {
        self.lane.map_or(40 * 256, |(on, next)| {
            traffic::bend_speed(on.edge, next, on.along, 4 * 256).min(self.traffic.behind(None, None, on.edge, next, on.along))
        })
    }

    /// Keeps track of the lane under the car, and of the junction ahead.
    fn follow(&mut self, help: bool) {
        let (x, z, h, _) = self.player();
        if let Some((on, next)) = self.lane {
            let reach = if self.manual > 0 { 500 } else { 800 };
            self.lane = map::on_lane(on.edge, x, z, h, reach).map(|on| (on, next));
            if let Some((now, next)) = self.lane {
                if now.along >= map::length(now.edge) - 16 {
                    if EDGES[now.edge as usize].junction != 0 {
                        self.turn = 0;
                        self.chosen = false;
                    }
                    let after = map::follow(next, 0);
                    self.lane = map::on_lane(next, x, z, h, 900).map(|on| (on, after));
                    self.plan();
                }
            }
        }
        if self.lane.is_none() && self.time % 4 == 0 {
            if let Some(on) = map::nearest_lane(x, z, h, if help { 6 * 256 } else { 500 }) {
                self.lane = Some((on, map::follow(on.edge, 0)));
                self.plan();
            }
        }
        if self.lane.is_none() {
            self.turn = 0;
        }
        self.junction = self.lane.and_then(|(on, next)| {
            let e = &EDGES[on.edge as usize];
            if e.junction != 0 {
                return (on.along < STOP).then_some((0, e.turn));
            }
            let d = map::length(on.edge) - on.along;
            if EDGES[next as usize].junction != 0 {
                return Some((d >> 8, EDGES[next as usize].turn));
            }
            let third = map::follow(next, self.turn);
            (EDGES[third as usize].junction != 0).then(|| ((d + map::length(next)) >> 8, EDGES[third as usize].turn))
        });
        // driving by itself: any way
        if self.junction.is_some_and(|j| j.0 > 0 && j.0 < 60) && !self.chosen && (self.settings.help == 2 || self.screen == Screen::Title) {
            self.chosen = true;
            self.turn = [0, 1, 3, 0][self.rng.below(4) as usize];
            if !self.can_turn(self.turn) {
                self.turn = 0;
            }
            self.plan();
        }
    }
    /// The lane before the next junction.
    fn before(&self) -> Option<u16> {
        let (on, next) = self.lane?;
        if EDGES[on.edge as usize].junction != 0 {
            None
        } else if EDGES[next as usize].junction != 0 {
            Some(on.edge)
        } else {
            Some(next)
        }
    }
    fn can_turn(&self, turn: u8) -> bool {
        self.before().is_some_and(|e| EDGES[e as usize].next.iter().any(|&n| n != 0xffff && EDGES[n as usize].turn == turn))
    }
    /// Puts the chosen turn into the way ahead.
    fn plan(&mut self) {
        if let Some((on, next)) = &mut self.lane {
            if EDGES[*next as usize].junction != 0 {
                *next = map::follow(on.edge, self.turn);
            }
        }
    }
    /// The indicators: left, right.
    pub fn blinking(&self) -> (bool, bool) {
        let turn = self.lane.map_or(self.turn, |(on, next)| match () {
            _ if EDGES[on.edge as usize].junction != 0 => EDGES[on.edge as usize].turn,
            _ if self.turn != 0 => self.turn,
            _ if EDGES[next as usize].junction != 0 && self.settings.help > 0 => EDGES[next as usize].turn,
            _ => 0,
        });
        (turn == 3, turn == 1)
    }

    fn errands(&mut self) {
        let (x, z, ..) = self.player();
        let Some(e) = self.errand else {
            self.errand = Some(self.address(false));
            self.say("UN COLIS T'ATTEND");
            return;
        };
        let d = hypot(e.x - x, e.z - z);
        if d < 9 * 256 && self.car.stopped() {
            if e.loaded {
                self.delivered += 1;
                self.cue(Cue::Delivered);
                self.errand = Some(self.address(false));
                self.say("LIVRÉ ! MERCI");
            } else {
                self.cue(Cue::Parcel);
                self.errand = Some(self.address(true));
                self.say("COLIS À BORD");
            }
        }
    }
    /// A spot at the kerb in a street with a name, 120 to 400 m away.
    fn address(&mut self, loaded: bool) -> Errand {
        let (x, z, ..) = self.player();
        let mut best = Errand { x, z, name: 0, loaded };
        for _ in 0..400 {
            let t = self.rng.below(1024) as i32;
            let m = MASK[t as usize];
            let name = STREET[t as usize];
            if name == 0 || name > 11 || (m != 5 && m != 10) {
                continue;
            }
            let side = if self.rng.below(2) == 0 { 5 * 256 } else { -5 * 256 };
            let (mut ex, mut ez) = (t % 32 * TILE + TILE / 2, t / 32 * TILE + TILE / 2);
            if m == 5 { ex += side } else { ez += side }
            let d = hypot(ex - x, ez - z);
            best = Errand { x: ex, z: ez, name, loaded };
            if (120 * 256..400 * 256).contains(&d) {
                break;
            }
        }
        best
    }

    pub fn sound(&self) -> SoundState {
        if self.screen == Screen::Menu {
            return SoundState::default();
        }
        let quiet = if self.screen == Screen::Title { 2 } else { 1 };
        let v = self.car.vx.abs() >> 16;
        SoundState {
            engine_hz: (self.car.rpm / 14) as u16,
            engine: ((46 + (self.gas >> 9).min(110)) / quiet) as u8,
            road: ((v * 3).min(60) * if self.car.surface == Surface::Road { 1 } else { 2 } / quiet) as u8,
            skid: (self.car.skid >> 9).min(120) as u8,
            horn: self.horn,
        }
    }

    pub fn palette(&self, out: &mut [Rgb; 256]) {
        palette::build(self.minutes(), out);
    }
    /// Polygons and tiles of the last picture.
    pub fn work(&self) -> (u32, u32) {
        (self.renderer.raster.polygons, self.renderer.tiles)
    }

    pub fn draw(&mut self, buf: &mut Pixels) {
        self.draw_and(buf, &mut || {});
    }
    /// Draws, and calls `between` about every half millisecond meanwhile.
    pub fn draw_and(&mut self, buf: &mut Pixels, between: &mut dyn FnMut()) {
        self.view(buf, between);
        between();
        hud::draw(self, buf);
        between();
    }
    /// The 3D view alone.
    pub fn town(&mut self, buf: &mut Pixels) {
        self.view(buf, &mut || {});
    }
    fn view(&mut self, buf: &mut Pixels, between: &mut dyn FnMut()) {
        let mut cars = [CarView::default(); CARS];
        for (i, c) in cars.iter_mut().enumerate() {
            *c = self.traffic.view(i, self.time);
        }
        let c = &self.car;
        let (l, r) = self.blinking();
        let on = self.time / 22 % 2 == 0;
        // radians to angle steps: 10430
        let steps = |r: i32| (r as i64 * 10_430 >> 16) as i32;
        let own = CarView {
            x: c.x >> 8, y: c.y >> 8, z: c.z >> 8, heading: c.angle(), pitch: steps(c.pitch + c.slope), roll: steps(c.roll + c.bank),
            colour: 0, van: false, brake: c.braking || self.cruise == 0 && c.stopped(), left: l && on, right: r && on, reverse: c.gear == 0, steer: steps(c.steer),
        };
        let inside = self.view == 1 && self.screen != Screen::Title;
        let camera = if inside {
            let (s, k) = (sin(own.heading), cos(own.heading));
            Camera {
                x: own.x + ((-k * 90 + s * 30) >> 14), y: own.y + 312, z: own.z + ((s * 90 + k * 30) >> 14),
                heading: own.heading, pitch: own.pitch - 300, roll: own.roll,
            }
        } else {
            // on the title the camera wanders around the car
            let title = self.screen == Screen::Title;
            let h = if title { self.cam + (sin(self.time as i32 * 14) >> 1) } else { self.cam };
            let (s, k) = (sin(h), cos(h));
            let back = 1500 + (c.vx.max(0) >> 13) + if title { 300 } else { 0 };
            let (x, z) = (own.x - ((s * back) >> 14), own.z - ((k * back) >> 14));
            Camera { x, y: (own.y + 640).max(map::height(x, z) + 420), z, heading: h, pitch: steps(c.slope * 3 / 4) - 720, roll: steps(c.bank / 2) }
        };
        let minutes = self.minutes();
        let scene = Scene {
            cars: &cars,
            own: (!inside).then_some(own),
            time: self.time,
            lamps: palette::lamps(minutes),
            minutes,
            signal: signal(self.time),
            player: (own.x, own.z),
            headlights: Some(own),
            goal: self.errand.filter(|_| self.settings.errands && self.screen != Screen::Title).map(|e| (e.x, e.z)),
        };
        self.renderer.draw(buf, &camera, &scene, between);
    }
    pub fn street(&self) -> &'static str {
        NAMES[self.sign.0 as usize]
    }
}
