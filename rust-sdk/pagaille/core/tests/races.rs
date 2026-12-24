//! The circuits can be driven, the commentators' lines fit in their box, and no key brings the game down.
use pagaille_core::{Game, HEIGHT, Held, Mode, Pixels, Race, Screen, WIDTH, talk, tracks::TRACKS, vehicles::KINDS, world::World};

fn land(n: usize) -> World {
    let mut w = World::empty();
    w.load(&TRACKS[n], n as i32 * 77 + 5, &mut || {});
    w
}
fn picture() -> Box<Pixels> {
    vec![0u8; WIDTH * HEIGHT].try_into().unwrap()
}

#[test]
fn every_vehicle_gets_round_every_circuit() {
    for (n, t) in TRACKS.iter().enumerate() {
        let w = land(n);
        assert!(t.allowed >> t.proposed & 1 == 1, "{}", t.name);
        for k in (0..KINDS.len() as u8).filter(|k| t.allowed >> k & 1 == 1) {
            let mut r = Race::new();
            r.line_up(&w, &[k], 0, 3);
            while r.racers[0].finish.is_none() {
                r.step(&w, None);
                assert!(r.time < 64 * 240, "{} never ends in {}", t.name, KINDS[k as usize].name);
            }
        }
    }
}

#[test]
fn six_of_them_finish_together() {
    for n in 0..TRACKS.len() {
        let w = land(n);
        let t = &TRACKS[n];
        let mut r = Race::new();
        r.line_up(&w, &[t.proposed; 6], 0, 9);
        while r.racers.iter().any(|r| r.finish.is_none()) {
            r.step(&w, None);
            assert!(r.time < 64 * 300, "{}: {:?}", t.name, r.racers.map(|r| (r.lap, r.at, r.stuck)));
        }
        let mut places = r.racers.map(|r| r.place);
        places.sort();
        assert_eq!(places, [0, 1, 2, 3, 4, 5]);
    }
}

#[test]
fn the_road_goes_nowhere_near_the_edge_and_is_dry_for_wheels() {
    for (n, t) in TRACKS.iter().enumerate() {
        let w = land(n);
        for s in &w.road {
            assert!((40 * 256..600 * 256).contains(&s.x) && (40 * 256..600 * 256).contains(&s.z), "{} {} {}", t.name, s.x / 256, s.z / 256);
            assert!(!(s.wet && t.allowed & 1 == 1), "{}", t.name);
        }
        // no two parts of the road so close that they run into each other
        let l = w.road.len();
        for i in 0..l {
            for j in i + 8..l.min(i + l - 8) {
                let d = (((w.road[i].x - w.road[j].x) as f64).hypot((w.road[i].z - w.road[j].z) as f64) / 256.0) as i32;
                assert!(d > t.half * 2 / 256 + 6, "{}: points {i} and {j} are {d} m apart", t.name);
            }
        }
    }
}

#[test]
fn lines_fit() {
    let long = pagaille_core::vehicles::DRIVERS.iter().map(|d| d.0.chars().count()).max().unwrap();
    for s in talk::all().map(|s| s.1).chain(TRACKS.iter().flat_map(|t| t.intro)) {
        assert!(s.lines().count() <= 2, "{s}");
        for l in s.lines() {
            let n = l.chars().count() + if l.contains("{}") { long - 2 } else { 0 };
            assert!(n <= 43, "{n}: {l}");
            assert!(l.chars().all(|c| (c as u32) < 256), "a letter the fonts do not have: {l}");
        }
    }
    for t in &TRACKS {
        assert!(t.name.chars().count() <= 26 && t.name.chars().chain(t.place.chars()).all(|c| (c as u32) < 256));
    }
}

/// Keys at random for a long time, with overflow checks, and pictures from wherever that leads.
#[test]
fn random_keys() {
    let mut b = picture();
    for seed in 1..=8u32 {
        let mut g = Box::new(Game::new(seed * 77));
        let mut r = seed.wrapping_mul(0x9E37_79B9) | 1;
        let mut held = 0;
        g.can_print = true;
        for t in 0..64 * 60 * 6 {
            if t % 13 == 0 {
                r ^= r << 13;
                r ^= r >> 17;
                r ^= r << 5;
                held = match r % 16 {
                    0 => Held::UP | Held::BACK,
                    1 => Held::DOWN | Held::M,
                    2 => Held::SHUTTER,
                    3 | 4 => Held::BACK,
                    5 | 6 => Held::M,
                    7 | 8 => Held::UP,
                    9 => Held::DOWN,
                    10 => Held::PRINT,
                    11 if r >> 8 & 15 == 0 => Held::POWER,
                    _ => 0,
                };
            }
            if t % 16 == 0 {
                g.draw_and(&mut b, &mut || {});
            }
            g.step(Held(held));
        }
    }
}

#[test]
fn a_cup_from_start_to_ham() {
    let mut b = picture();
    let mut g = Box::new(Game::new(5));
    g.draw_and(&mut b, &mut || {});
    g.autopilot = true;
    g.mode = Mode::Cup;
    g.track = 0;
    let (mut races, mut last, mut t) = (0, Screen::Title, 0u32);
    loop {
        g.draw_and(&mut b, &mut || {});
        for _ in 0..32 {
            t += 1;
            // SHUTTER now and then goes on everywhere but in the race, where it is the horn
            g.step(Held(if g.screen != Screen::Race && t % 64 == 0 { Held::SHUTTER } else { 0 }));
            if g.screen != last {
                if g.screen == Screen::Results {
                    races += 1;
                }
                last = g.screen;
                if races == 8 && g.screen == Screen::Menu {
                    assert_eq!(g.points.iter().sum::<i32>(), 8 * 28);
                    return;
                }
            }
        }
        assert!(t < 64 * 60 * 60, "after {races} races");
    }
}
