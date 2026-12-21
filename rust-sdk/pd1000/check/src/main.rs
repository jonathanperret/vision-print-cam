//! Compares the Rust port (`pd1000-core`) with the original C of Pocket Dimensional 1000 on the same inputs.
//!
//!   PD_UPSTREAM=/path/to/pocket-dimensional-1000 cargo run --release -- FIXTURES_DIR
//!
//! FIXTURES_DIR holds NN.y640 (640 x 480 luma) and NN.y320 (320 x 240 luma) pairs; synthetic scenes are added. For each scene:
//! scan() over a grid of reticle positions, the viewfinder (lcd_draw) at several positions in both languages, expose() and encounter() at
//! both scales on every band, and a sequence of encounters for the memory of places (returns, matched(), morphology()). Then every
//! sound at every resonance level. Built with overflow checks: an `int` overflow the C would have is a panic here.
use pd1000_core::{hunt, lcd, sound};
use std::{env, fs, path::Path};

unsafe extern "C" {
    fn scan(y: *const u8, stride: i32, x: i32, row: i32) -> u32;
    fn expose(p: *mut u8, scale: i32, x: i32, row: i32, band: i32) -> u32;
    fn encounter(p: *mut u8, scale: i32, x: i32, row: i32, band: i32) -> u32;
    fn matched() -> i32;
    fn morphology() -> i32;
    fn forget();
    fn palette(v: u32) -> u32;
    fn ref_lcd(out: *mut u16, p: *const u8, x: i32, y: i32, code: u32, fr: i32);
    fn ref_sound(pcm: *mut i16, cue: u32, level: u32) -> u32;
}

struct Tally {
    checks: u64,
    failures: u64,
}
impl Tally {
    fn eq<T: PartialEq + std::fmt::Debug>(&mut self, what: &str, rust: T, c: T) {
        self.checks += 1;
        if rust != c {
            self.failures += 1;
            if self.failures <= 30 {
                println!("DIFFERENT: {what}: rust {rust:?} c {c:?}");
            }
        }
    }
    fn bytes<T: PartialEq + Copy + std::fmt::Debug>(&mut self, what: &str, rust: &[T], c: &[T]) {
        self.checks += 1;
        if let Some(i) = rust.iter().zip(c).position(|(a, b)| a != b) {
            self.failures += 1;
            let n = rust.iter().zip(c).filter(|(a, b)| a != b).count();
            if self.failures <= 30 {
                println!("DIFFERENT: {what}: {n} elements differ, first at {i}: rust {:?} c {:?}", rust[i], c[i]);
            }
        }
    }
}

fn synthetic(kind: usize) -> (Vec<u8>, Vec<u8>) {
    // A few made-up scenes: hash noise at several contrasts and scales, stripes, a checkerboard, a flat field, a gradient.
    let mut big = vec![0u8; 640 * 480];
    let h = |x: u32, y: u32, s: u32| -> u32 {
        let mut n = x.wrapping_mul(374761393).wrapping_add(y.wrapping_mul(668265263)).wrapping_add(s.wrapping_mul(2246822519));
        n = (n ^ (n >> 13)).wrapping_mul(1274126177);
        n ^ (n >> 16)
    };
    for y in 0..480u32 {
        for x in 0..640u32 {
            let v = match kind {
                0 => h(x / 3, y / 3, 1) & 255,
                1 => 96 + (h(x / 2, y / 2, 2) & 63),
                2 => if (x / 8 + y / 8) % 2 == 0 { 40 } else { 210 },
                3 => if (x / 5) % 2 == 0 { 30 } else { 230 },
                4 => 128,
                5 => x * 255 / 639,
                6 => (h(x / 12, y / 12, 3) & 255) / 2 + (h(x, y, 4) & 63),
                _ => (((x as i32 - 320).pow(2) + (y as i32 - 240).pow(2)) as u32 / 37) & 255,
            };
            big[(y * 640 + x) as usize] = v as u8;
        }
    }
    let mut small = vec![0u8; 320 * 240];
    for y in 0..240 {
        for x in 0..320 {
            let s = big[2 * y * 640 + 2 * x] as u32 + big[2 * y * 640 + 2 * x + 1] as u32 + big[(2 * y + 1) * 640 + 2 * x] as u32
                + big[(2 * y + 1) * 640 + 2 * x + 1] as u32;
            small[y * 320 + x] = ((s + 2) / 4) as u8;
        }
    }
    (big, small)
}

fn main() {
    let dir = env::args().nth(1);
    let mut scenes: Vec<(String, Vec<u8>, Vec<u8>)> = Vec::new();
    if let Some(dir) = &dir {
        let mut names: Vec<_> = fs::read_dir(dir).unwrap().filter_map(|e| e.ok()).map(|e| e.path()).filter(|p| p.extension().is_some_and(|x| x == "y640")).collect();
        names.sort();
        for p in names {
            let big = fs::read(&p).unwrap();
            let small = fs::read(p.with_extension("y320")).unwrap();
            assert_eq!((big.len(), small.len()), (640 * 480, 320 * 240));
            scenes.push((Path::new(&p).file_stem().unwrap().to_string_lossy().into_owned(), big, small));
        }
    }
    for k in 0..8 {
        let (b, s) = synthetic(k);
        scenes.push((format!("synthetic{k}"), b, s));
    }
    let mut t = Tally { checks: 0, failures: 0 };
    let mut eng = Box::new(hunt::Engine::new());
    let lcd_r = lcd::Lcd::new();
    let mut developed = 0u64;
    let mut found_positions = 0u64;
    let mut forms = [0u32; 7];

    for v in 0..256 {
        t.eq("palette", hunt::palette(v), unsafe { palette(v) });
    }
    for (name, big, small) in &scenes {
        // scan over a grid
        let mut positive: Vec<(i32, i32, u32)> = Vec::new();
        for row in (20..=220).step_by(6) {
            for x in (20..=300).step_by(7) {
                let r = hunt::scan(small, 320, x, row);
                let c = unsafe { scan(small.as_ptr(), 320, x, row) };
                t.eq(&format!("{name} scan({x},{row})"), r, c);
                if r >> 8 != 0 {
                    positive.push((x, row, r >> 8));
                }
            }
        }
        found_positions += positive.len() as u64;
        // the viewfinder
        for &(x, y) in &[(160, 120), (160, 40), (160, 200), (40, 60), (290, 210), (100, 150)] {
            for fr in [false, true] {
                let code = hunt::scan(small, 320, x, y);
                let mut a = vec![0u16; 320 * 240];
                let mut b = vec![0u16; 320 * 240];
                lcd_r.draw(&mut a, small, x, y, code, fr);
                unsafe { ref_lcd(b.as_mut_ptr(), small.as_ptr(), x, y, code, fr as i32) };
                t.bytes(&format!("{name} lcd({x},{y},fr={fr})"), &a, &b);
            }
        }
        // development: every band at a few places (forced bands as well as found ones), both scales, both entry points
        let mut places: Vec<(i32, i32, i32)> = positive.iter().step_by(positive.len().max(1) / 4 + 1).map(|&(x, y, b)| (x, y, b as i32)).collect();
        places.extend([(160, 120, 1), (160, 120, 2), (160, 120, 3), (60, 50, 2), (280, 200, 3)]);
        for &(x, y, band) in &places {
            for s in [1, 2] {
                let src = if s == 1 { small } else { big };
                let mut a = src.clone();
                let mut b = src.clone();
                let ra = eng.expose(&mut a, s, x, y, band);
                let rb = unsafe { expose(b.as_mut_ptr(), s, x, y, band) };
                t.eq(&format!("{name} expose s{s} ({x},{y}) band {band} return"), ra, rb);
                t.eq(&format!("{name} expose s{s} ({x},{y}) band {band} form"), eng.morphology(), unsafe { morphology() });
                t.bytes(&format!("{name} expose s{s} ({x},{y}) band {band} picture"), &a, &b);
                if ra != 0 {
                    developed += 1;
                    forms[eng.morphology() as usize] += 1;
                }
            }
        }
    }
    // The memory of places: a sequence of encounters over the scenes, with repeats and small shifts, both engines in step.
    eng.forget();
    unsafe { forget() };
    let mut returns = 0;
    for round in 0..3 {
        for (i, (name, big, small)) in scenes.iter().enumerate() {
            if i % 2 == round % 2 && round < 2 {
                continue;
            }
            for (dx, dy) in [(0, 0), (4, 0), (0, 3), (0, 0)] {
                let band = 1 + (i as i32 + round as i32) % 3;
                let (x, y) = (160 + dx, 120 + dy);
                for s in [2, 1] {
                    let src = if s == 1 { small } else { big };
                    let mut a = src.clone();
                    let mut b = src.clone();
                    let ra = eng.encounter(&mut a, s, x, y, band);
                    let rb = unsafe { encounter(b.as_mut_ptr(), s, x, y, band) };
                    t.eq(&format!("{name} encounter r{round} s{s} ({x},{y}) return"), ra, rb);
                    t.eq(&format!("{name} encounter r{round} s{s} matched"), eng.matched(), unsafe { matched() });
                    t.eq(&format!("{name} encounter r{round} s{s} form"), eng.morphology(), unsafe { morphology() });
                    t.bytes(&format!("{name} encounter r{round} s{s} picture"), &a, &b);
                    returns += eng.matched() as u32;
                }
            }
        }
    }
    // sounds
    for cue in 0..4 {
        for level in 0..=110 {
            let mut a = [0i16; sound::SAMPLES];
            let mut b = [0i16; sound::SAMPLES];
            let na = sound::render(&mut a, cue, level);
            let nb = unsafe { ref_sound(b.as_mut_ptr(), cue, level) } as usize;
            t.eq(&format!("sound {cue} {level} length"), na, nb);
            t.bytes(&format!("sound {cue} {level}"), &a, &b);
        }
    }
    println!(
        "{} scenes, {} checks, {} different; {} positions with a presence, {} developments (forms 1..6: {:?}), {} encounters recognised a place",
        scenes.len(),
        t.checks,
        t.failures,
        found_positions,
        developed,
        &forms[1..],
        returns
    );
    if t.failures != 0 {
        std::process::exit(1);
    }
}
