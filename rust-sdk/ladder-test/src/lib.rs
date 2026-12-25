//! Host tests of `../../apx/src/ladder.rs`: a simulated ladder (either wiring, resistors with a tolerance, noise, contacts that bounce) pressed at
//! random. The noise is an assumption: no recording of the camera's ladder exists yet. `cargo test --release -- --nocapture` prints the rates.
#[path = "../../apx/src/ladder.rs"]
pub mod ladder;
#[path = "../../apx/src/together.rs"]
pub mod together;

#[cfg(test)]
mod tests {
    use super::ladder::*;

    struct Rng(u64);
    impl Rng {
        fn next(&mut self) -> u32 {
            self.0 ^= self.0 << 13;
            self.0 ^= self.0 >> 7;
            self.0 ^= self.0 << 17;
            (self.0 >> 20) as u32
        }
        fn below(&mut self, n: u32) -> u32 {
            self.next() % n
        }
        /// -1.0..1.0
        fn unit(&mut self) -> f64 {
            self.next() as f64 / 2f64.powi(31) - 1.0
        }
    }

    const DRIVE: KeySet = KeySet(2 | 4 | 32); // DOWN, BACK, PRINT
    fn own() -> Calibration {
        Calibration::this_camera(Wiring::OwnResistors)
    }

    /// A camera: resistor ratios to the pull-up, off by up to `tolerance` from the ones read.
    struct Camera {
        ratio: [f64; 7],
        wiring: Wiring,
    }
    impl Camera {
        fn new(rng: &mut Rng, wiring: Wiring, tolerance: f64) -> Self {
            Camera { ratio: MEASURED.map(|v| v as f64 / (1023.0 - v as f64) * (1.0 + tolerance * rng.unit())), wiring }
        }
        fn reads(&self, keys: KeySet) -> f64 {
            let on = (0..7).filter(|i| keys.0 >> i & 1 != 0).map(|i| self.ratio[i]);
            let r = match self.wiring {
                Wiring::OwnResistors => 1.0 / on.map(|r| 1.0 / r).sum::<f64>(),
                Wiring::Chain => on.fold(f64::INFINITY, f64::min),
            };
            if r.is_infinite() { 1023.0 } else { 1023.0 * r / (1.0 + r) }
        }
        fn singles(&self) -> [u16; 7] {
            core::array::from_fn(|i| self.reads(KeySet(1 << i)).round() as u16)
        }
    }

    /// Random presses and releases of `keys`, one at a time, each held 60 to 400 ms. Returns (states held, states read wrong when they end,
    /// changes reported that were neither the old nor the new state).
    fn play(rng: &mut Rng, camera: &Camera, d: &mut Decoder, keys: KeySet, most: u32, noise: f64, steps: u32) -> (u32, u32, u32) {
        let (mut now, mut wrong, mut strange) = (KeySet::NONE, 0, 0);
        for _ in 0..steps {
            let old = now;
            loop {
                let k = KeySet(1 << rng.below(7));
                let next = KeySet(now.0 ^ k.0);
                if keys.has(k) && next.count() <= most {
                    now = next;
                    break;
                }
            }
            for i in 0..10 + rng.below(56) {
                // three readings of bouncing contacts, one of them caught between the two values
                let v = match i {
                    0 | 2 => camera.reads(if rng.below(2) == 0 { old } else { now }),
                    1 => camera.reads(old) + (camera.reads(now) - camera.reads(old)) * (rng.unit() + 1.0) / 2.0,
                    _ => camera.reads(now),
                };
                let raw = (v + noise * rng.unit()).round().clamp(0.0, 1023.0) as u16;
                if let Some(s) = d.feed(raw) {
                    strange += (s != now && s != old) as u32;
                }
            }
            wrong += (d.keys() != now) as u32;
        }
        (steps, wrong, strange)
    }

    #[test]
    fn predictions() {
        let c = own();
        // the closed form, and re/keys/ladder.py
        for (set, v) in [(KeySet::BACK.with(KeySet::DOWN), 484.9), (KeySet::PRINT.with(KeySet::DOWN), 720.9), (KeySet::M.with(KeySet::PRINT), 584.3),
            (KeySet::UP.with(KeySet::SHUTTER), 94.4), (KeySet::NONE, 1023.0), (KeySet::CLEAR_FOUR, 357.6)] {
            assert!((c.value16(set) as f64 / 16.0 - v).abs() < 0.15, "{set:?} {}", c.value16(set) as f64 / 16.0);
        }
        for i in 0..7 {
            assert!((c.value16(KeySet(1 << i)) as i32 - MEASURED[i] as i32 * 16).abs() <= 1);
        }
        let c = Calibration::this_camera(Wiring::Chain);
        assert_eq!(c.value16(KeySet::BACK.with(KeySet::DOWN)), 514 * 16);
        assert_eq!(c.with_measured(KeySet::BACK.with(KeySet::DOWN), 500).value16(KeySet::BACK.with(KeySet::DOWN)), 8000);
    }

    #[test]
    fn calibration_file() {
        let up_m = KeySet::UP.with(KeySet::M);
        let single = [2060, 14500, 8300, 11100, 4000, 12500, 96];
        let c = Calibration::new16(single, Wiring::OwnResistors);
        let c = c.with_measured16(up_m, c.value16(up_m) - 10);
        let text = c.to_string();
        for text in [text.clone(), text.to_lowercase().replace('\n', "\r\n"), format!("# a remark\n{text}")] {
            let d = Calibration::parse(&text).unwrap();
            // the file has tenths: each key within a sixteenth, two together within two
            for bits in 0..=KeySet::ALL.0 {
                assert!(d.value16(KeySet(bits)).abs_diff(c.value16(KeySet(bits))) <= 2, "{bits} {text}");
            }
        }
        // a key missing or impossible: nothing is believed; an impossible pair is computed
        assert!(Calibration::parse("").is_none());
        assert!(Calibration::parse(&text.replace("PRINT=", "PRONT=")).is_none());
        assert!(Calibration::parse(&text.replace("UP=128.8\n", "UP=300\n")).is_none());
        let d = Calibration::parse(&format!("{}UP+M=60\n", Calibration::new16(single, Wiring::OwnResistors))).unwrap();
        assert!(d.value16(up_m).abs_diff(c.value16(up_m)) <= 11);
    }

    #[test]
    fn single_keys_with_every_key_asked_for() {
        for i in 0..7 {
            let mut d = Decoder::new(&own(), KeySet::ALL, 1, Rules::DEFAULT);
            for _ in 0..4 {
                d.feed(MEASURED[i]);
            }
            assert_eq!(d.keys(), KeySet(1 << i));
            for _ in 0..4 {
                d.feed(1023);
            }
            assert_eq!(d.keys(), KeySet::NONE);
        }
    }

    #[test]
    fn a_reading_between_two_keys_changes_nothing() {
        let mut d = Decoder::new(&own(), DRIVE, 2, Rules::DEFAULT);
        for v in [916, 916, 916, 720, 486, 485] {
            d.feed(v);
        }
        assert_eq!(d.keys(), KeySet::DOWN);
        assert_eq!(d.feed(486), Some(KeySet::DOWN.with(KeySet::BACK)));
        for _ in 0..5 {
            assert_eq!(d.feed(131), None); // UP, not asked for
        }
        assert!(d.unknown());
        assert_eq!(d.keys(), KeySet::DOWN.with(KeySet::BACK));
    }

    #[test]
    fn driving_keys() {
        let gap = Decoder::new(&own(), DRIVE, 2, Rules::DEFAULT).closest();
        assert!(gap.0 >= 28 * 16, "{gap:?}");
        let mut rng = Rng(11);
        for (tolerance, calibrated, noise) in [(0.0, false, 3.0), (0.01, false, 3.0), (0.05, true, 3.0), (0.05, true, 6.0), (0.05, false, 3.0)] {
            let (mut n, mut wrong, mut strange) = (0, 0, 0);
            for _ in 0..200 {
                let camera = Camera::new(&mut rng, Wiring::OwnResistors, tolerance);
                let cal = if calibrated { Calibration::new(camera.singles(), Wiring::OwnResistors) } else { own() };
                let mut d = Decoder::new(&cal, DRIVE, 2, Rules { spread: 8.max(2 * noise as u16 + 2), ..Rules::DEFAULT });
                let r = play(&mut rng, &camera, &mut d, DRIVE, 2, noise, 300);
                n += r.0;
                wrong += r.1;
                strange += r.2;
            }
            println!("driving keys, resistors +-{}%, calibrated {calibrated}, noise +-{noise}: {wrong} of {n} states wrong, {strange} strange", tolerance * 100.0);
            if tolerance < 0.05 || calibrated {
                assert_eq!((wrong, strange), (0, 0));
            }
        }
    }

    #[test]
    fn up_beside_the_driving_keys() {
        // UP hides what is held with it, but it is itself always seen, and the others come back when it is released
        let mut rng = Rng(3);
        let keys = DRIVE.with(KeySet::UP);
        for _ in 0..200 {
            let camera = Camera::new(&mut rng, Wiring::OwnResistors, 0.05);
            let mut d = Decoder::new(&Calibration::new(camera.singles(), Wiring::OwnResistors), keys, 3, Rules::DEFAULT);
            for _ in 0..200 {
                let set = KeySet(rng.below(128) as u8).common(keys);
                if set.has(KeySet::BACK.with(KeySet::PRINT)) {
                    continue; // both ways at once
                }
                for _ in 0..12 {
                    d.feed((camera.reads(set) + 3.0 * rng.unit()).round().clamp(0.0, 1023.0) as u16);
                }
                assert_eq!(d.keys().has(KeySet::UP), set.has(KeySet::UP));
                if !set.has(KeySet::UP) {
                    assert_eq!(d.keys(), set);
                } else {
                    assert!(d.sure().has(KeySet::UP));
                }
            }
        }
    }

    #[test]
    fn every_choice_of_keys() {
        // printed for re/keys/README.md: how each choice does when calibrated on its own camera
        let mut rng = Rng(5);
        let name = |s: KeySet| ["UP", "DOWN", "BACK", "M", "SHUTTER", "PRINT", "POWER"].iter().enumerate().filter(|(i, _)| s.0 >> i & 1 != 0).map(|(_, n)| *n).collect::<Vec<_>>().join(" ");
        for (keys, most) in [(KeySet::CLEAR_FOUR, 2), (KeySet::CLEAR_FOUR, 3), (DRIVE.with(KeySet::UP), 2), (KeySet(1 | 2 | 4 | 8), 2), (KeySet(63), 2)] {
            let mut row = format!("{:32} up to {most}: closest {:5.1};", name(keys), Decoder::new(&own(), keys, most, Rules::DEFAULT).closest().0 as f64 / 16.0);
            for noise in [1.0, 3.0] {
                let (mut n, mut wrong) = (0, 0);
                for _ in 0..100 {
                    let camera = Camera::new(&mut rng, Wiring::OwnResistors, 0.05);
                    let mut d = Decoder::new(&Calibration::new(camera.singles(), Wiring::OwnResistors), keys, most, Rules::DEFAULT);
                    let r = play(&mut rng, &camera, &mut d, keys, most, noise, 300);
                    n += r.0;
                    wrong += r.1;
                }
                row += &format!(" noise +-{noise}: {:.2}% wrong;", 100.0 * wrong as f64 / n as f64);
            }
            println!("{row}");
        }
    }

    #[test]
    fn chain_remembers_the_hidden_key() {
        let mut d = Decoder::new(&Calibration::this_camera(Wiring::Chain), DRIVE, 2, Rules::DEFAULT);
        let mut feed = |v: u16| {
            for _ in 0..4 {
                d.feed(v);
            }
            (d.keys(), d.sure())
        };
        assert_eq!(feed(916).0, KeySet::DOWN); // accelerate
        assert_eq!(feed(514), (KeySet::DOWN.with(KeySet::BACK), KeySet::BACK)); // steer: DOWN is hidden, assumed still down, not sure
        assert_eq!(feed(916).0, KeySet::DOWN);
        assert_eq!(feed(1023).0, KeySet::NONE);
        assert_eq!(feed(514).0, KeySet::BACK); // from nothing: one key
    }

    #[test]
    fn power_hides_everything() {
        for w in [Wiring::OwnResistors, Wiring::Chain] {
            let mut d = Decoder::new(&Calibration::this_camera(w), KeySet::ALL, 2, Rules::DEFAULT);
            for _ in 0..4 {
                d.feed(6);
            }
            assert_eq!((d.keys(), d.sure()), (KeySet::POWER, KeySet::POWER));
        }
    }

    /// `together`, on the first camera and on others: every state it is said to tell, one key more or less each time. The noise is an
    /// assumption: half of it is taken as the same for a whole burst.
    #[test]
    fn bursts() {
        use super::together::Together;
        let k = |bits: &[KeySet]| bits.iter().fold(KeySet::NONE, |a, &b| a.with(b));
        let (u, d, b, m, s, p) = (KeySet::UP, KeySet::DOWN, KeySet::BACK, KeySet::M, KeySet::SHUTTER, KeySet::PRINT);
        let sets = [KeySet::NONE, u, d, b, m, s, p, KeySet::POWER, k(&[u, b]), k(&[u, m]), k(&[u, s]), k(&[u, s, b]), k(&[u, s, m]), k(&[s, b]), k(&[s, m]),
            k(&[d, b]), k(&[d, m]), k(&[d, p]), k(&[b, m]), k(&[b, p]), k(&[m, p]), k(&[d, s])];
        const FIRST: [f64; 7] = [131.4, 913.8, 513.8, 705.0, 254.3, 787.0, 6.0];
        // the first camera, the one of ../keycal/check.py, and others with each key off by up to 1.5 %
        let mut rng = Rng(11);
        let mut cameras = vec![FIRST, [128.5, 910.0, 508.0, 697.0, 250.0, 781.0, 6.0]];
        cameras.extend((0..6).map(|_| FIRST.map(|v| v * (1.0 + 0.015 * rng.unit()))));
        for single in cameras {
            let reads = |keys: KeySet| 1023.0 / (1.0 + (0..7).filter(|i| keys.0 >> i & 1 != 0).map(|i| 1023.0 / single[i] - 1.0).sum::<f64>());
            let cal = Calibration::new16(single.map(|v| (v * 16.0).round() as u16), Wiring::OwnResistors);
            let mut wrong = [0; 2];
            for (which, cal) in [Calibration::FIRST_CAMERA, cal].iter().enumerate() {
                let mut t = Together::new(cal);
                let mut feed = |rng: &mut Rng, keys| {
                    let slow = rng.unit();
                    t.feed(core::array::from_fn(|_| (reads(keys) + slow + rng.unit()).round().clamp(0.0, 1023.0) as u16))
                };
                (0..5).for_each(|_| _ = feed(&mut rng, u));
                let (mut now, mut n) = (KeySet::NONE, 0);
                while n < 50_000 {
                    let mut next = sets[rng.below(sets.len() as u32) as usize];
                    if (next.0 ^ now.0).count_ones() != 1 {
                        if rng.below(8) != 0 {
                            continue;
                        }
                        next = KeySet::NONE;
                    }
                    now = next;
                    let got = (0..4).map(|_| feed(&mut rng, now)).last().unwrap();
                    n += 1;
                    wrong[which] += (got != now) as u32;
                }
            }
            println!("{single:.1?}: of 50000 states wrong, not calibrated {}, calibrated {}", wrong[0], wrong[1]);
            assert!(wrong[1] < 500, "{single:?}: {wrong:?}");
        }
    }

    /// PRINT beside UP: only with a calibration that has it (the second camera, 2026-12-25), and then neither M nor DOWN is taken for it.
    #[test]
    fn print_beside_up() {
        use super::together::Together;
        let (u, m, p) = (KeySet::UP, KeySet::M, KeySet::PRINT);
        let text = "UP=133\nDOWN=915\nBACK=512\nM=705\nSHUTTER=254\nPRINT=787\nUP+M=126\nUP+BACK=118\n";
        for (text, print, down) in [(text.to_string(), KeySet::NONE, KeySet::NONE), (format!("{text}UP+PRINT=128\n"), p, KeySet::NONE),
            (format!("{text}UP+PRINT=127.8\nUP+DOWN=131\n"), p, KeySet::DOWN)] {
            let mut t = Together::new(&Calibration::parse(&text).unwrap());
            for (v, want) in [(133, u), (128, u.with(print)), (133, u), (126, u.with(m)), (128, u.with(print)), (126, u.with(m)), (133, u), (131, u.with(down)), (133, u), (131, u.with(down)), (128, u.with(print)), (118, u.with(KeySet::BACK))] {
                let got = (0..4).map(|i| t.feed([v, v, v + (i == 2) as u16, v])).last().unwrap();
                // without it, M already found holds on up to 126 + 1.8 counts: 128 is above
                assert_eq!(got, want, "{v} {print:?}");
            }
        }
            // from one to another, the change falling anywhere in a burst, with a reading caught between or not: neither PRINT nor DOWN is ever found on the way
        let cal = Calibration::parse(&format!("{text}UP+PRINT=127.8\nUP+DOWN=131\n")).unwrap();
        let mut phantoms = 0;
        for (from, to) in [(126u16, 133u16), (133, 126), (118, 133), (133, 118), (131, 133), (133, 131), (126, 131), (95, 133), (133, 95), (1023, 133), (133, 1023), (1023, 126), (126, 1023)] {
            for at in 8..12 {
                for between in 0..=10 {
                    let caught = (from as i32 + (to as i32 - from as i32) * between / 10) as u16;
                    let mut t = Together::new(&cal);
                    (0..3).for_each(|_| _ = t.feed([133; 4]));
                    let readings: Vec<u16> = (0..28).map(|i| if i < at { from } else if i == at { caught } else { to }).collect();
                    phantoms += readings.chunks(4).filter(|b| {
                        let found = t.feed((*b).try_into().unwrap());
                        found.has(p) || found.has(KeySet::DOWN) && from != 131 && to != 131
                    }).count();
                }
            }
        }
        assert_eq!(phantoms, 0);
}
}
