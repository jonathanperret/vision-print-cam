//! Plays a script and writes pictures: drive-host OUT_PREFIX SECONDS [key:from:to ...] [@seconds ...] [set:help=0,light=2,errands=1,pedals=1] [log]
use drive_core::{Game, HEIGHT, Held, Pixels, Screen, WIDTH, palette, postcard};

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
    let _ = palette::HAZE;
}
fn main() {
    let a: Vec<String> = std::env::args().collect();
    let secs: f64 = a[2].parse().unwrap();
    let mut keys = vec![];
    let mut shots = vec![];
    let mut g = Box::new(Game::new(7));
    let mut log = false;
    for s in &a[3..] {
        if let Some(t) = s.strip_prefix('@') {
            shots.push((t.parse::<f64>().unwrap() * 64.0) as u32);
        } else if let Some(v) = s.strip_prefix("set:") {
            for kv in v.split(',') {
                let (k, v) = kv.split_once('=').unwrap();
                let v: i32 = v.parse().unwrap();
                match k {
                    "help" => g.settings.help = v as u8,
                    "light" => g.settings.light = v as u8,
                    "errands" => g.settings.errands = v != 0,
                    "pedals" => g.settings.pedals = v != 0,
                    "clock" => g.clock = v * 60 * 64,
                    "screen" => g.screen = if v == 0 { Screen::Title } else { Screen::Drive },
                    "x" => g.car.x = v << 16,
                    "z" => g.car.z = v << 16,
                    "h" => g.car.heading = v * 46603,
                    "view" => g.view = v as u8,
                    "cruise" => g.cruise = v,
                    "print" => g.can_print = v != 0,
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
        g.step(Held(held));
        if log && t % 32 == 0 {
            println!("{:6.1} x {:4} z {:4} h {:3} {:3} km/h cruise {} gear {} rpm {} skid {} {:?} {} {:?} {:?}", t as f64 / 64.0, g.car.x >> 16, g.car.z >> 16, g.car.angle() * 360 / 65536, g.car.kmh(),
                g.cruise, g.car.gear, g.car.rpm, g.car.skid, g.car.surface, g.street(), g.junction, g.cues.iter().flatten().collect::<Vec<_>>());
        }
        if shots.contains(&t) {
            g.draw(&mut b);
            n += 1;
            save(&g, &b, &format!("{}{n:02}.ppm", a[1]));
            if g.can_print {
                g.town(&mut b);
                let mut p = [(0, 0, 0); 256];
                g.palette(&mut p);
                let (w, h) = (postcard::DOTS as usize, postcard::LINES);
                let mut o = vec![255u8; w * h];
                postcard::compose(&g, &b, &p, &mut |x, y, c| if (0..w as i32).contains(&x) && (0..h as i32).contains(&y) { o[y as usize * w + x as usize] = c });
                println!("card: {}% black", 100 - o.iter().map(|&v| v as usize).sum::<usize>() * 100 / 255 / w / h);
                std::fs::write(format!("{}{n:02}.pgm", a[1]), [format!("P5 {w} {h} 255\n").into_bytes(), o].concat()).unwrap();
            }
        }
    }
}
