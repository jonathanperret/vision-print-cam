//! The rules: the postman, the tin cars, the townsfolk, the vacuums, the parcels.
use crate::town::{DIRS, ROADS_X, ROADS_Y, TILE, Town, crossing, open, tile};
use crate::album::{Album, HUNG, PORTRAIT};
use crate::{Held, STEPS};
use drive_core::fixed::{Rng, cos, heading, hypot, sin, wrap};

pub const PX: i32 = 1 << 16;
/// One pixel per second, in 1/65536 pixel per step.
const SPEED: i32 = PX / STEPS;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Screen {
    Title,
    Play,
    Pause,
    Over,
    /// The world waits while the player takes a picture: [`Game::snap`] asks for it, [`Game::photographed`] goes on.
    Camera,
}
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Cue {
    Bump,
    Topple,
    Door,
    Marble,
    Parcel,
    Delivered,
    Alarm,
    Caught,
    Over,
    Low,
    Shutter,
}
/// What sounds all the time: the wheels' pitch (0: none), the horn, the vacuums nearby (0..100).
#[derive(Clone, Copy, PartialEq, Eq, Default, Debug)]
pub struct SoundState {
    pub motor_hz: u32,
    pub horn: bool,
    pub vacuum: u8,
}

/// The makes of tin car.
pub struct Kind {
    /// In English and in French.
    pub name: (&'static str, &'static str),
    /// Half the length and half the width, pixels.
    pub long: i32,
    pub wide: i32,
    /// Pixels per second, and per second squared.
    pub top: i32,
    pub pull: i32,
    /// Radius of its tightest turn, pixels.
    pub turn: i32,
    /// A sixteenth of the sideways speed is lost this many times per step.
    pub grip: i32,
}
pub static KINDS: [Kind; 5] = [
    Kind { name: ("TIN BUG", "COCCINELLE"), long: 15, wide: 9, top: 150, pull: 110, turn: 30, grip: 3 },
    Kind { name: ("COMET", "COMÈTE"), long: 18, wide: 9, top: 205, pull: 160, turn: 36, grip: 2 },
    Kind { name: ("BREAD VAN", "CAMION DU BOULANGER"), long: 19, wide: 10, top: 130, pull: 85, turn: 34, grip: 3 },
    Kind { name: ("TROLLEYBUS", "TROLLEYBUS"), long: 28, wide: 11, top: 110, pull: 60, turn: 46, grip: 4 },
    Kind { name: ("TRACTOR", "TRACTEUR"), long: 14, wide: 10, top: 90, pull: 130, turn: 24, grip: 5 },
];

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Driver {
    /// A townsperson, on the way to a crossing.
    Folk,
    Nobody,
    Postman,
}
#[derive(Clone, Copy, Debug)]
pub struct Car {
    pub kind: u8,
    pub colour: u8,
    pub driver: Driver,
    pub x: i32,
    pub y: i32,
    pub heading: i32,
    pub vx: i32,
    pub vy: i32,
    /// Turn of the key on its back.
    pub key: i32,
    to: (u8, u8),
    dir: u8,
    next: u8,
    blocked: u16,
    ahead: bool,
    hurry: u16,
}
#[derive(Clone, Copy, Debug)]
pub struct Folk {
    pub x: i32,
    pub y: i32,
    pub heading: i32,
    /// Steps left lying down.
    pub down: u16,
    pub look: u8,
}
#[derive(Clone, Copy, Debug)]
pub struct Vacuum {
    pub on: bool,
    pub x: i32,
    pub y: i32,
    pub heading: i32,
    /// Steps left spinning, hit by a marble.
    pub dizzy: u16,
}
#[derive(Clone, Copy, Debug, Default)]
pub struct Marble {
    pub x: i32,
    pub y: i32,
    vx: i32,
    vy: i32,
    pub life: u8,
}
/// Where the postman has to go, in pixels.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Job {
    pub carrying: bool,
    /// A picture postcard: the player takes the picture.
    pub card: bool,
    pub x: i32,
    pub y: i32,
}

pub const CARS: usize = 16;
pub const FOLK: usize = 14;
/// The mainspring when fully wound, seconds.
pub const SPRING: i32 = 120;
/// Mess for one more vacuum.
const MESS: i32 = 100;

pub struct Game {
    pub album: &'static mut Album,
    pub french: bool,
    /// What the picture is for: the stamp, or a postcard.
    pub portrait: bool,
    /// The lens on the screen's side.
    pub selfie: bool,
    pub snap: bool,
    /// Steps PRINT has been held on the last screen; negative until it has been let go.
    print_held: i32,
    print_wanted: bool,
    pub town: Town,
    pub screen: Screen,
    pub cars: [Car; CARS],
    pub folk: [Folk; FOLK],
    pub vacuums: [Vacuum; 4],
    pub marbles: [Marble; 4],
    /// The postman: on foot, or where their car is.
    pub x: i32,
    pub y: i32,
    pub heading: i32,
    pub riding: Option<usize>,
    pub walking: bool,
    go: bool,
    reverse: bool,
    pub job: Job,
    /// What is left in the mainspring, steps.
    pub spring: i32,
    pub mess: i32,
    pub pouch: i32,
    pub score: u32,
    pub best: u32,
    pub delivered: u32,
    pub streak: u32,
    /// Steps the vacuums have been at the postman.
    grabbed: i32,
    pub message: &'static str,
    pub message_left: u16,
    /// The middle of the view, 1/65536 pixel.
    pub cam_x: i32,
    pub cam_y: i32,
    pub clock: u32,
    pub cues: [Option<Cue>; 4],
    before: Held,
    rng: Rng,
    /// Steps to the postman for each tile of the town, 255: far.
    way: [[u8; 64]; 64],
    queue: [(u8, u8); 1024],
}

// 32 bits are enough up to 100 pixels, and four times as fast as 64 on this CPU.
fn dot(vx: i32, vy: i32, a: i32) -> i32 {
    (((vx >> 4) * (sin(a) >> 2)) >> 8) - (((vy >> 4) * (cos(a) >> 2)) >> 8)
}
/// `v` in the direction `a`.
pub fn along(v: i32, a: i32) -> (i32, i32) {
    (((v >> 4) * (sin(a) >> 2)) >> 8, -(((v >> 4) * (cos(a) >> 2)) >> 8))
}
fn near(ax: i32, ay: i32, bx: i32, by: i32, pixels: i32) -> bool {
    let (dx, dy) = ((ax - bx) >> 16, (ay - by) >> 16);
    dx.abs() < pixels && dy.abs() < pixels && dx * dx + dy * dy < pixels * pixels
}

impl Car {
    pub fn kind(&self) -> &'static Kind {
        &KINDS[self.kind as usize]
    }
    /// Pixels per second, forwards.
    pub fn speed(&self) -> i32 {
        dot(self.vx, self.vy, self.heading) / SPEED
    }
    fn fits(&self, town: &Town, x: i32, y: i32, heading: i32) -> bool {
        let k = self.kind();
        let (fx, fy) = along(k.long * PX, heading);
        let (rx, ry) = along(k.wide * PX, heading + 0x4000);
        [(1, 1), (1, -1), (0, 1), (0, -1), (-1, 1), (-1, -1)]
            .iter()
            .all(|&(f, r)| !town.solid((x + f * fx + r * rx) >> 16, (y + f * fy + r * ry) >> 16))
    }
    /// One step on tin wheels. `gas` and `steer`: -1, 0, 1. Says how hard it hit a wall, pixels per second.
    fn roll(&mut self, town: &Town, gas: i32, brake: bool, steer: i32, top: i32) -> i32 {
        let k = self.kind();
        let mut f = dot(self.vx, self.vy, self.heading);
        let mut side = dot(self.vx, self.vy, self.heading + 0x4000);
        let v = f / SPEED;
        if steer != 0 {
            // pushing against a wall it still turns, giving way a pixel at a time, so that it does not stay stuck
            let pace = if gas != 0 && v.abs() < 25 { 25 * gas } else { v };
            let turn = (163 * pace / k.turn).clamp(-430, 430) * steer;
            let to = (self.heading + turn) & 0xffff;
            let (bx, by) = along(-gas.signum() * PX, self.heading);
            if self.fits(town, self.x, self.y, to) {
                self.heading = to;
            } else if self.fits(town, self.x + bx, self.y + by, to) {
                (self.x, self.y, self.heading) = (self.x + bx, self.y + by, to);
            }
        }
        if brake {
            f -= f.signum() * (260 * SPEED / STEPS).min(f.abs());
        } else if gas > 0 && v < top {
            f += k.pull * SPEED / STEPS;
        } else if gas < 0 && v > -50 {
            f -= 80 * SPEED / STEPS;
        } else {
            f -= f >> 7;
            // let go of, the postman's car rolls to a halt
            if self.driver == Driver::Postman {
                f -= f.signum() * (150 * SPEED / STEPS).min(f.abs());
            }
        }
        side -= side * k.grip / 16;
        let (ax, ay) = along(f, self.heading);
        let (bx, by) = along(side, self.heading + 0x4000);
        (self.vx, self.vy) = (ax + bx, ay + by);
        self.key = (self.key + f / 64) & 0xffff;
        self.slide(town)
    }
    fn slide(&mut self, town: &Town) -> i32 {
        let (x, y) = (self.x + self.vx, self.y + self.vy);
        if self.fits(town, x, y, self.heading) {
            (self.x, self.y) = (x, y);
            return 0;
        }
        let hit;
        if self.fits(town, x, self.y, self.heading) {
            self.x = x;
            hit = self.vy.abs();
            self.vy = -self.vy / 3;
        } else if self.fits(town, self.x, y, self.heading) {
            self.y = y;
            hit = self.vx.abs();
            self.vx = -self.vx / 3;
        } else {
            hit = self.vx.abs().max(self.vy.abs());
            (self.vx, self.vy) = (-self.vx / 3, -self.vy / 3);
        }
        hit / SPEED
    }
    /// Is this place (1/65536 pixel) within `more` pixels of the car's body?
    pub fn covers(&self, x: i32, y: i32, more: i32) -> bool {
        if !near(self.x, self.y, x, y, 48) {
            return false;
        }
        let k = self.kind();
        let (dx, dy) = (x - self.x, y - self.y);
        dot(dx, dy, self.heading).abs() >> 16 < k.long + more && dot(dx, dy, self.heading + 0x4000).abs() >> 16 < k.wide + more
    }
}

impl Game {
    /// Sets up a game where it is: it is too large for the stack.
    pub fn new(seed: u32, album: &'static mut Album) -> Self {
        album.open();
        let car = Car {
            kind: 0, colour: 0, driver: Driver::Nobody, x: 0, y: 0, heading: 0, vx: 0, vy: 0, key: 0, to: (0, 0), dir: 0, next: 0, blocked: 0, ahead: false, hurry: 0,
        };
        let mut g = Game {
            album,
            french: true,
            portrait: false,
            selfie: false,
            snap: false,
            print_held: -1,
            print_wanted: false,
            town: Town { tiles: [[0; 64]; 64], buildings: [Default::default(); 200], count: 0 },
            screen: Screen::Title,
            cars: [car; CARS],
            folk: [Folk { x: 0, y: 0, heading: 0, down: 0, look: 0 }; FOLK],
            vacuums: [Vacuum { on: false, x: 0, y: 0, heading: 0, dizzy: 0 }; 4],
            marbles: [Marble::default(); 4],
            x: 0,
            y: 0,
            heading: 0x4000,
            riding: None,
            walking: false,
            go: false,
            reverse: false,
            job: Job { carrying: false, card: false, x: 0, y: 0 },
            spring: 0,
            mess: 0,
            pouch: 0,
            score: 0,
            best: 0,
            delivered: 0,
            streak: 0,
            grabbed: 0,
            message: "",
            message_left: 0,
            cam_x: 0,
            cam_y: 0,
            clock: 0,
            cues: [None; 4],
            before: Held(0xff),
            rng: Rng(seed | 1),
            way: [[255; 64]; 64],
            queue: [(0, 0); 1024],
        };
        g.town.build();
        g.start();
        g.screen = Screen::Title;
        g
    }
    fn start(&mut self) {
        let (x, y) = crossing(3, 2);
        (self.x, self.y) = ((x + 48) * PX, (y + 48) * PX);
        (self.cam_x, self.cam_y) = (self.x, self.y);
        self.heading = 0;
        self.riding = None;
        (self.walking, self.go, self.reverse) = (false, false, false);
        self.spring = 90 * STEPS;
        (self.mess, self.score, self.delivered, self.streak, self.grabbed) = (0, 0, 0, 0, 0);
        self.pouch = 8;
        self.vacuums.iter_mut().for_each(|v| v.on = false);
        self.marbles.iter_mut().for_each(|m| m.life = 0);
        for i in 0..CARS {
            self.place_car(i, true);
        }
        for i in 0..FOLK {
            self.place_folk(i, true);
        }
        self.new_job(false);
        self.say("FETCH THE PARCEL", "VA CHERCHER LE COLIS");
        self.screen = Screen::Play;
    }
    /// The text in the player's language.
    pub fn tr(&self, en: &'static str, fr: &'static str) -> &'static str {
        if self.french { fr } else { en }
    }
    fn say(&mut self, en: &'static str, fr: &'static str) {
        (self.message, self.message_left) = (self.tr(en, fr), 150);
    }
    fn cue(&mut self, c: Cue) {
        if let Some(free) = self.cues.iter_mut().find(|q| q.is_none()) {
            *free = Some(c);
        }
    }
    /// Out of the picture, but not far?
    fn hidden(&self, x: i32, y: i32) -> bool {
        let (dx, dy) = ((x - (self.cam_x >> 16)).abs(), (y - (self.cam_y >> 16)).abs());
        dx > 195 || dy > 155
    }
    fn far(&self, x: i32, y: i32) -> bool {
        let (dx, dy) = (((x - self.cam_x) >> 16).abs(), ((y - self.cam_y) >> 16).abs());
        dx > 420 || dy > 380
    }

    /// Puts a car on a road near the postman, out of sight unless the game is starting.
    fn place_car(&mut self, i: usize, anywhere: bool) {
        for _ in 0..12 {
            let (a, b, dir) = (self.rng.below(8) as usize, self.rng.below(8) as usize, self.rng.below(4) as usize);
            if !open(a, b, dir) {
                continue;
            }
            let (dx, dy) = DIRS[dir];
            let to = ((a as i32 + dx) as usize, (b as i32 + dy) as usize);
            let ((x0, y0), (x1, y1)) = (crossing(a, b), crossing(to.0, to.1));
            let length = (x1 - x0).abs() + (y1 - y0).abs();
            let s = 60 + self.rng.below((length - 120).max(1) as u32) as i32;
            // every third car is parked, on the pavement; on a bridge there is none
            let parked = i % 3 == 0 && !(b.min(to.1) == 3 && dx == 0);
            let off = if parked { 46 } else { 16 };
            let (x, y) = (x0 + dx * s - dy * off, y0 + dy * s + dx * off);
            if self.far(x * PX, y * PX) || (if anywhere { near(x * PX, y * PX, self.x, self.y, 50) } else { !self.hidden(x, y) }) {
                continue;
            }
            let kind = [0, 0, 1, 2, 2, 3, 4, 1][self.rng.below(8) as usize];
            let car = Car {
                kind,
                colour: self.rng.below(7) as u8,
                driver: if parked { Driver::Nobody } else { Driver::Folk },
                x: x * PX,
                y: y * PX,
                heading: dir as i32 * 0x4000,
                vx: 0,
                vy: 0,
                key: 0,
                to: (to.0 as u8, to.1 as u8),
                dir: dir as u8,
                next: 0,
                blocked: 0,
                ahead: false,
                hurry: 0,
            };
            if !car.fits(&self.town, car.x, car.y, car.heading) || self.cars.iter().enumerate().any(|(j, c)| j != i && near(c.x, c.y, car.x, car.y, 56)) {
                continue;
            }
            self.cars[i] = car;
            self.choose_way(i);
            return;
        }
    }
    fn choose_way(&mut self, i: usize) {
        let c = &self.cars[i];
        let (x, y, back) = (c.to.0 as usize, c.to.1 as usize, (c.dir as usize + 2) % 4);
        let first = self.rng.below(4) as usize;
        let next = (0..4).map(|k| (first + k) % 4).find(|&d| d != back && open(x, y, d)).unwrap_or(back);
        self.cars[i].next = next as u8;
    }
    fn place_folk(&mut self, i: usize, anywhere: bool) {
        for _ in 0..12 {
            let x = (self.cam_x >> 16) + self.rng.below(640) as i32 - 320;
            let y = (self.cam_y >> 16) + self.rng.below(560) as i32 - 280;
            if matches!(self.town.at(x, y), tile::PAVEMENT | tile::YARD | tile::RUG) && (anywhere || self.hidden(x, y)) {
                let heading = self.rng.below(4) as i32 * 0x4000;
                self.folk[i] = Folk { x: x * PX, y: y * PX, heading, down: 0, look: self.rng.below(5) as u8 };
                return;
            }
        }
    }
    /// The next place to go: the parcel's shelf, or the house that waits for it.
    fn new_job(&mut self, carrying: bool) {
        let (mut best, mut at) = (i32::MAX, (0, 0));
        // farther as the day goes on
        let want = if carrying { 500 + (self.delivered as i32 * 70).min(700) } else { 260 };
        for _ in 0..10 {
            let (cx, cy) = crossing(self.rng.below(7) as usize, self.rng.below(7) as usize);
            let (x, y) = (cx + 48, cy + 48); // the pavement south-east of the crossing
            let d = ((x - (self.x >> 16)).abs() + (y - (self.y >> 16)).abs() - want).abs();
            if d < best && !near(x * PX, y * PX, self.x, self.y, 100) {
                (best, at) = (d, (x, y));
            }
        }
        if best != i32::MAX {
            // the second parcel is a picture postcard, and every third one after it
            let card = if carrying { self.job.card } else { self.delivered % 3 == 1 };
            self.job = Job { carrying, card, x: at.0, y: at.1 };
        }
    }
    pub fn level(&self) -> i32 {
        (self.mess / MESS).min(4)
    }
    fn make_mess(&mut self, n: i32) {
        let before = self.level();
        self.mess = (self.mess + n).min(5 * MESS - 1);
        if before == 0 && self.level() > 0 {
            self.say("TIDY-UP TIME!", "ON RANGE TOUT !");
            self.cue(Cue::Alarm);
        }
    }

    pub fn step(&mut self, held: Held) {
        self.cues = [None; 4];
        self.clock = self.clock.wrapping_add(1);
        let pressed = Held(held.0 & !self.before.0);
        self.before = held;
        match self.screen {
            Screen::Camera => {
                if pressed.has(Held::BACK) {
                    self.no_picture(false);
                } else if pressed.has(Held::M) {
                    self.selfie = !self.selfie;
                } else if pressed.has(Held::SHUTTER) || pressed.has(Held::PRINT) {
                    self.snap = true;
                }
                return;
            }
            Screen::Title | Screen::Over => {
                if self.screen == Screen::Over {
                    self.print_held = if !held.has(Held::PRINT) { 0 } else if self.print_held < 0 { -1 } else { self.print_held + 1 };
                    self.print_wanted |= self.print_held == STEPS;
                }
                if self.screen == Screen::Title && (pressed.has(Held::UP) || pressed.has(Held::DOWN)) {
                    self.french = !self.french;
                }
                if pressed.has(Held::BACK) {
                    (self.screen, self.portrait, self.selfie, self.snap) = (Screen::Camera, true, true, false);
                    return;
                }
                // M steers: after a shift it may still be in use
                if pressed.has(Held::SHUTTER) || self.screen == Screen::Title && pressed.has(Held::M) {
                    self.rng.0 = (self.rng.0 ^ self.clock.wrapping_mul(0x9e37_79b1)) | 1;
                    self.start();
                    self.cue(Cue::Parcel);
                    return;
                }
                // the town goes on by itself
                self.go = false;
                self.town_life(Held(0));
            }
            Screen::Pause => {
                if pressed.0 != 0 {
                    self.screen = Screen::Play;
                }
                // the view and the message wait too
                return;
            }
            Screen::Play => {
                if pressed.has(Held::POWER) {
                    self.screen = Screen::Pause;
                    return;
                }
                self.controls(held, pressed);
                self.town_life(held);
                self.vacuums_step();
                self.job_step();
                self.spring -= 1;
                if self.spring < 10 * STEPS && self.spring % STEPS == 0 {
                    self.cue(Cue::Low);
                }
                if self.spring <= 0 {
                    self.best = self.best.max(self.score);
                    self.print_held = -1;
                    self.screen = Screen::Over;
                    self.cue(Cue::Over);
                }
            }
        }
        self.message_left = self.message_left.saturating_sub(1);
        self.camera();
    }
    fn camera(&mut self) {
        // look ahead of a moving car
        let (mut x, mut y) = (self.x, self.y);
        if let Some(i) = self.riding {
            x += (self.cars[i].vx * 24).clamp(-60 * PX, 60 * PX);
            y += (self.cars[i].vy * 20).clamp(-45 * PX, 45 * PX);
        }
        self.cam_x += (x - self.cam_x) >> 4;
        self.cam_y += (y - self.cam_y) >> 4;
        self.cam_x = self.cam_x.clamp(160 * PX, (2048 - 160) * PX);
        self.cam_y = self.cam_y.clamp(120 * PX, (2048 - 102) * PX);
    }

    /// The postman, on foot or at the wheel.
    fn controls(&mut self, held: Held, pressed: Held) {
        // nothing moves by itself: only while UP or DOWN is held
        self.go = held.has(Held::UP) && !held.has(Held::DOWN);
        let steer = held.has(Held::M) as i32 - held.has(Held::BACK) as i32;
        if pressed.has(Held::PRINT) {
            self.door();
        }
        if let Some(i) = self.riding {
            let v = self.cars[i].speed();
            if pressed.has(Held::DOWN) && v.abs() < 12 {
                self.reverse = true;
            } else if !held.has(Held::DOWN) {
                self.reverse = false;
            }
            let gas = if self.go { 1 } else if self.reverse { -1 } else { 0 };
            let top = self.cars[i].kind().top;
            let hit = self.cars[i].roll(&self.town, gas, held.has(Held::DOWN) && !self.reverse, steer, top);
            if hit > 60 {
                self.make_mess(4);
                self.cue(Cue::Bump);
            }
            (self.x, self.y, self.heading) = (self.cars[i].x, self.cars[i].y, self.cars[i].heading);
            self.walking = false;
            return;
        }
        self.heading = (self.heading + steer * 560) & 0xffff;
        self.walking = self.go || held.has(Held::DOWN);
        if self.walking {
            let (dx, dy) = along(if self.go { 62 * SPEED } else { -34 * SPEED }, self.heading);
            if self.walkable(self.x + dx, self.y) {
                self.x += dx;
            }
            if self.walkable(self.x, self.y + dy) {
                self.y += dy;
            }
        }
        if pressed.has(Held::SHUTTER) && self.pouch > 0 {
            if let Some(m) = self.marbles.iter_mut().find(|m| m.life == 0) {
                let (vx, vy) = along(260 * SPEED, self.heading);
                *m = Marble { x: self.x + vx * 3, y: self.y + vy * 3, vx, vy, life: 60 };
                self.pouch -= 1;
                self.cue(Cue::Marble);
            }
        }
    }
    fn walkable(&self, x: i32, y: i32) -> bool {
        let r = 5 * PX;
        [(r, 0), (-r, 0), (0, r), (0, -r)].iter().all(|&(a, b)| !self.town.solid((x + a) >> 16, (y + b) >> 16))
            && !self.cars.iter().any(|c| c.covers(x, y, 4) && !c.covers(self.x, self.y, 4))
    }
    /// PRINT: into the nearest car, or out of this one.
    fn door(&mut self) {
        if let Some(i) = self.riding {
            let c = self.cars[i];
            if c.speed().abs() > 45 {
                self.say("TOO FAST TO GET OUT", "TROP VITE POUR DESCENDRE");
                return;
            }
            // to the left, to the right, behind
            let places = [(0xc000, c.kind().wide + 9), (0x4000, c.kind().wide + 9), (0x8000, c.kind().long + 9)];
            for (a, d) in places {
                let (dx, dy) = along(d * PX, c.heading + a);
                if self.walkable(c.x + dx, c.y + dy) {
                    (self.x, self.y) = (c.x + dx, c.y + dy);
                    self.riding = None;
                    self.go = false;
                    self.cars[i].driver = Driver::Nobody;
                    self.cue(Cue::Door);
                    return;
                }
            }
            return;
        }
        let Some(i) = (0..CARS).filter(|&i| self.cars[i].covers(self.x, self.y, 18)).min_by_key(|&i| hypot((self.cars[i].x - self.x) >> 8, (self.cars[i].y - self.y) >> 8)) else {
            return;
        };
        if self.cars[i].driver == Driver::Folk {
            // the driver hops out where the postman stood
            let f = (0..FOLK).find(|&f| self.hidden(self.folk[f].x >> 16, self.folk[f].y >> 16)).unwrap_or(0);
            self.folk[f] = Folk { x: self.x, y: self.y, heading: (self.heading + 0x8000) & 0xc000, down: 0, look: self.cars[i].colour % 5 };
            self.make_mess(30);
        }
        self.cars[i].driver = Driver::Postman;
        self.riding = Some(i);
        self.go = false;
        let name = self.cars[i].kind().name;
        self.say(name.0, name.1);
        self.cue(Cue::Door);
    }

    /// Everything that lives without the postman.
    fn town_life(&mut self, held: Held) {
        let horn = self.riding.is_some() && held.has(Held::SHUTTER);
        for i in 0..CARS {
            match self.cars[i].driver {
                Driver::Folk => self.drive(i, horn),
                Driver::Nobody => {
                    let c = &mut self.cars[i];
                    if c.vx != 0 || c.vy != 0 {
                        c.roll(&self.town, 0, c.speed().abs() < 20, 0, 0);
                    }
                }
                Driver::Postman => continue,
            }
            if self.far(self.cars[i].x, self.cars[i].y) {
                self.place_car(i, false);
            }
        }
        self.bumps();
        for i in 0..FOLK {
            self.walk(i, horn);
        }
        for i in 0..self.marbles.len() {
            self.marble(i);
        }
    }
    /// A townsperson at the wheel keeps to the right and aims at a point of the lane 40 pixels ahead.
    fn drive(&mut self, i: usize, horn: bool) {
        let c = self.cars[i];
        let (px, py) = (c.x >> 16, c.y >> 16);
        let (nx, ny) = crossing(c.to.0 as usize, c.to.1 as usize);
        let (dx, dy) = DIRS[c.dir as usize];
        let left = (nx - px) * dx + (ny - py) * dy;
        let turn = (c.next + 4 - c.dir) % 4;
        let at = match turn {
            1 => 36,
            3 => 6,
            _ => 0,
        };
        if left < at {
            let (ex, ey) = DIRS[c.next as usize];
            let c = &mut self.cars[i];
            c.dir = c.next;
            c.to = ((c.to.0 as i32 + ex) as u8, (c.to.1 as i32 + ey) as u8);
            self.choose_way(i);
        }
        let c = self.cars[i];
        let (dx, dy) = DIRS[c.dir as usize];
        let (nx, ny) = crossing(c.to.0 as usize, c.to.1 as usize);
        // the point: on the lane's line, ahead
        let (lx, ly) = (nx - dy * 16, ny + dx * 16);
        let (ax, ay) = if dx != 0 { (px + dx * 40, ly) } else { (lx, py + dy * 40) };
        let error = wrap(heading(ax - px, py - ay) - c.heading);
        let steer = if error > 700 { 1 } else if error < -700 { -1 } else { 0 };
        // looking around costs the most here: each car does it at every fourth step
        if (self.clock as usize + i) % 4 == 0 {
            self.cars[i].ahead = self.obstacle(i);
        }
        let ahead = self.cars[i].ahead;
        let slow = left < 70 && turn % 2 == 1 || error.abs() > 5000;
        let mut top = if c.hurry > 0 { 100 } else if slow { 42 } else { 62 };
        let c = &mut self.cars[i];
        c.hurry = c.hurry.saturating_sub(1);
        if horn && near(c.x, c.y, self.x, self.y, 110) {
            c.hurry = 90;
        }
        if ahead {
            c.blocked += 1;
            // after three seconds it pushes through
            if c.blocked < 200 {
                top = 0;
            } else if c.blocked > 280 {
                c.blocked = 0;
            }
        } else {
            c.blocked = c.blocked.saturating_sub(4);
        }
        let v = c.speed();
        c.roll(&self.town, (v < top) as i32, v > top + 6 || top == 0, steer, top);
    }
    /// Is something in front of this car?
    fn obstacle(&self, i: usize) -> bool {
        let c = &self.cars[i];
        let long = c.kind().long;
        let see = long + 12 + c.speed().max(0) / 4;
        let ahead = |x: i32, y: i32, more: i32| {
            if !near(x, y, c.x, c.y, 90) {
                return false;
            }
            let (dx, dy) = (x - c.x, y - c.y);
            let (f, s) = (dot(dx, dy, c.heading) >> 16, dot(dx, dy, c.heading + 0x4000) >> 16);
            f > 0 && f < see + more && s.abs() < 15
        };
        self.cars.iter().enumerate().any(|(j, o)| j != i && ahead(o.x, o.y, if wrap(o.heading - c.heading).abs() & 0x4000 != 0 && wrap(o.heading - c.heading).abs() < 0x6000 { 10 } else { o.kind().long }))
            || self.riding.is_none() && ahead(self.x, self.y, 4)
            || self.folk.iter().any(|f| f.down == 0 && ahead(f.x, f.y, 2))
    }
    /// Cars against cars: each is two discs, front and back.
    fn bumps(&mut self) {
        for i in 0..CARS {
            for j in i + 1..CARS {
                let (a, b) = (self.cars[i], self.cars[j]);
                if !near(a.x, a.y, b.x, b.y, 62) {
                    continue;
                }
                let ends = |c: &Car| {
                    let k = c.kind();
                    let (dx, dy) = along((k.long - k.wide) * PX, c.heading);
                    [(c.x + dx, c.y + dy), (c.x - dx, c.y - dy), (c.x, c.y)]
                };
                let reach = (a.kind().wide + b.kind().wide) << 8;
                let mut worst = (reach, 0, 0);
                for (ax, ay) in ends(&a) {
                    for (bx, by) in ends(&b) {
                        let (dx, dy) = ((bx - ax) >> 8, (by - ay) >> 8);
                        if dx.abs() < reach && dy.abs() < reach {
                            let d = hypot(dx, dy);
                            if d < worst.0 {
                                worst = (d, dx, dy);
                            }
                        }
                    }
                }
                let (d, dx, dy) = worst;
                if d >= reach {
                    continue;
                }
                // along the line between them, 16384 = 1
                let (nx, ny) = if d > 0 { ((dx << 14) / d, (dy << 14) / d) } else { (16384, 0) };
                let across = |vx: i32, vy: i32| ((vx as i64 * nx as i64 + vy as i64 * ny as i64) >> 14) as i32;
                let closing = across(a.vx - b.vx, a.vy - b.vy);
                let push = (reach - d) << 7;
                let part = |v: i32| (((v as i64 * nx as i64) >> 14) as i32, ((v as i64 * ny as i64) >> 14) as i32);
                let (px, py) = part(push);
                let (vx, vy) = part(if closing > 0 { closing * 5 / 8 } else { 0 });
                for (k, s) in [(i, -1), (j, 1)] {
                    let c = &mut self.cars[k];
                    if c.fits(&self.town, c.x + s * px, c.y + s * py, c.heading) {
                        c.x += s * px;
                        c.y += s * py;
                    }
                    c.vx += s * vx;
                    c.vy += s * vy;
                }
                if closing > 45 * SPEED && (self.riding == Some(i) || self.riding == Some(j)) {
                    self.make_mess(18);
                    self.cue(Cue::Bump);
                }
            }
        }
    }
    fn walk(&mut self, i: usize, horn: bool) {
        let mut f = self.folk[i];
        if self.far(f.x, f.y) {
            self.place_folk(i, false);
            return;
        }
        if f.down > 0 {
            f.down -= 1;
            self.folk[i] = f;
            return;
        }
        if let Some(c) = self.cars.iter().find(|c| c.covers(f.x, f.y, 3) && c.speed().abs() > 25) {
            f.down = 160;
            let mine = c.driver == Driver::Postman;
            self.folk[i] = f;
            if mine {
                self.make_mess(28);
                self.cue(Cue::Topple);
            }
            return;
        }
        let run = horn && near(f.x, f.y, self.x, self.y, 90);
        let (dx, dy) = along(if run { 60 } else { 20 } * SPEED, f.heading);
        let (nx, ny) = (f.x + dx, f.y + dy);
        let ahead = self.town.at((nx + dx.signum() * 6 * PX) >> 16, (ny + dy.signum() * 6 * PX) >> 16);
        let fine = matches!(ahead, tile::PAVEMENT | tile::YARD | tile::RUG | tile::RUG_FLOWER) && !self.cars.iter().any(|c| c.covers(nx, ny, 5) && !c.covers(f.x, f.y, 5));
        if fine && self.rng.below(700) != 0 {
            (f.x, f.y) = (nx, ny);
        } else {
            f.heading = self.rng.below(4) as i32 * 0x4000;
        }
        self.folk[i] = f;
    }
    fn marble(&mut self, i: usize) {
        let mut m = self.marbles[i];
        if m.life == 0 {
            return;
        }
        m.life -= 1;
        m.x += m.vx;
        m.y += m.vy;
        if self.town.at(m.x >> 16, m.y >> 16) == tile::BLOCK {
            m.life = 0;
        }
        if let Some(v) = self.vacuums.iter_mut().find(|v| v.on && near(v.x, v.y, m.x, m.y, 15)) {
            v.dizzy = 5 * STEPS as u16;
            m.life = 0;
            self.score += 25;
            self.cue(Cue::Bump);
        } else if let Some(f) = self.folk.iter_mut().find(|f| f.down == 0 && near(f.x, f.y, m.x, m.y, 9)) {
            f.down = 160;
            m.life = 0;
            self.make_mess(28);
            self.cue(Cue::Topple);
        } else if self.cars.iter().any(|c| c.covers(m.x, m.y, 0)) {
            m.life = 0;
            self.make_mess(8);
            self.cue(Cue::Bump);
        }
        self.marbles[i] = m;
    }

    /// How many tiles to the postman, from every tile up to 24 away.
    fn find_ways(&mut self) {
        self.way = [[255; 64]; 64];
        let (x, y) = ((self.x >> 21).clamp(0, 63) as u8, (self.y >> 21).clamp(0, 63) as u8);
        self.way[y as usize][x as usize] = 0;
        self.queue[0] = (x, y);
        let (mut head, mut tail) = (0, 1);
        while head != tail {
            let (x, y) = self.queue[head % 1024];
            head += 1;
            let d = self.way[y as usize][x as usize] + 1;
            if d > 24 {
                break;
            }
            for (dx, dy) in DIRS {
                let (nx, ny) = ((x as i32 + dx) as usize, (y as i32 + dy) as usize);
                if nx < 64 && ny < 64 && self.town.tiles[ny][nx] < tile::RIVER && self.way[ny][nx] == 255 && tail - head < 1024 {
                    self.way[ny][nx] = d;
                    self.queue[tail % 1024] = (nx as u8, ny as u8);
                    tail += 1;
                }
            }
        }
    }
    fn vacuums_step(&mut self) {
        let level = self.level() as usize;
        if self.clock % 24 == 0 && self.vacuums.iter().any(|v| v.on) {
            self.find_ways();
        }
        let mut touching = false;
        let mut close = false;
        let slow = self.riding.is_none_or(|i| self.cars[i].speed().abs() < 35);
        for i in 0..4 {
            let mut v = self.vacuums[i];
            if !v.on {
                if i < level && self.clock % 32 == i as u32 * 8 {
                    let (a, b) = (self.rng.below(8) as usize, self.rng.below(8) as usize);
                    let (x, y) = (ROADS_X[a] * TILE + 32, ROADS_Y[b] * TILE + 32);
                    if self.hidden(x, y) && !self.far(x * PX, y * PX) {
                        self.vacuums[i] = Vacuum { on: true, x: x * PX, y: y * PX, heading: 0, dizzy: 0 };
                    }
                }
                continue;
            }
            if i >= level && self.hidden(v.x >> 16, v.y >> 16) || self.far(v.x, v.y) {
                self.vacuums[i].on = false;
                continue;
            }
            if v.dizzy > 0 {
                v.dizzy -= 1;
                v.heading = (v.heading + 1500) & 0xffff;
                self.vacuums[i] = v;
                continue;
            }
            close |= near(v.x, v.y, self.x, self.y, 230);
            // downhill on the map of ways, straight at the postman when near
            let (tx, ty) = (v.x >> 21, v.y >> 21);
            let mut goal = (self.x, self.y);
            let here = self.way[ty.clamp(0, 63) as usize][tx.clamp(0, 63) as usize];
            if here > 1 && here != 255 {
                for (dx, dy) in DIRS {
                    let (nx, ny) = (tx + dx, ty + dy);
                    if (0..64).contains(&nx) && (0..64).contains(&ny) && self.way[ny as usize][nx as usize] < here {
                        goal = ((nx * TILE + 16) * PX, (ny * TILE + 16) * PX);
                        break;
                    }
                }
            }
            let to = if i < level { heading(goal.0 - v.x, v.y - goal.1) } else { heading(v.x - self.x, self.y - v.y) };
            v.heading = (v.heading + wrap(to - v.heading).clamp(-1400, 1400)) & 0xffff;
            // quicker than a postman, slower than most cars
            let pace = if self.riding.is_some() { 104 + i as i32 * 10 } else { 70 + i as i32 * 3 };
            let (dx, dy) = along(pace * SPEED, v.heading);
            let r = 9 * PX;
            let free = |x: i32, y: i32| [(r, r), (-r, r), (r, -r), (-r, -r)].iter().all(|&(a, b)| !self.town.solid((x + a) >> 16, (y + b) >> 16));
            let was = v;
            let apart = |x: i32, y: i32| (0..4).all(|j| j == i || !self.vacuums[j].on || !near(x, y, self.vacuums[j].x, self.vacuums[j].y, 22) || near(was.x, was.y, self.vacuums[j].x, self.vacuums[j].y, 22));
            if free(v.x + dx, v.y) && apart(v.x + dx, v.y) {
                v.x += dx;
            }
            if free(v.x, v.y + dy) && apart(v.x, v.y + dy) {
                v.y += dy;
            }
            touching |= match self.riding {
                Some(c) => self.cars[c].covers(v.x, v.y, 14),
                None => near(v.x, v.y, self.x, self.y, 17),
            };
            self.vacuums[i] = v;
        }
        self.grabbed = if touching && slow { self.grabbed + 1 } else { (self.grabbed - 1).max(0) };
        if self.grabbed > if self.riding.is_some() { 90 } else { 26 } {
            self.tidied();
        }
        // out of their sight the mess is forgotten
        if self.mess > 0 && !close && self.clock % 9 == 0 {
            self.mess -= 1;
            if self.mess == MESS - 1 {
                self.say("ALL TIDY AGAIN", "TOUT EST RANGÉ");
            }
        }
    }
    /// Caught: back to the toy box by the nearest crossing, without the parcel.
    fn tidied(&mut self) {
        if let Some(i) = self.riding.take() {
            self.cars[i].driver = Driver::Nobody;
        }
        let (x, y) = crossing(3, 2);
        (self.x, self.y) = ((x + 48) * PX, (y + 48) * PX);
        (self.cam_x, self.cam_y) = (self.x, self.y);
        self.vacuums.iter_mut().for_each(|v| v.on = false);
        (self.mess, self.grabbed, self.streak, self.go) = (0, 0, 0, false);
        self.spring -= 15 * STEPS;
        self.pouch = self.pouch.max(4);
        self.new_job(false);
        self.say("TIDIED AWAY! -15 S", "AU COFFRE ! -15 S");
        self.cue(Cue::Caught);
    }
    fn job_step(&mut self) {
        if !near(self.x, self.y, self.job.x * PX, self.job.y * PX, 34) {
            return;
        }
        if !self.job.carrying {
            if self.job.card {
                (self.screen, self.portrait, self.selfie, self.snap) = (Screen::Camera, false, false, false);
                self.go = false;
                return;
            }
            self.new_job(true);
            self.say("NOW DELIVER IT", "PORTE-LE À LA BOÎTE");
            self.cue(Cue::Parcel);
            return;
        }
        self.streak += 1;
        self.delivered += 1;
        self.score += 100 * self.streak.min(9);
        self.spring = (self.spring + (34 - self.delivered as i32).max(20) * STEPS).min(SPRING * STEPS);
        self.pouch = (self.pouch + 4).min(12);
        if self.job.card {
            self.album.hung += 1;
            self.score += 150;
        }
        if self.job.card {
            self.say("YOUR PICTURE IS UP!", "TA PHOTO EST AFFICHÉE !");
        } else {
            self.say("DELIVERED! REWOUND", "LIVRÉ ! REMONTÉ !");
        }
        self.new_job(false);
        self.cue(Cue::Delivered);
    }

    /// The picture is taken: 320 x 240, brightness and V, U pairs.
    pub fn photographed(&mut self, luma: &[u8], chroma: &[u8]) {
        self.cue(Cue::Shutter);
        self.snap = false;
        if self.portrait {
            self.album.keep(PORTRAIT, luma, chroma);
            self.album.portrait = true;
            self.screen = Screen::Title;
            return;
        }
        let slot = self.album.hung % HUNG;
        self.album.keep(slot, luma, chroma);
        self.screen = Screen::Play;
        self.new_job(true);
        self.say("POST YOUR PICTURE", "POSTE TA PHOTO");
    }
    /// The player does not want to, or the camera does not work: the postcard becomes a parcel.
    pub fn no_picture(&mut self, broken: bool) {
        self.snap = false;
        if self.portrait {
            self.screen = Screen::Title;
            return;
        }
        self.job.card = false;
        self.screen = Screen::Play;
        self.new_job(true);
        if broken {
            self.say("NO CAMERA: A PARCEL", "PAS DE PHOTO : UN COLIS");
        } else {
            self.say("NOW DELIVER IT", "PORTE-LE À LA BOÎTE");
        }
    }
    /// PRINT has been held for a second after a shift. True once: a picture takes several steps, so the request waits to be taken.
    pub fn wants_print(&mut self) -> bool {
        core::mem::take(&mut self.print_wanted) && self.screen == Screen::Over
    }

    pub fn sound(&self) -> SoundState {
        if self.screen != Screen::Play {
            return SoundState::default();
        }
        let d = self.vacuums.iter().filter(|v| v.on).map(|v| hypot((v.x - self.x) >> 16, (v.y - self.y) >> 16)).min().unwrap_or(999);
        SoundState {
            motor_hz: self.riding.map_or(0, |i| 45 + self.cars[i].speed().unsigned_abs() * 3 / 4),
            horn: self.riding.is_some() && self.before.has(Held::SHUTTER),
            vacuum: ((260 - d).max(0) / 4) as u8,
        }
    }
}
