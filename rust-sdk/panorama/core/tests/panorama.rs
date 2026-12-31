//! What the original's tests/test.c and tests/cache.c check, on the same invented scene.
use panorama_core::{
    cache::{Cache, STYLES},
    engrave::{INK, render},
    guide::{REARM_PIXELS, Take, guide_direction, guide_steps, shutter_match},
    raster::{HEAD_DOTS, Raster, figures, millimetres, rows},
    stitch::{CANVAS, Dir, LIMIT, Match, PIX, Panorama, Status, Work, max_advance, min_advance},
};

fn idle() {}

fn world(x: i32, y: i32) -> i32 {
    let mut z = (((x + 8192) / 9) as u32).wrapping_mul(1531);
    z = z.wrapping_add((((y + 8192) / 11) as u32).wrapping_mul(8161));
    z ^= z << 13;
    z ^= z >> 17;
    z ^= z << 5;
    32 + (z % 170) as i32
}

/// Too large for a test's stack.
fn on_the_heap<T: Send + 'static>(make: fn() -> T) -> Box<T> {
    let thread = std::thread::Builder::new().stack_size(32 << 20);
    thread
        .spawn(move || Box::new(make()))
        .unwrap()
        .join()
        .unwrap()
}

struct Sweep {
    pan: Box<Panorama>,
    work: Box<Work>,
    tile: Box<[u8; PIX]>,
}

impl Sweep {
    fn new(dir: Dir) -> Sweep {
        let mut pan = on_the_heap(Panorama::new);
        pan.begin(dir);
        Sweep {
            pan,
            work: on_the_heap(Work::new),
            tile: Box::new([0; PIX]),
        }
    }
    /// The camera `u` along the sweep and `v` across it.
    fn look(&mut self, u: i32, v: i32, gain: i32) -> Match {
        let along = if self.pan.dir.backwards() { -u } else { u };
        let (x0, y0) = if self.pan.dir.vertical() {
            (v, along)
        } else {
            (along, v)
        };
        let mut raw = Box::new([0; PIX]);
        for (i, to) in raw.iter_mut().enumerate() {
            *to = (world(i as i32 % 320 + x0, i as i32 / 320 + y0) + gain) as u8;
        }
        self.pan.orient(&raw, &mut self.tile);
        if self.pan.n == 0 {
            return Match::default();
        }
        self.pan.align(&mut self.work, &self.tile, idle)
    }
    fn append(&mut self, m: Match) -> bool {
        self.pan.append(&mut self.work, &self.tile, m, idle)
    }
    /// Every pixel is the scene's, for shots `d` apart and a row further down each.
    fn exact(&self, d: i32) {
        let p = &self.pan;
        let last = p.n as i32 - 1;
        let start = if p.dir.backwards() { -last * d } else { 0 };
        for u in 0..p.length {
            for v in 0..p.span() {
                let (along, across) = (start + u as i32, v as i32 + last);
                let (x, y) = if p.dir.vertical() {
                    (across, along)
                } else {
                    (along, across)
                };
                assert_eq!(p.sample(u, v), world(x, y), "{:?} {u} {v}", p.dir);
            }
        }
    }
}

#[test]
fn registration() {
    for dir in Dir::ALL {
        let mut s = Sweep::new(dir);
        let (w, least, most) = (s.pan.w, min_advance(s.pan.w), max_advance(s.pan.w));
        let m = s.look(0, 0, 0);
        assert!(s.append(m));
        for (u, v, status) in [
            (most, 20, Status::Lock),
            (most, 28, Status::Lock),
            (most, 36, Status::Level),
            (least - 4, 0, Status::Advance),
            (most + 4, 0, Status::Reverse),
            (w as i32 * 3 / 4, 0, Status::Reverse),
        ] {
            assert_eq!(s.look(u, v, 0).status, status, "{dir:?} {u} {v}");
        }
        assert_ne!(s.look(0, 0, 0).status, Status::Lock);
        let m = s.look(most, 36, 0);
        let up = if dir.vertical() { Dir::Left } else { Dir::Up };
        assert_eq!(guide_direction(&s.pan, m), up);
        assert!(guide_steps(&s.pan, m, up) > 0);
        for step in (least..=most).step_by(4) {
            let m = s.look(step, 0, 0);
            assert_eq!((m.status, m.u), (Status::Lock, step));
            assert!(s.append(m));
            assert_eq!(s.pan.length, w + step as usize);
            s.pan.undo(&mut s.work, idle);
        }
        for u in [least - 1, most + 1] {
            assert!(!s.append(Match {
                u,
                status: Status::Lock,
                ..Match::default()
            }));
        }
        s.tile.fill(120);
        assert_eq!(s.pan.align(&mut s.work, &s.tile, idle), Match::default());
        assert!(!s.append(Match::default()));
    }
}

#[test]
fn twenty_shots_and_back() {
    for dir in Dir::ALL {
        let mut s = Sweep::new(dir);
        let d = max_advance(s.pan.w);
        for i in 0..LIMIT as i32 {
            let m = s.look(i * d, i, 2 * i);
            if i > 0 {
                assert_eq!((m.status, m.u, m.v, m.gain), (Status::Lock, d, 1, -2));
            }
            assert!(s.append(m));
        }
        let m = Match {
            u: d,
            status: Status::Lock,
            ..Match::default()
        };
        assert!(!s.append(m));
        assert!(s.pan.length * s.pan.h <= CANVAS);
        while s.pan.n > 0 {
            s.exact(d);
            s.pan.undo(&mut s.work, idle);
        }
        assert_eq!(s.pan.length, 0);
    }
}

#[test]
fn taking() {
    let lock = Match {
        u: 192,
        v: 1,
        status: Status::Lock,
        ..Match::default()
    };
    assert_eq!(shutter_match(lock), lock);
    assert_eq!(shutter_match(Match::default()).status, Status::Manual);
    let mut take = Take::default();
    take.track(lock);
    assert!(take.held);
    take.reject(lock);
    take.track(Match {
        u: lock.u + REARM_PIXELS - 1,
        ..lock
    });
    assert!(!take.held && take.rejected);
    take.track(Match {
        u: lock.u + REARM_PIXELS,
        ..lock
    });
    assert!(take.held);
}

/// Every style, begun while the camera is live or not: its ink is what the lines have, and no zone
/// of the paper has more than its share.
#[test]
fn masks() {
    let mut s = Sweep::new(Dir::Up);
    let d = max_advance(s.pan.w);
    for i in 0..3 {
        let m = s.look(i * d, i, 0);
        assert!(s.append(m));
    }
    let mut cache = on_the_heap(Cache::new);
    cache.warm(&s.pan, 1);
    for _ in 0..100 {
        cache.step(&s.pan, idle);
    }
    cache.open();
    let raster = Raster::new(&s.pan);
    for (style, &(id, cuts)) in STYLES.iter().enumerate() {
        let Some(cuts) = cuts else { continue };
        while cache.get(style).is_none() {
            cache.prefetch(&s.pan, style, idle);
        }
        let (mask, black) = cache.get(style).unwrap();
        let bands = raster.rows as usize / 64;
        let mut zones = vec![[0; HEAD_DOTS / 64]; bands];
        for row in 0..raster.rows {
            let mut dots = [0; HEAD_DOTS];
            render(&raster, &s.pan, mask, row, &mut dots);
            for (k, _) in dots.iter().enumerate().filter(|(_, d)| **d == INK) {
                zones[(row as usize / 64).min(bands - 1)][k / 64] += 1;
            }
        }
        assert_eq!(zones.iter().flatten().sum::<u32>(), black, "style {id}");
        assert!(black > 0);
        for (band, zone) in zones.iter().enumerate() {
            let tail = if band == bands - 1 {
                raster.rows % 64
            } else {
                0
            };
            assert!(zone.iter().all(|&n| n * 100 <= 64 * (64 + tail) * cuts.cap));
        }
    }
}

#[test]
fn paper() {
    assert_eq!((millimetres(6350, 80), millimetres(8786, 80)), (804, 1108));
    let black = |_: u32, dots: &mut [u8; HEAD_DOTS]| dots.fill(0);
    let light = |_: u32, dots: &mut [u8; HEAD_DOTS]| dots.fill(128);
    assert!(!figures(100, black, idle).ok && figures(100, light, idle).ok);
    // light enough as a whole, too dark at its start
    let start = |row: u32, dots: &mut [u8; HEAD_DOTS]| dots.fill(if row < 500 { 0 } else { 255 });
    assert!(figures(500 + 12, |r, d| start(r + 300, d), idle).ok);
    assert!(!figures(1000, start, idle).ok);
    let mut s = Sweep::new(Dir::Right);
    s.look(0, 0, 0);
    assert!(s.append(Match::default()));
    assert_eq!(rows(&s.pan), 512);
}
