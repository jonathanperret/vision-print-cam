//! The game around the race: title, menu, countdown, results, the cup, the camera and the two commentators.
use crate::hud::{self, Fonts};
use crate::models;
use crate::palette::{self, Rgb};
use crate::race::{Controls, Event, Race, TURBO};
use crate::render::{Camera, Renderer, Scene};
use crate::talk::{self, Say, Who};
use crate::tracks::{TRACKS, Track};
use crate::vehicles::{DRIVERS, KINDS, YOU};
use crate::world::World;
use alloc::string::String;
use drive_core::fixed::{Rng, cos, div, hypot, mul, q, sin, wrap};
use drive_core::{Held, Pixels};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Screen {
    Title,
    Menu,
    /// Countdown included.
    Race,
    Pause,
    Results,
}
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Mode {
    Single,
    Cup,
    Clock,
}
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Item {
    Go,
    Mode,
    Track,
    Vehicle,
    Level,
    Gas,
}
pub const ITEMS: [Item; 6] = [Item::Go, Item::Mode, Item::Track, Item::Vehicle, Item::Level, Item::Gas];
pub const PAUSE_ITEMS: [&str; 3] = ["REPRENDRE", "RECOMMENCER", "ABANDONNER"];
static POINTS: [i32; 6] = [10, 7, 5, 3, 2, 1];

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Cue {
    Click,
    Go,
    /// Countdown: the last one is higher.
    Beep(bool),
    /// How hard, 0..3.
    Crash(u8),
    Knock,
    Land,
    Splash,
    Lap,
    Fanfare(bool),
    /// Somebody speaks: who, and one of four tunes.
    Talk(Who, u8),
}
#[derive(Clone, Copy, Default, PartialEq, Eq, Debug)]
pub struct SoundState {
    /// 0..255.
    pub engine: u8,
    pub engine_hz: u16,
    /// Sliding, dust, water.
    pub noise: u8,
    pub turbo: bool,
    pub horn: bool,
}

pub struct Speech {
    pub who: Who,
    pub text: String,
    pub from: u32,
    pub until: u32,
}

/// Steps from the start of a race until the lights go out.
pub const COUNTDOWN: u32 = 64 * 4;

pub struct Game {
    pub world: World,
    pub race: Race,
    pub screen: Screen,
    pub time: u32,
    /// Steps left before the start.
    pub countdown: u32,
    pub mode: Mode,
    pub item: usize,
    pub pause_item: usize,
    pub track: usize,
    pub vehicle: u8,
    /// 0..3.
    pub level: u8,
    /// The vehicle accelerates by itself.
    pub auto: bool,
    pub inside: bool,
    /// The player's vehicle drives itself: for tests and pictures.
    pub autopilot: bool,
    pub cues: [Option<Cue>; 6],
    pub speech: Option<Speech>,
    said: &'static str,
    chat: usize,
    /// Going the wrong way.
    pub wrong: u32,
    /// The order at the end, and the cup's points.
    pub order: [u8; 6],
    pub points: [i32; 6],
    pub round: usize,
    /// In the cup: its table, after the race's.
    pub table: bool,
    ended: u32,
    /// The best laps, steps; and whether the last race made one.
    pub records: [u32; 8],
    pub record: bool,
    pub can_print: bool,
    loaded: usize,
    stale: bool,
    cam: Camera,
    before: Held,
    rng: Rng,
    renderer: Renderer,
    pub fonts: Fonts,
}

impl Game {
    pub fn new(seed: u32) -> Self {
        let mut fonts = Fonts::blank();
        fonts.load();
        let mut rng = Rng(seed | 1);
        let track = rng.below(8) as usize;
        Game {
            world: World::empty(), race: Race::new(), screen: Screen::Title, time: 0, countdown: 0, mode: Mode::Single, item: 0, pause_item: 0, track, vehicle: TRACKS[track].proposed, level: 1,
            auto: true, inside: false, autopilot: false, cues: [None; 6], speech: None, said: "", chat: rng.below(10) as usize, wrong: 0, order: [0, 1, 2, 3, 4, 5], points: [0; 6], round: 0, table: false, ended: 0, records: [0; 8], record: false,
            can_print: false, loaded: usize::MAX, stale: true, cam: Camera::default(), before: Held(0xff), rng, renderer: Renderer::new(), fonts,
        }
    }
    pub fn now(&self) -> &'static Track {
        &TRACKS[self.track]
    }
    pub fn who(&self, i: u8) -> &'static str {
        if i == 0 { YOU } else { DRIVERS[i as usize - 1].0 }
    }
    pub fn palette(&self, p: &mut [Rgb; 256]) {
        palette::build(&self.now().theme, p);
    }
    /// The circuit whose colours are shown: when it changes, so does the palette.
    pub fn colours(&self) -> usize {
        self.track
    }
    /// The diploma can be had now.
    pub fn wants_print(&self) -> bool {
        self.can_print && matches!(self.screen, Screen::Results | Screen::Pause)
    }

    fn cue(&mut self, c: Cue) {
        if let Some(s) = self.cues.iter_mut().find(|s| s.is_none()) {
            *s = Some(c);
        }
    }
    fn say(&mut self, (who, text): Say, name: &str) {
        let mut s = String::new();
        for (i, part) in text.split("{}").enumerate() {
            if i > 0 {
                s.push_str(name);
            }
            s.push_str(part);
        }
        self.speech = Some(Speech { who, text: s, from: self.time, until: self.time + 64 * 4 });
        let tune = self.rng.below(4) as u8;
        self.cue(Cue::Talk(who, tune));
    }
    fn say_one(&mut self, of: &'static [Say], name: &str, urgent: bool) {
        // not all the time, and not over each other
        let quiet = self.speech.as_ref().is_none_or(|s| self.time > s.until + if urgent { 0 } else { 160 });
        let cut = urgent && self.speech.as_ref().is_some_and(|s| self.time > s.from + 100);
        if !of.is_empty() && (quiet || cut) {
            let mut i = self.rng.below(of.len() as u32) as usize;
            if core::ptr::eq(of[i].1, self.said) {
                i = (i + 1) % of.len(); // not the same twice in a row
            }
            let s = of[i];
            self.said = s.1;
            self.say(s, name);
        }
    }

    /// Gets a race ready: the vehicles on the grid as soon as the land is there.
    fn prepare(&mut self) {
        self.stale = true;
        self.speech = None;
        self.wrong = 0;
        self.ended = 0;
    }
    fn start(&mut self) {
        self.prepare();
        self.screen = Screen::Race;
        self.countdown = COUNTDOWN;
        let t = self.now();
        let who = if self.rng.below(2) == 0 { Who::Gege } else { Who::Monique };
        let line = t.intro[if who == Who::Gege { 0 } else { 1 }];
        self.say((who, line), "");
        self.cue(Cue::Go);
    }
    fn line_up(&mut self) {
        let t = self.now();
        let mut kinds = [0u8; 6];
        kinds[0] = if self.mode == Mode::Cup || self.screen == Screen::Title { t.proposed } else { self.vehicle };
        for k in &mut kinds[1..] {
            *k = loop {
                let k = self.rng.below(8) as u8;
                if t.allowed >> k & 1 == 1 {
                    break k;
                }
            };
        }
        let count = if self.mode == Mode::Clock && self.screen != Screen::Title { 1 } else { 6 };
        let level = [-9, 0, 6][self.level as usize];
        let seed = self.rng.next();
        self.race.line_up(&self.world, &kinds[..count], level, seed);
        let r = &self.race.racers[0];
        self.cam = Camera { x: r.x >> 8, y: (r.y >> 8) + 900, z: r.z >> 8, heading: r.angle(), pitch: 0 };
    }

    /// One 64th of a second, with the keys down.
    pub fn step(&mut self, held: Held) {
        self.cues = [None; 6];
        if self.stale {
            return; // the next picture loads the land
        }
        self.time += 1;
        let down = Held(held.0 & !self.before.0);
        self.before = held;
        if self.speech.as_ref().is_some_and(|s| self.time > s.until + 1000) {
            self.speech = None;
        }
        match self.screen {
            Screen::Title => {
                self.race.step(&self.world, None);
                if down.0 != 0 && self.time > 20 {
                    self.cue(Cue::Click);
                    self.screen = Screen::Menu;
                    self.prepare();
                }
            }
            Screen::Menu => self.menu(down),
            Screen::Race => self.racing(held, down),
            Screen::Pause => self.pause(down),
            Screen::Results => {
                self.race.step(&self.world, None);
                self.results(down);
            }
        }
        self.film();
    }

    fn menu(&mut self, down: Held) {
        let n = ITEMS.len();
        if down.has(Held::UP) {
            self.item = (self.item + n - 1) % n;
            self.cue(Cue::Click);
        } else if down.has(Held::DOWN) {
            self.item = (self.item + 1) % n;
            self.cue(Cue::Click);
        }
        if down.has(Held::SHUTTER) || (down.has(Held::M) && ITEMS[self.item] == Item::Go) {
            if self.mode == Mode::Cup {
                self.points = [0; 6];
                self.round = 0;
                self.track = 0;
            }
            self.start();
            return;
        }
        let by = if down.has(Held::M) || down.has(Held::PRINT) { 1 } else if down.has(Held::BACK) { -1i32 } else { return };
        let turn = |v: usize, n: usize| (v as i32 + by).rem_euclid(n as i32) as usize;
        self.cue(Cue::Click);
        match ITEMS[self.item] {
            Item::Go => {}
            Item::Mode => {
                self.mode = [Mode::Single, Mode::Cup, Mode::Clock][turn(self.mode as usize, 3)];
                if self.mode == Mode::Cup {
                    self.track = 0;
                }
                self.fit();
                self.stale = true;
            }
            Item::Track if self.mode != Mode::Cup => {
                self.track = turn(self.track, TRACKS.len());
                self.vehicle = self.now().proposed;
                self.stale = true;
            }
            Item::Vehicle if self.mode != Mode::Cup => {
                loop {
                    self.vehicle = turn(self.vehicle as usize, KINDS.len()) as u8;
                    if self.now().allowed >> self.vehicle & 1 == 1 {
                        break;
                    }
                }
                self.stale = true;
            }
            Item::Track | Item::Vehicle => {}
            Item::Level => self.level = turn(self.level as usize, 3) as u8,
            Item::Gas => self.auto = !self.auto,
        }
    }
    /// A vehicle that may enter here.
    fn fit(&mut self) {
        if self.now().allowed >> self.vehicle & 1 == 0 {
            self.vehicle = self.now().proposed;
        }
    }

    fn racing(&mut self, held: Held, down: Held) {
        if down.has(Held::POWER) {
            self.screen = Screen::Pause;
            self.pause_item = 0;
            self.cue(Cue::Click);
            return;
        }
        if self.countdown > 0 {
            self.countdown -= 1;
            if self.countdown % 64 == 0 && self.countdown <= 192 {
                self.cue(Cue::Beep(self.countdown == 0));
            }
            if self.countdown == 0 {
                self.speech = None;
                self.say_one(talk::START, "", true);
            }
            return;
        }
        if down.has(Held::PRINT) {
            self.inside = !self.inside;
        }
        let done = self.race.racers[0].finish.is_some();
        let left = held.has(Held::BACK) as i32;
        let right = held.has(Held::M) as i32;
        let brake = held.has(Held::DOWN);
        let c = Controls {
            steer: (right - left) * 65536,
            gas: if self.auto { !brake } else { held.has(Held::UP) },
            brake,
            // with the pedal by hand, the turbo is the horn's key
            turbo: held.has(if self.auto { Held::UP } else { Held::SHUTTER }) && !brake,
        };
        if down.has(Held::SHUTTER) {
            self.race.horn(&self.world);
        }
        self.race.step(&self.world, Some(c).filter(|_| !done && !self.autopilot));
        for e in self.race.events.into_iter().flatten() {
            self.happened(e);
        }
        // the wrong way round, or lost
        let r = self.race.racers[0];
        let road = &self.world.road[r.at];
        let back = wrap(road.heading - r.angle()).abs() > 0x5000 && r.speed > q(3.0);
        self.wrong = if back && !done { self.wrong + 1 } else { 0 };
        if self.wrong == 100 {
            self.say_one(talk::WRONG, "", true);
        }
        if self.time % 640 == 0 && !done {
            // the small talk goes round, from anywhere
            self.chat = (self.chat + 1) % talk::CHAT.len();
            self.say_one(&talk::CHAT[self.chat..self.chat + 1], "", false);
        }
        if done {
            self.ended += 1;
            if self.ended > 64 * 4 {
                self.finish();
            }
        }
    }

    fn happened(&mut self, e: Event) {
        match e {
            Event::Crash(_, hard) => self.cue(Cue::Crash(hard)),
            Event::Bump(_) => self.cue(Cue::Crash(0)),
            Event::Knocked(_) => self.cue(Cue::Knock),
            Event::Landed(_) => self.cue(Cue::Land),
            Event::Splash => self.cue(Cue::Splash),
            Event::Lap(_) => self.cue(Cue::Lap),
            Event::Finished => {
                let p = self.race.racers[0].place;
                self.cue(Cue::Fanfare(p < 3));
                self.speech = None;
                let lines = if self.race.count == 1 { talk::ALONE } else if p == 0 { talk::WON } else if p == 5 { talk::LAST } else { talk::MIDDLE };
                self.say_one(lines, "", true);
                return;
            }
            _ => {}
        }
        let name = match e {
            Event::Bump(w) | Event::Overtook(w) | Event::Overtaken(w) => self.who(w),
            _ => "",
        };
        let (lines, urgent) = talk::about(e, self.race.racers[0].lap >= self.race.laps - 1);
        self.say_one(lines, name, urgent);
    }

    /// The race is over for the player: the order as it is now.
    fn finish(&mut self) {
        for i in 0..self.race.count {
            self.order[self.race.racers[i].place] = i as u8;
        }
        let best = self.race.racers[0].best;
        let old = self.records[self.track];
        self.record = best > 0 && (old == 0 || best < old);
        if self.record {
            self.records[self.track] = best;
        }
        if self.mode == Mode::Cup {
            for (p, &i) in self.order.iter().enumerate() {
                self.points[i as usize] += POINTS[p];
            }
        }
        self.table = false;
        self.speech = None;
        self.screen = Screen::Results;
    }
    /// The cup's table: racers, best first.
    pub fn standing(&self) -> [u8; 6] {
        let mut o = [0u8, 1, 2, 3, 4, 5];
        o.sort_by_key(|&i| -self.points[i as usize]);
        o
    }
    pub fn last_round(&self) -> bool {
        self.round + 1 == TRACKS.len()
    }

    fn results(&mut self, down: Held) {
        if down.has(Held::SHUTTER) || down.has(Held::M) {
            self.cue(Cue::Click);
            if self.mode == Mode::Cup && !self.table {
                self.table = true;
                if self.last_round() {
                    self.cue(Cue::Fanfare(self.standing()[0] == 0));
                }
            } else if self.mode == Mode::Cup && !self.last_round() {
                self.round += 1;
                self.track = self.round;
                self.start();
            } else {
                self.to_menu();
            }
        } else if down.has(Held::POWER) {
            self.to_menu();
        }
    }
    fn to_menu(&mut self) {
        self.fit();
        self.prepare();
        self.screen = Screen::Menu;
    }
    fn pause(&mut self, down: Held) {
        let n = PAUSE_ITEMS.len();
        if down.has(Held::UP) {
            self.pause_item = (self.pause_item + n - 1) % n;
        } else if down.has(Held::DOWN) {
            self.pause_item = (self.pause_item + 1) % n;
        } else if down.has(Held::POWER) || down.has(Held::BACK) {
            self.screen = Screen::Race;
        } else if down.has(Held::SHUTTER) || down.has(Held::M) {
            match self.pause_item {
                0 => self.screen = Screen::Race,
                1 => self.start(),
                _ => self.to_menu(),
            }
        } else {
            return;
        }
        self.cue(Cue::Click);
    }

    /// Moves the camera.
    fn film(&mut self) {
        let r = &self.race.racers[0];
        let (x, y, z) = (r.x >> 8, r.y >> 8, r.z >> 8);
        let (long, _) = models::size(r.kind);
        let round = matches!(self.screen, Screen::Title | Screen::Menu | Screen::Results) || (self.screen == Screen::Race && self.race.racers[0].finish.is_some());
        if round || self.countdown > 128 {
            // around the vehicle, slowly
            let a = if self.screen == Screen::Race && self.countdown > 0 { r.angle() + (self.countdown as i32 - 128) * 256 } else { r.angle() / 4 * 4 + self.time as i32 * 80 + 0x6000 };
            let d = long * 2 + if self.screen == Screen::Menu { 500 } else { 1100 };
            let c = Camera { x: x - ((sin(a) * d) >> 14), z: z - ((cos(a) * d) >> 14), heading: a & 0xffff, ..self.cam };
            let up = (y + 620).max(self.world.height(c.x, c.z) + 260);
            let low = if self.screen == Screen::Menu { -d / 4 + 260 } else { 200 };
            self.cam = Camera { y: up, pitch: -((up - y - low + 60) * 10430 / d), ..c };
            return;
        }
        // behind: turns after it, the more so the faster it goes
        let turn = wrap(r.angle() - self.cam.heading);
        self.cam.heading = (self.cam.heading + turn / 14) & 0xffff;
        if self.inside {
            let a = r.angle();
            self.cam = Camera { x: x + ((sin(a) * 60) >> 14), z: z + ((cos(a) * 60) >> 14), y: y + 420, heading: a, pitch: r.pitch - 500 };
            return;
        }
        let a = self.cam.heading;
        let d = long + 1250 + (r.speed.max(0) >> 16) * 9;
        self.cam.x = x - ((sin(a) * d) >> 14);
        self.cam.z = z - ((cos(a) * d) >> 14);
        let want = (y + long / 2 + 560).max(self.world.height(self.cam.x, self.cam.z) + 300);
        self.cam.y += (want - self.cam.y) >> 3;
        self.cam.y = self.cam.y.max(self.world.height(self.cam.x, self.cam.z) + 160);
        let pitch = (y + long / 4 + 250 - self.cam.y) * 10430 / d;
        self.cam.pitch += (pitch.clamp(-7000, 5000) - self.cam.pitch) >> 3;
    }

    pub fn sound(&self) -> SoundState {
        if self.stale || !matches!(self.screen, Screen::Race) {
            return SoundState::default();
        }
        let r = &self.race.racers[0];
        let k = &KINDS[r.kind as usize];
        // four gears: the note rises in each, and starts a little higher in the next
        let v = div(r.speed.abs(), k.top).min(q(1.3)) * 4;
        let (gear, part) = ((v >> 16).min(3), v - ((v >> 16).min(3) << 16));
        let revs = if matches!(k.medium, crate::vehicles::Medium::Air) { v / 4 } else if gear == 0 { part * 3 / 5 } else { q(0.35) + gear * q(0.06) + part * 2 / 5 };
        let hz = k.note.0 as i32 + mul(k.note.1 as i32 - k.note.0 as i32, revs.max(if r.air > 5 { q(0.9) } else { 0 }));
        let slide = if r.air == 0 { (r.slide.abs() >> 13).min(120) } else { 0 };
        let rough = if !r.on_road && r.air == 0 { (r.speed.abs() >> 15).min(60) } else { 0 };
        SoundState {
            engine: if self.countdown > 0 { 70 } else { 105 }, engine_hz: hz.max(20) as u16, noise: slide.max(rough) as u8, turbo: r.boosting,
            horn: self.auto && self.countdown == 0 && self.before.has(Held::SHUTTER),
        }
    }

    /// Draws the picture. `tick` is called every few milliseconds, also while the land is made.
    pub fn draw_and(&mut self, buf: &mut Pixels, tick: &mut dyn FnMut()) {
        if self.stale {
            if self.loaded != self.track {
                self.world.load(self.now(), self.track as i32 * 77 + 5, tick);
                self.loaded = self.track;
            }
            self.line_up();
            self.stale = false;
            self.film();
        }
        self.land(buf, tick);
        hud::draw(self, buf);
    }
    /// Only the land, without instruments.
    pub fn land(&mut self, buf: &mut Pixels, tick: &mut dyn FnMut()) {
        let inside = self.inside && self.screen == Screen::Race && self.countdown <= 128 && self.race.racers[0].finish.is_none();
        let scene = Scene { world: &self.world, race: &self.race, time: self.time, inside, chase: self.screen == Screen::Race && !inside };
        self.renderer.draw(buf, &self.cam, &scene, tick);
    }
    pub fn polygons(&self) -> u32 {
        self.renderer.raster.polygons
    }
    /// How full the turbo is, percent.
    pub fn turbo(&self) -> i32 {
        self.race.racers[0].turbo * 100 / TURBO
    }
    /// How far the player is from the middle of the road, m.
    pub fn away(&self) -> i32 {
        let r = &self.race.racers[0];
        let s = &self.world.road[r.at];
        hypot((r.x >> 8) - s.x, (r.z >> 8) - s.z) >> 8
    }
}
