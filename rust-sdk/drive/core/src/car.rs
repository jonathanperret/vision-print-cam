//! The player's car: a bicycle model with an engine, five gears, tyres that let go, springs, and bumping into things.
use crate::fixed::{cos, div, heading, hypot, mul, q, sin, sqrt};
use crate::map::{self, Surface, TILE, TILES, obj};

/// What the driver's feet and hands do.
#[derive(Clone, Copy, Default, Debug)]
pub struct Controls {
    /// Front wheels, radians 1/65536, right positive.
    pub steer: i32,
    /// 0..65536.
    pub gas: i32,
    pub brake: i32,
    pub reverse: bool,
}

/// 1/65536: metres, m/s, radians.
#[derive(Clone)]
pub struct Car {
    pub x: i32,
    pub z: i32,
    /// 1/256 of an angle step: 2^24 to the turn.
    pub heading: i32,
    /// Forward and to the right.
    pub vx: i32,
    pub vy: i32,
    pub yaw: i32,
    pub steer: i32,
    /// Body on its springs, against the ground, and how fast.
    pub pitch: i32,
    pub roll: i32,
    pitch_v: i32,
    roll_v: i32,
    /// The ground under it.
    pub y: i32,
    pub slope: i32,
    pub bank: i32,
    /// 0 reverse, 1..5.
    pub gear: u8,
    /// Revolutions per minute.
    pub rpm: i32,
    shifting: u8,
    pub surface: Surface,
    /// How hard the tyres slide, 0..65536.
    pub skid: i32,
    /// Of the last step: 1/65536 m/s lost in a bump.
    pub bump: i32,
    pub braking: bool,
    /// Metres driven.
    pub driven: u32,
    rest: i32,
}

/// Wheelbase halves: centre of mass to the front and rear axle.
const FRONT: i32 = q(1.1);
const REAR: i32 = q(1.35);
pub const WHEELBASE: i32 = q(2.45);
/// Speed at 6000 rpm in each gear, m/s, and the pull at full torque, m/s2.
static TOP: [i32; 6] = [q(9.0), q(12.0), q(20.0), q(29.0), q(39.0), q(52.0)];
static PULL: [i32; 6] = [q(3.0), q(4.4), q(2.9), q(2.05), q(1.55), q(1.15)];
const DT: i32 = 6; // shift: steps of 1/64 s

/// Side force of an axle for a slip angle: rises to 1 at 0.107 rad and stays there.
fn tyre(slip: i32) -> i32 {
    let x = slip.clamp(-7_022, 7_022) * 14;
    x - mul(mul(mul(x, x), x), q(4.0 / 27.0))
}

impl Car {
    pub fn at(x: i32, z: i32, heading: i32) -> Self {
        let mut c = Car {
            x, z, heading: heading << 8, vx: 0, vy: 0, yaw: 0, steer: 0, pitch: 0, roll: 0, pitch_v: 0, roll_v: 0, y: 0, slope: 0, bank: 0, gear: 1, rpm: 800,
            shifting: 0, surface: Surface::Road, skid: 0, bump: 0, braking: false, driven: 0, rest: 0,
        };
        c.settle(true);
        c
    }
    pub fn angle(&self) -> i32 {
        self.heading >> 8 & 0xffff
    }
    /// km/h, forward positive.
    pub fn kmh(&self) -> i32 {
        (mul(self.vx, q(3.6)) + 0x8000) >> 16
    }
    pub fn stopped(&self) -> bool {
        self.vx.abs() < q(0.25)
    }

    /// The lie of the ground under the car.
    fn settle(&mut self, now: bool) {
        let a = self.angle();
        let (x, z) = (self.x >> 8, self.z >> 8);
        let (s, c) = (sin(a), cos(a));
        let h = |f: i32, r: i32| map::height(x + ((s * f + c * r) >> 14), z + ((c * f - s * r) >> 14)) << 8;
        let (f, b, l, r) = (h(320, 0), h(-320, 0), h(0, -192), h(0, 192));
        // rises over 2.5 m and 1.5 m: small angles
        let (slope, bank, y) = ((f - b) * 2 / 5, (l - r) * 2 / 3, (f + b) / 2);
        if now {
            (self.slope, self.bank, self.y) = (slope, bank, y);
        } else {
            self.slope += (slope - self.slope) >> 3;
            self.bank += (bank - self.bank) >> 3;
            self.y += (y - self.y) >> 1;
        }
    }

    pub fn step(&mut self, c: &Controls, others: &[(i32, i32, i32)], time: u32) {
        self.bump = 0;
        self.braking = c.brake > 0;
        let v = self.vx.abs();
        let before = self.surface;
        self.surface = map::surface(self.x >> 8, self.z >> 8);
        let grass = self.surface == Surface::Grass;
        if before != self.surface && v > q(1.0) && (before == Surface::Road) != (self.surface == Surface::Road) {
            self.pitch_v += v.min(q(14.0)) >> 6; // the kerb
            self.roll_v += v.min(q(14.0)) >> 7;
        }
        if grass && v > q(1.0) {
            let n = (time.wrapping_mul(2_654_435_761) >> 16) as i32 - 0x8000;
            self.pitch_v += mul(n, v.min(q(14.0)) >> 6);
            self.roll_v += mul((n * 7) as i16 as i32, v.min(q(14.0)) >> 6);
        }

        // engine and gears
        let g = self.gear as usize;
        let turning = div(v, TOP[g]) as i64 * 6000 >> 16;
        let wanted = (turning as i32).max(850 + (c.gas >> 5).min(900) * (v < q(3.0)) as i32);
        self.rpm += (wanted - self.rpm) >> 2;
        if self.shifting > 0 {
            self.shifting -= 1;
        } else if c.reverse {
            self.gear = 0;
        } else if g == 0 {
            self.gear = 1;
        } else if turning as i32 > 2500 + (c.gas * 5 >> 7) && g < 5 {
            self.gear += 1;
            self.shifting = 14;
        } else if g > 1 && (turning as i32) < 1250 + (c.gas >> 6) {
            self.gear -= 1;
            self.shifting = 8;
        }
        let r = self.rpm.min(6200);
        let torque = q(0.72) + if r < 3500 { (r - 800) * 7 } else { 18_900 - (r - 3500) * 4 };
        let mut ax = if self.shifting > 0 { 0 } else { mul(mul(c.gas, torque), PULL[self.gear as usize]) };
        if c.reverse {
            ax = -ax;
        }
        // what slows it: air, rolling, engine, grass, brakes; and the hill
        let mut drag = mul(mul(v, v), q(0.0005)) + q(0.12) + if c.gas == 0 { q(0.35) } else { 0 };
        if grass {
            drag += q(0.7) + mul(v, q(0.22));
        }
        let grip = if grass { q(5.0) } else { q(9.0) };
        drag += mul(c.brake, if grass { q(4.0) } else { q(6.5) });
        let hill = -mul(self.slope, q(9.8));
        let along = ax + hill;
        if v < q(0.3) && (along.abs() < drag || c.gas == 0) {
            self.vx = 0; // stands
            ax = 0;
        } else {
            ax = along - if self.vx > 0 { drag } else { -drag };
            let new = self.vx + (ax >> DT);
            self.vx = if (new > 0) != (self.vx > 0) && self.vx != 0 && along.abs() < drag { 0 } else { new };
        }

        // tyres
        self.steer += (c.steer - self.steer) / 5;
        let share = |x: i32| (grip - ax.abs() / 3).max(q(1.0)) as i64 * x as i64 >> 16;
        let slow = v.max(q(3.0));
        let front = mul(self.vx, self.steer) - (self.vy + mul(self.yaw, FRONT));
        let rear = -(self.vy - mul(self.yaw, REAR));
        let (sf, sr) = (div(front, slow), div(rear, slow));
        // braking loads the front, pulling away the rear
        let load = mul(ax, q(0.02));
        let ff = mul(share(q(0.55) - load) as i32, tyre(sf));
        let fr = mul(share(q(0.45) + load) as i32, tyre(sr));
        let ay = ff + fr;
        self.vy += (ay - mul(self.vx, self.yaw)) >> DT;
        self.yaw += mul(mul(ff, FRONT) - mul(fr, REAR), q(0.81)) >> DT;
        self.vx += mul(self.vy, self.yaw) >> DT;
        if self.vx == 0 {
            self.vy = 0;
            self.yaw = 0;
        }
        let slide = sf.abs().max(sr.abs()) - 6_000;
        self.skid = if v > q(4.0) && !grass { (slide * 12).clamp(0, 65_536) } else { 0 };
        if c.brake > 60_000 && v > q(6.0) && !grass {
            self.skid = self.skid.max(9_000);
        }

        // move; 2^24 / 2 pi = 2670177 angle steps to the radian
        self.heading = (self.heading + ((self.yaw as i64 * 2_670_177) >> 22) as i32) & 0xff_ffff;
        let a = self.angle();
        let (s, k) = (sin(a) as i64, cos(a) as i64);
        let (x0, z0) = (self.x, self.z);
        self.x += ((self.vx as i64 * s + self.vy as i64 * k) >> (14 + DT)) as i32;
        self.z += ((self.vx as i64 * k - self.vy as i64 * s) >> (14 + DT)) as i32;
        self.collide(others);
        if map::surface(self.x >> 8, self.z >> 8) == Surface::Water {
            (self.x, self.z) = (x0, z0);
            self.vx = 0;
            self.vy = 0;
        }
        self.rest += self.vx.abs() >> DT;
        self.driven += (self.rest >> 16) as u32;
        self.rest &= 0xffff;

        // the body on its springs: dives under the brakes, leans out of the bend
        let spring = |p: &mut i32, v: &mut i32, to: i32| {
            *v += (mul(to - *p, q(90.0)) - mul(*v, q(6.0))) >> DT;
            *v = (*v).clamp(-q(1.0), q(1.0));
            *p = (*p + (*v >> DT)).clamp(-q(0.12), q(0.12));
        };
        let nose = if self.vx == 0 { 0 } else { mul(ax.clamp(-q(8.0), q(8.0)), q(0.0055)) };
        spring(&mut self.pitch, &mut self.pitch_v, nose);
        spring(&mut self.roll, &mut self.roll_v, -mul(ay.clamp(-q(9.0), q(9.0)), q(0.007)));
        self.settle(false);
    }

    /// Two circles along the car against everything solid nearby and the other cars.
    fn collide(&mut self, others: &[(i32, i32, i32)]) {
        const R: i32 = 240;
        let a = self.angle();
        for part in [280, -280] {
            let (px, pz) = ((self.x >> 8) + ((sin(a) * part) >> 14), (self.z >> 8) + ((cos(a) * part) >> 14));
            let mut push = |nx: i32, nz: i32, d: i32| self.push(nx, nz, d, part);
            for &(x, z, h) in others {
                if (x - px).abs() > 1200 || (z - pz).abs() > 1200 {
                    continue;
                }
                for o in [260, -260] {
                    let (dx, dz) = (px - x - ((sin(h) * o) >> 14), pz - z - ((cos(h) * o) >> 14));
                    circle(dx, dz, R + 230, &mut push);
                }
            }
            let (t0, t1) = ((px - 600).div_euclid(TILE), (px + 600).div_euclid(TILE));
            for tz in (pz - 600).div_euclid(TILE)..=(pz + 600).div_euclid(TILE) {
                for tx in t0..=t1 {
                    let Some(t) = map::tile(tx, tz) else { continue };
                    for o in map::objects(t) {
                        let (dx, dz) = (px - tx * TILE - o.0[1] as i32 * 32, pz - tz * TILE - o.0[2] as i32 * 32);
                        let (hw, hd) = match o.0[0] {
                            obj::TREE | obj::FIR => {
                                circle(dx, dz, R + 50, &mut push);
                                continue;
                            }
                            obj::LAMP | obj::LIGHT => {
                                circle(dx, dz, R + 16, &mut push);
                                continue;
                            }
                            obj::PARKED if o.0[7] & 1 == 1 => (530, 215),
                            obj::PARKED => (215, 530),
                            obj::PERSON | obj::BOAT => continue,
                            _ => (o.0[3] as i32 * 16, o.0[4] as i32 * 16),
                        };
                        // nearest point of the rectangle
                        let (cx, cz) = (dx.clamp(-hw, hw), dz.clamp(-hd, hd));
                        if cx == dx && cz == dz {
                            // the middle is inside: out by the shorter way
                            if hw - dx.abs() < hd - dz.abs() {
                                push(dx.signum() * 16384, 0, hw - dx.abs() + R);
                            } else {
                                push(0, dz.signum() * 16384, hd - dz.abs() + R);
                            }
                        } else {
                            circle(dx - cx, dz - cz, R, &mut push);
                        }
                    }
                }
            }
        }
        // the end of the world
        let (lo, hi) = (q(6.0), (TILES * 32 - 6) << 16);
        if self.x < lo || self.x > hi || self.z < lo || self.z > hi {
            self.x = self.x.clamp(lo, hi);
            self.z = self.z.clamp(lo, hi);
            self.bump = self.vx.abs() / 2;
            self.vx = 0;
        }
    }

    /// Out of a solid by `d` (1/256 m) along the normal (16384 = 1), which hits `part` in front of the middle.
    fn push(&mut self, nx: i32, nz: i32, d: i32, part: i32) {
        self.x += (nx * d) >> 6;
        self.z += (nz * d) >> 6;
        let a = self.angle();
        let (s, c) = (sin(a), cos(a));
        // the normal as the car sees it
        let (f, r) = ((nx * s + nz * c) >> 14, (nx * c - nz * s) >> 14);
        let into = ((self.vx as i64 * f as i64 + self.vy as i64 * r as i64) >> 14) as i32;
        if into < 0 {
            let back = -(into + (into >> 3)) as i64;
            self.vx += ((back * f as i64) >> 14) as i32;
            self.vy += ((back * r as i64) >> 15) as i32;
            // turned along the wall
            self.yaw += (((back * r as i64) >> 14) as i32 >> 3) * part.signum();
            self.yaw = self.yaw.clamp(-q(1.2), q(1.2));
            self.bump = self.bump.max(-into);
            self.pitch_v += (into >> 5).clamp(-q(0.5), 0) * part.signum();
        }
    }

    /// The largest steering angle that makes sense at this speed.
    pub fn most_steer(&self) -> i32 {
        let v = self.vx.abs().max(q(1.0));
        div(mul(q(5.5), WHEELBASE), mul(v, v)).min(q(0.55))
    }
    /// The steering that leads to a point (1/256 m).
    pub fn steer_to(&self, x: i32, z: i32) -> i32 {
        let (dx, dz) = (x - (self.x >> 8), z - (self.z >> 8));
        let d = hypot(dx, dz).max(256);
        let off = heading(dx, dz) - self.angle();
        // 2 L sin(off) / d
        let s = sin(off) as i64 * 2 * WHEELBASE as i64 / d as i64;
        (s >> 6).clamp(-(q(0.6) as i64), q(0.6) as i64) as i32
    }
}
fn circle(dx: i32, dz: i32, r: i32, push: &mut impl FnMut(i32, i32, i32)) {
    if dx.abs() >= r || dz.abs() >= r || dx * dx + dz * dz >= r * r {
        return;
    }
    let d = sqrt((dx * dx + dz * dz) as u64) as i32;
    if d == 0 {
        push(16384, 0, r);
    } else {
        push(dx * 16384 / d, dz * 16384 / d, r - d);
    }
}
