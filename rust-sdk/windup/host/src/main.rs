//! Plays a script and writes pictures: windup-host OUT_PREFIX SECONDS SEED [KEY:FROM:TO ...] [@SECONDS ...] [mess=N] [hung=N] [sheet]: with `sheet`, the printed page after the last step
use windup_core::{Game, HEIGHT, Held, Pixels, WIDTH, palette::colour};

fn main() {
    let a: Vec<String> = std::env::args().collect();
    let steps = |s: &str| (s.parse::<f64>().unwrap() * 64.0) as u32;
    let (mut keys, mut shots) = (vec![], vec![]);
    let mut g = Box::new(Game::new(a[3].parse().unwrap(), Box::leak(Box::new(windup_core::Album::new()))));
    let (mut mess, mut sheet) = (0, false);
    for s in &a[4..] {
        if let Some(t) = s.strip_prefix('@') {
            shots.push(steps(t));
        } else if s == "sheet" {
            sheet = true;
        } else if let Some(n) = s.strip_prefix("hung=") {
            g.album.hung = n.parse().unwrap();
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
        if g.screen == windup_core::Screen::Camera && g.snap {
            // a made-up scene: a round thing on a table
            let (mut l, mut c) = (vec![0u8; WIDTH * HEIGHT], vec![128u8; WIDTH * HEIGHT / 2]);
            for y in 0..HEIGHT as i32 {
                for x in 0..WIDTH as i32 {
                    let ball = (x - 160).pow(2) + (y - 110).pow(2) < 70 * 70;
                    l[(y * 320 + x) as usize] = if ball { 210 - ((x - 130).pow(2) + (y - 80).pow(2)).isqrt() as u8 } else if y > 150 { 90 } else { (60 + x / 4) as u8 };
                    let i = (y / 2 * 320 + x / 2 * 2) as usize;
                    (c[i], c[i + 1]) = if ball { (190, 90) } else if y > 150 { (145, 105) } else { (115, 150) };
                }
            }
            g.photographed(&l, &c);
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
                let c = colour(*i);
                o.extend([c.0, c.1, c.2]);
            }
            std::fs::write(format!("{}{n:02}.ppm", a[1]), o).unwrap();
        }
    }
    if sheet {
        let h = windup_core::sheet::lines(&g);
        g.draw_town(&mut b);
        let mut o = vec![255u8; 384 * h];
        windup_core::sheet::compose(&g, &b, &mut |x, y, v| if (0..384).contains(&x) && (0..h as i32).contains(&y) { o[y as usize * 384 + x as usize] = v });
        std::fs::write(format!("{}-sheet.pgm", a[1]), [format!("P5 384 {h} 255\n").into_bytes(), o].concat()).unwrap();
    }
}
