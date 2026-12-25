use drive_core::car::{Car, Controls};
use drive_core::fixed::{Rng, heading, hypot, q, sin, wrap};
use drive_core::map::{self, Surface};
use drive_core::traffic::{CARS, light_for};
use drive_core::*;

fn game(seed: u32, help: u8) -> Box<Game> {
    let mut g = Box::new(Game::new(seed));
    g.settings.help = help;
    g.screen = Screen::Drive;
    g
}
fn picture() -> Box<Pixels> {
    vec![0u8; WIDTH * HEIGHT].try_into().unwrap()
}

#[test]
fn headings() {
    for i in 0..360 {
        let a = (i as f64).to_radians();
        let h = heading((a.sin() * 100_000.0) as i32, (a.cos() * 100_000.0) as i32);
        assert!(wrap(h - i * 65536 / 360).abs() < 60, "{i} {h}");
        assert!((sin(i * 65536 / 360) as f64 - a.sin() * 16384.0).abs() < 4.0);
    }
}

#[test]
fn accelerates_and_stops() {
    // along the ring road's southern straight: flat enough
    let mut c = Car::at(q(200.0), q(78.0), 0x4000);
    let gas = Controls { gas: 65_536, ..Controls::default() };
    let mut to50 = 0;
    for t in 0..64 * 25 {
        c.step(&gas, &[], t);
        if to50 == 0 && c.kmh() >= 50 {
            to50 = t;
        }
    }
    println!("0-50 in {:.1} s, {} km/h after 25 s, gear {}", to50 as f64 / 64.0, c.kmh(), c.gear);
    assert!((64 * 3..64 * 8).contains(&to50) && (110..170).contains(&c.kmh()));
    let mut c = Car::at(q(200.0), q(78.0), 0x4000);
    c.vx = q(50.0 / 3.6);
    let x = c.x;
    let mut t = 0;
    while !c.stopped() {
        c.step(&Controls { brake: 65_536, ..Controls::default() }, &[], t);
        t += 1;
    }
    let d = (c.x - x) as f64 / 65536.0;
    println!("50-0 in {d:.1} m");
    assert!((10.0..18.0).contains(&d));
}

#[test]
fn slides_when_asked_too_much() {
    let mut c = Car::at(q(200.0), q(78.0), 0x4000);
    c.vx = q(25.0);
    let mut most = 0;
    for t in 0..40 {
        c.step(&Controls { steer: q(0.3), ..Controls::default() }, &[], t);
        most = most.max(c.skid);
        // no more side force than the tyres have
        assert!((c.yaw as f64 / 65536.0 * c.vx as f64 / 65536.0) < 20.0);
    }
    assert!(most > 20_000);
}

#[test]
fn every_lane_is_on_the_road() {
    let mut off = 0;
    for (i, _) in city::EDGES.iter().enumerate() {
        let len = map::length(i as u16);
        for s in (0..len).step_by(256) {
            let (x, z, _) = map::along(i as u16, s);
            off += (map::surface(x, z) != Surface::Road) as u32;
        }
    }
    assert!(off < 10, "{off} m of lane off the road");
}

/// The car drives by itself, through the real game, for ten minutes: no bumps, stays on the road, obeys the lights, sees much of the town.
#[test]
fn sits_back_and_enjoys() {
    let mut total = (0, 0, 0);
    for seed in (0..20).map(|i| 2 * i + 1) {
        let mut g = game(seed, 2);
        let mut last = 0;
        let (mut bumps, mut off, mut red, mut still, mut longest) = (0, 0, 0, 0, 0);
        let mut seen = std::collections::BTreeSet::new();
        for _ in 0..64 * 600 {
            g.step(Held(0));
            for c in g.cues.iter().flatten() {
                if let (Cue::Bump(n), true) = (c, std::env::var("BUMPS").is_ok()) {
                    println!("  bump {n} at {} {} heading {}, {} km/h, lane {:?}", g.car.x >> 16, g.car.z >> 16, g.car.angle() * 360 / 65536, g.car.kmh(), g.junction);
                    for c in g.traffic.cars.iter().filter(|c| (c.x - (g.car.x >> 8)).abs() + (c.z - (g.car.z >> 8)).abs() < 3000) {
                        println!("    car at {} {} heading {} speed {} on lane {} at {}", c.x >> 8, c.z >> 8, c.heading * 360 / 65536, c.v >> 8, c.edge, c.s >> 8);
                    }
                }
                // one scrape is several cues
                if matches!(c, Cue::Bump(_)) {
                    bumps += (g.time > last + 128) as i32;
                    last = g.time;
                }
            }
            off += (g.car.surface != Surface::Road) as i32;
            red += matches!(g.message, Some(("LE FEU ÉTAIT ROUGE", t)) if t == g.time + 160) as i32;
            still = if g.car.stopped() { still + 1 } else { 0 };
            longest = longest.max(still);
            if still == 64 * 50 {
                println!("  stuck at {} {} heading {}, {:?}, lane {:?}", g.car.x >> 16, g.car.z >> 16, g.car.angle() * 360 / 65536, g.junction, g.lane);
                for c in g.traffic.cars.iter().filter(|c| (c.x - (g.car.x >> 8)).abs() + (c.z - (g.car.z >> 8)).abs() < 9000) {
                    println!("    car at {} {} heading {} speed {} on lane {} at {}", c.x >> 8, c.z >> 8, c.heading * 360 / 65536, c.v >> 8, c.edge, c.s >> 8);
                }
            }
            seen.insert(g.street());
        }
        println!("seed {seed}: {} m, {bumps} bumps, {off} steps off the road, {red} reds, longest stand {} s, {} streets", g.car.driven, longest / 64, seen.len());
        total = (total.0 + g.car.driven, total.1 + bumps, total.2 + off / 64);
        assert!(g.car.driven > 3000 && bumps <= 3 && red == 0 && off < 64 * 10 && longest < 64 * 60);
    }
    println!("in 200 minutes: {} km, {} bumps, {} s with the middle off the asphalt", total.0 / 1000, total.1, total.2);
    assert!(total.1 <= 15);
}

/// One key at a time and no helping hand: a player who taps the wheel towards the lane and brakes for bends gets round town.
#[test]
fn one_key_at_a_time() {
    let mut g = game(3, 0);
    g.cruise = 30;
    let mut lane = map::nearest_lane(g.car.x >> 8, g.car.z >> 8, 0, 2000).unwrap();
    let mut rng = Rng(5);
    let mut next = map::follow(lane.edge, 0);
    let (mut off, mut lost, mut key) = (0, 0, 0);
    for t in 0..64 * 300u32 {
        let (x, z, h) = (g.car.x >> 8, g.car.z >> 8, g.car.angle());
        if let Some(l) = map::on_lane(lane.edge, x, z, h, 1500) {
            lane = l;
            if l.along > map::length(l.edge) - 32 {
                lane.edge = next;
                lane.along = 0;
                next = map::follow(next, [0, 1, 3][rng.below(3) as usize]);
            }
        } else if let Some(l) = map::nearest_lane(x, z, h, 3000) {
            lane = l;
            next = map::follow(l.edge, 0);
        } else {
            lost += 1;
        }
        if t % 10 == 0 {
            // a decision six times a second, one key
            let (tx, tz) = map::ahead(lane.edge, next, lane.along + 7 * 256 + g.car.vx.max(0) / 256 / 2);
            let d = wrap(heading(tx - x, tz - z) - h);
            let slow = g.traffic.behind(None, None, lane.edge, next, lane.along) < (g.car.vx >> 8) - 256;
            key = if slow { Held::DOWN } else if d > 900 { Held::M } else if d < -900 { Held::BACK } else if g.cruise < 30 && t % 20 == 0 { Held::UP } else { 0 };
        }
        g.step(Held(key));
        off += (g.car.surface == Surface::Grass) as i32;
    }
    println!("{} m by hand, {off} steps on the grass, {lost} lost", g.car.driven);
    assert!(g.car.driven > 1200 && off < 64 * 10);
}

#[test]
fn traffic_flows() {
    let mut g = game(11, 2);
    let (mut close, mut moved, mut red) = (0, 0i64, 0);
    let mut before = [0u16; CARS];
    for _ in 0..64 * 900 {
        g.step(Held(0));
        let c = &g.traffic.cars;
        for i in 0..CARS {
            moved += c[i].v as i64;
            if c[i].edge != before[i] {
                before[i] = c[i].edge;
            }
            let e = &city::EDGES[c[i].edge as usize];
            if e.lights != 0 && c[i].s > traffic::STOP + 40 && c[i].s - (c[i].v >> 6) <= traffic::STOP + 40 && c[i].v > 0 {
                red += (light_for(c[i].edge, g.time) == 0) as i32;
            }
            for j in 0..i {
                close += (hypot(c[i].x - c[j].x, c[i].z - c[j].z) < 500) as i32;
            }
        }
    }
    let mean = moved as f64 / 256.0 / (64.0 * 900.0 * CARS as f64) * 3.6;
    println!("mean speed of the others {mean:.0} km/h, {close} car-steps closer than 2 m, {red} ran a red light");
    assert!(mean > 18.0 && close < 64 * 30 && red < 25);
}

/// Anything pressed at any time for an hour and a half of driving: no panic (overflow is checked), and the same again.
#[test]
fn random_keys() {
    let run = |seed: u32| {
        let mut g = game(seed, 1);
        g.can_print = seed & 1 == 0;
        let mut r = Rng(seed * 77 + 1);
        let mut b = picture();
        let mut sum = 0u32;
        let mut held = 0;
        for t in 0..64 * 60 * 15 {
            if r.below(20) == 0 {
                held = match r.below(8) {
                    7 => (r.next() >> 9) as u8 & 127,
                    6 => 0,
                    k => 1 << k,
                };
                if r.below(8) != 0 {
                    held &= !Held::POWER;
                }
            }
            g.step(Held(held));
            if t % 50 == 0 {
                g.draw(&mut b);
                sum = b.iter().step_by(97).fold(sum, |s, &p| s.wrapping_mul(31).wrapping_add(p as u32));
            }
        }
        (sum, g.car.x, g.car.z, g.car.driven)
    };
    let a: Vec<_> = std::thread::scope(|s| (1..7).map(|i| s.spawn(move || run(i))).collect::<Vec<_>>().into_iter().map(|h| h.join().unwrap()).collect());
    println!("{a:?}");
    assert_eq!(run(2), a[1]);
}

/// Every place in the town from many sides, and wild cameras.
#[test]
fn draws_everywhere() {
    use drive_core::render::{Camera, Renderer, Scene};
    let mut r = Box::new(Renderer::new());
    let mut b = picture();
    let mut rng = Rng(9);
    let mut most = 0;
    for i in 0..6000 {
        let (x, z) = (rng.below(1024) as i32 * 256 + 7, rng.below(1024) as i32 * 256 + 9);
        let wild = i % 5 == 0;
        let cam = Camera {
            x, z, y: map::height(x, z) + 300 + rng.below(if wild { 8000 } else { 500 }) as i32, heading: rng.below(65536) as i32,
            pitch: if wild { rng.below(9000) as i32 - 4500 } else { -700 }, roll: if wild { rng.below(5000) as i32 - 2500 } else { 0 },
        };
        r.draw(&mut b, &cam, &Scene { cars: &[], own: None, time: i * 77, lamps: (i & 1) as i32 * 256, minutes: 600, signal: [0, 2], player: (x, z), headlights: None, goal: Some((x + 5000, z)) }, &mut || {});
        most = most.max(r.raster.polygons);
    }
    println!("at most {most} polygons");
}

/// Leaving out what houses hide must not change the picture.
#[test]
fn nothing_missing() {
    let mut g = game(5, 2);
    let (mut a, mut b) = (picture(), picture());
    let (mut wrong, mut worst, mut most, mut n, mut full) = (0, 0, (0, 0, 0), 0, 0);
    for t in 0..64 * 600 {
        if t % 1900 == 0 {
            g.view ^= 1;
        }
        g.step(Held(0));
        if t % 37 == 0 {
            g.renderer.all = false;
            g.town(&mut a);
            full += g.work().0;
            g.renderer.all = true;
            g.town(&mut b);
            n += g.work().0;
            let d = a.iter().zip(b.iter()).filter(|(a, b)| a != b).count();
            wrong += d;
            if d > worst {
                if std::env::var("PICTURES").is_ok() {
                    let mut p = [(0, 0, 0); 256];
                    g.palette(&mut p);
                    for (n, x) in [("part", &a), ("all", &b)] {
                        let o: Vec<u8> = x.iter().flat_map(|&i| [p[i as usize].0, p[i as usize].1, p[i as usize].2]).collect();
                        std::fs::write(format!("{}/{n}.ppm", std::env::var("PICTURES").unwrap()), [b"P6 320 240 255\n".to_vec(), o].concat()).unwrap();
                    }
                }
                worst = d;
                most = (t, g.car.x >> 16, g.car.z >> 16);
            }
        }
    }
    println!("{} pixels a picture differ, at most {worst} ({most:?}); polygons {full} of {n}", wrong / (64 * 600 / 37));
    assert!(wrong / (64 * 600 / 37) < 20);
}

/// From the meadow back to a lane, and driving by itself off the road ends there too.
#[test]
fn towed() {
    let mut g = game(2, 2);
    (g.car.x, g.car.z) = (q(240.0), q(880.0));
    for _ in 0..64 * 60 {
        g.step(Held(0));
    }
    assert!(g.car.surface == Surface::Road && g.car.driven > 200);
}

/// The menu, one key at a time: title, a setting, driving, braking to a stand, backing up only on a second press.
#[test]
fn keys_do_what_they_say() {
    let mut g = Box::new(Game::new(1));
    let press = |g: &mut Game, k: u8, steps: u32| {
        for _ in 0..steps {
            g.step(Held(k));
        }
        for _ in 0..4 {
            g.step(Held(0));
        }
    };
    press(&mut g, Held::M, 5);
    assert_eq!(g.screen, Screen::Menu);
    press(&mut g, Held::DOWN, 5);
    press(&mut g, Held::PRINT, 5);
    assert!(g.settings.errands);
    press(&mut g, Held::PRINT, 5);
    press(&mut g, Held::UP, 5);
    press(&mut g, Held::SHUTTER, 5);
    assert_eq!(g.screen, Screen::Drive);
    press(&mut g, 0, 64);
    assert!(g.car.stopped() && g.cruise == 0);
    press(&mut g, Held::UP, 5);
    assert_eq!(g.cruise, 30);
    press(&mut g, 0, 64 * 7);
    assert!((28..=32).contains(&g.car.kmh()), "{}", g.car.kmh());
    press(&mut g, Held::DOWN, 64 * 5);
    assert!(g.car.stopped() && g.car.gear != 0);
    press(&mut g, 0, 64);
    let z = g.car.z;
    press(&mut g, Held::DOWN, 64 * 2);
    assert!(g.car.z < z - q(1.5), "backs up");
    press(&mut g, 0, 64 * 2);
    assert!(g.car.stopped());
    press(&mut g, Held::POWER, 5);
    assert_eq!(g.screen, Screen::Menu);
}

/// Nothing solid stands in a lane.
#[test]
fn lanes_are_clear() {
    let mut hit = std::collections::BTreeSet::new();
    for id in 0..city::EDGES.len() as u16 {
        for s in (0..map::length(id)).step_by(256) {
            let (x, z, h) = map::along(id, s);
            let mut c = Car::at(x << 8, z << 8, h);
            c.step(&Controls::default(), &[], 0);
            if ((c.x >> 8) - x).abs() + ((c.z >> 8) - z).abs() > 8 {
                hit.insert((x / 8192, 31 - z / 8192, id));
            }
        }
    }
    assert!(hit.is_empty(), "tiles (column, row), lane: {hit:?}");
}

/// Readings while UP is down, one after the other; returns what was found beside it after each.
fn beside(b: &mut BesideUp, before: u8, readings: &[u16]) -> Vec<u8> {
    let mut held = before;
    readings.iter().map(|&r| {
        held = b.reading(r, held);
        held
    }).collect()
}

#[test]
fn second_key_beside_up() {
    // the ranges measured on the camera (re/keys/README.md), in any order
    let mut rng = Rng(7);
    let mut noisy = |lo: u16, hi: u16| -> Vec<u16> { (0..200).map(|_| lo + rng.next() as u16 % (hi - lo + 1)).collect() };
    for (lo, hi, want) in [(130, 133, 0), (115, 118, Held::BACK), (123, 126, Held::M), (93, 96, Held::SHUTTER)] {
        let mut b = BesideUp::new();
        beside(&mut b, 0, &[131; 8]);
        let got = beside(&mut b, 0, &noisy(lo, hi));
        let right = got.iter().filter(|&&k| k == want).count();
        assert!(got.iter().all(|&k| k == want || k == 0 || want == 0 && k == 0), "{lo}: {got:?}");
        assert!(right > 150, "{lo}: {right}");
    }
    // UP alone and UP with DOWN never steer
    for (lo, hi) in [(130, 133), (127, 130)] {
        let mut b = BesideUp::new();
        assert!(beside(&mut b, 0, &noisy(lo, hi)).iter().all(|&k| k == 0));
    }
    // a steering key let go as UP comes, or on the way down or up
    for before in [Held::BACK, Held::M] {
        let mut b = BesideUp::new();
        assert!(beside(&mut b, before, &[131; 20])[3..].iter().all(|&k| k == 0));
    }
    for (from, to) in [(131u16, 116u16), (116, 131), (131, 124), (124, 131), (131, 94), (94, 131)] {
        let mut b = BesideUp::new();
        let r: Vec<u16> = [[from; 10], [to; 10]].concat();
        let got = beside(&mut b, 0, &r);
        let allowed = |v: u16| match v { 116 => Held::BACK, 124 => Held::M, 94 => Held::SHUTTER, _ => 0 };
        assert!(got.iter().all(|&k| k == 0 || k == allowed(from) || k == allowed(to)), "{from} {to}: {got:?}");
        assert_eq!(*got.last().unwrap(), allowed(to));
    }
    // held as UP comes: it stays
    for (key, v) in [(Held::BACK, 116), (Held::M, 124)] {
        let mut b = BesideUp::new();
        beside(&mut b, 0, &[131; 8]);
        b.release();
        assert!(beside(&mut b, key, &[v; 20]).iter().all(|&k| k == key));
    }
    // a camera with other resistors: M is found once calibrated, and UP alone and with DOWN still never steer
    for shift in [-6i16, -3, 4] {
        let at = |v: u16| (v as i16 + shift) as u16;
        let new = || BesideUp::calibrated(2102u16.wrapping_add_signed(shift * 16), 1861u16.wrapping_add_signed(shift * 16), 1987u16.wrapping_add_signed(shift * 16), 1506u16.wrapping_add_signed(shift * 16), None, None);
        for (lo, hi, want) in [(130, 133, 0), (127, 130, 0), (115, 118, Held::BACK), (123, 126, Held::M), (93, 96, Held::SHUTTER)] {
            let mut b = new();
            beside(&mut b, 0, &[at(131); 8]);
            let got = beside(&mut b, 0, &noisy(at(lo), at(hi)));
            assert!(got.iter().all(|&k| k == want || k == 0), "{shift} {lo}: {got:?}");
            assert!(got.iter().filter(|&&k| k == want).count() > 150, "{shift} {lo}");
        }
    }
    // the second camera, whose readings hardly move: PRINT too. DOWN is still not taken for it, nor M
    for down in [None, Some(131 * 16)] {
    let new = || BesideUp::calibrated(133 * 16, 118 * 16, 126 * 16, 95 * 16, Some(128 * 16), down);
    let d = if down.is_some() { Held::DOWN } else { 0 };
    for (v, want) in [(133, 0), (131, d), (128, Held::PRINT), (126, Held::M), (118, Held::BACK), (95, Held::SHUTTER)] {
        let mut b = new();
        beside(&mut b, 0, &[133; 8]);
        // now and then one count off
        let readings: Vec<u16> = (0..200).map(|i| if i % 7 == 3 { v - 1 } else if i % 11 == 5 { v + 1 } else { v }).collect();
        let got = beside(&mut b, 0, &readings);
        assert!(got[8..].iter().all(|&k| k == want), "{v}: {got:?}");
        // and on the way from one to another nothing else is found
        for (next, other) in [(133, 0), (126, Held::M), (128, Held::PRINT), (131, d)] {
            let got = beside(&mut b, want, &[next; 12]);
            assert!(got.iter().all(|&k| k == want || k == other || k == 0), "{v} to {next}: {got:?}");
            assert_eq!(*got.last().unwrap(), other);
            beside(&mut b, other, &[v; 12]);
        }
    }
    }
    // a camera on which UP reads low: no phantom to the right
    let mut b = BesideUp::new();
    assert!(beside(&mut b, 0, &noisy(127, 129)).iter().all(|&k| k == 0));
}
