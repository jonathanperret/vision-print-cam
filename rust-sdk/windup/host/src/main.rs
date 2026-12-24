//! Plays a script and writes pictures: windup-host OUT_PREFIX SECONDS SEED [KEY:FROM:TO ...] [@SECONDS ...] [mess=N]
use windup_core::{Game, HEIGHT, Held, Pixels, WIDTH, palette::COLOURS};

fn main() {
    let a: Vec<String> = std::env::args().collect();
    let steps = |s: &str| (s.parse::<f64>().unwrap() * 64.0) as u32;
    let (mut keys, mut shots) = (vec![], vec![]);
    let mut g = Box::new(Game::new(a[3].parse().unwrap()));
    let mut mess = 0;
    for s in &a[4..] {
        if let Some(t) = s.strip_prefix('@') {
            shots.push(steps(t));
        } else if let Some(n) = s.strip_prefix("mess=") {
            mess = n.parse().unwrap();
        } else {
            let v: Vec<&str> = s.split(':').collect();
            let k = match v[0] {
                "UP" => Held::UP,
                "DOWN" => Held::DOWN,
                "BACK" => Held::BACK,
                "M" => Held::M,
                "SHUTTER" => Held::SHUTTER,
                "PRINT" => Held::PRINT,
                "POWER" => Held::POWER,
                _ => panic!("{s}"),
            };
            keys.push((k, steps(v[1]), steps(v[2])));
        }
    }
    let mut b: Box<Pixels> = vec![0u8; WIDTH * HEIGHT].try_into().unwrap();
    let mut n = 0;
    for t in 0..steps(&a[2]) {
        g.step(Held(keys.iter().filter(|k| (k.1..k.2).contains(&t)).fold(0, |a, k| a | k.0)));
        if t == 128 && mess > 0 {
            g.mess = mess;
        }
        for c in g.cues.iter().flatten() {
            println!("{:.1} {c:?}", t as f32 / 64.0);
        }
        if shots.contains(&t) {
            let polygons = g.draw(&mut b);
            n += 1;
            println!("{:.1} s: {polygons} polygons, at {} {}, riding {:?}, score {}", t as f32 / 64.0, g.x >> 16, g.y >> 16, g.riding, g.score);
            let mut o = format!("P6 {WIDTH} {HEIGHT} 255\n").into_bytes();
            for i in b.iter() {
                let c = COLOURS[*i as usize];
                o.extend([c.0, c.1, c.2]);
            }
            std::fs::write(format!("{}{n:02}.ppm", a[1]), o).unwrap();
        }
    }
}
