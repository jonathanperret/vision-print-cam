//! Plays a script and writes pictures: pagaille-host OUT_PREFIX SECONDS [KEY:from:to ...] [@seconds ...] [set:track=2,vehicle=4,screen=race,...] [log]
//!                     or tables of all circuits driven by themselves: pagaille-host laps
use pagaille_core::{Game, HEIGHT, Held, Mode, Pixels, Race, Screen, WIDTH, diploma, tracks::TRACKS, world::World};

fn key(k: &str) -> u8 {
    match k {
        "UP" => Held::UP,
        "DOWN" => Held::DOWN,
        "BACK" => Held::BACK,
        "M" => Held::M,
        "SHUTTER" => Held::SHUTTER,
        "PRINT" => Held::PRINT,
        "POWER" => Held::POWER,
        _ => panic!("{k}"),
    }
}
fn save(g: &Game, b: &Pixels, name: &str) {
    let mut p = [(0, 0, 0); 256];
    g.palette(&mut p);
    let mut o = format!("P6 {WIDTH} {HEIGHT} 255\n").into_bytes();
    for i in b.iter() {
        let c = p[*i as usize];
        o.extend([c.0, c.1, c.2]);
    }
    std::fs::write(name, o).unwrap();
}
fn laps() {
    for (n, t) in TRACKS.iter().enumerate() {
        let mut w = World::empty();
        w.load(t, n as i32 * 77 + 5, &mut || {});
        let kinds: Vec<u8> = (0..8).filter(|k| t.allowed >> k & 1 == 1).collect();
        println!("{}: {} m, {} pieces, {} points", t.name, w.road.len() * 10, w.pieces.len(), w.points.len());
        for k in kinds {
            let mut r = Race::new();
            r.line_up(&w, &[k], 0, 3);
            let mut air = 0;
            let mut off = 0;
            while r.racers[0].finish.is_none() && r.time < 64 * 400 {
                r.step(&w, None);
                air = air.max(r.racers[0].air);
                off += !r.racers[0].on_road as u32;
            }
            println!("  {k}: best lap {:5.1} s, longest hop {:.1} s, off the road {:.1} s{}", r.racers[0].best as f32 / 64.0, air as f32 / 64.0, off as f32 / 64.0, if r.racers[0].finish.is_none() { "  DID NOT FINISH" } else { "" });
        }
    }
}
fn main() {
    let a: Vec<String> = std::env::args().collect();
    if a[1] == "laps" {
        return laps();
    }
    let secs: f64 = a[2].parse().unwrap();
    let (mut keys, mut shots, mut log) = (vec![], vec![], false);
    let mut g = Box::new(Game::new(7));
    for s in &a[3..] {
        if let Some(t) = s.strip_prefix('@') {
            shots.push((t.parse::<f64>().unwrap() * 64.0) as u32);
        } else if let Some(v) = s.strip_prefix("set:") {
            for kv in v.split(',') {
                let (k, v) = kv.split_once('=').unwrap();
                let n = v.parse::<i32>().unwrap_or(0);
                match k {
                    "track" => (g.track, g.vehicle) = (n as usize, TRACKS[n as usize].proposed),
                    "vehicle" => g.vehicle = n as u8,
                    "inside" => g.inside = n != 0,
                    "mode" => g.mode = [Mode::Single, Mode::Cup, Mode::Clock][n as usize],
                    "auto" => g.auto = n != 0,
                    "pilot" => g.autopilot = n != 0,
                    "print" => g.can_print = n != 0,
                    "screen" => g.screen = if v == "race" { Screen::Race } else { Screen::Menu },
                    _ => panic!("{k}"),
                }
            }
        } else if s == "log" {
            log = true;
        } else {
            let v: Vec<&str> = s.split(':').collect();
            keys.push((key(v[0]), (v[1].parse::<f64>().unwrap() * 64.0) as u32, (v[2].parse::<f64>().unwrap() * 64.0) as u32));
        }
    }
    let mut b: Box<Pixels> = vec![0u8; WIDTH * HEIGHT].try_into().unwrap();
    let mut n = 0;
    for t in 0..(secs * 64.0) as u32 {
        let held = keys.iter().filter(|k| (k.1..k.2).contains(&t)).fold(0, |a, k| a | k.0);
        if t % 4 == 0 || shots.contains(&t) {
            g.draw_and(&mut b, &mut || {});
        }
        if shots.contains(&t) {
            n += 1;
            save(&g, &b, &format!("{}{n:02}.ppm", a[1]));
            println!("{n:02}: {} polygons", g.polygons());
            if g.wants_print() {
                g.land(&mut b, &mut || {});
                let mut p = [(0, 0, 0); 256];
                g.palette(&mut p);
                let (w, h) = (diploma::DOTS as usize, diploma::LINES);
                let mut o = vec![255u8; w * h];
                diploma::compose(&g, &b, &p, &mut |x, y, c| if (0..w as i32).contains(&x) && (0..h as i32).contains(&y) { o[y as usize * w + x as usize] = c });
                std::fs::write(format!("{}{n:02}.pgm", a[1]), [format!("P5 {w} {h} 255\n").into_bytes(), o].concat()).unwrap();
            }
        }
        g.step(Held(held));
        if log && t % 32 == 0 {
            let r = &g.race.racers[0];
            println!("{:5.1} {:?} at {} lap {} side {} {} km/h air {} place {} turbo {} {:?}", t as f64 / 64.0, g.screen, r.at, r.lap, r.side / 256, r.kmh(), r.air, r.place, r.turbo, g.speech.as_ref().map(|s| &s.text));
        }
    }
}
