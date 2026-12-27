//! Host tests of `../../apx/src/ladder.rs`, `decoder.rs` and `calibrator.rs`: simulated cameras, noise, contacts that bounce. The noise is an
//! assumption. `cargo test --release -- --nocapture` prints the rates.
#[path = "../../apx/src/ladder.rs"]
pub mod ladder;
#[path = "../../apx/src/decoder.rs"]
pub mod decoder;

#[path = "../../apx/src/calibrator.rs"]
pub mod calibrator;

#[cfg(test)]
mod tests {
    use super::calibrator::{Calibrator, PAIRS, Pair, SINGLE, STEPS, Step};
    use super::ladder::*;
    use super::decoder::{BURST, Decoder};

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

    fn own() -> Calibration {
        Calibration::this_camera(Wiring::OwnResistors)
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

    /// `v` for `n` readings, in bursts; what is found after each.
    fn hold(t: &mut Decoder, n: usize, mut v: impl FnMut() -> u16) -> Vec<KeySet> {
        (0..n / BURST).map(|_| t.feed(core::array::from_fn(|_| v()))).collect()
    }

    #[test]
    fn single_keys() {
        for i in 0..7 {
            let mut t = Decoder::new(&own());
            assert_eq!(hold(&mut t, 8, || MEASURED[i])[1], KeySet(1 << i));
            assert_eq!(hold(&mut t, 8, || 1023)[1], KeySet::NONE);
        }
    }

    /// Going and steering, on the ranges measured on the first camera (re/keys/README.md) in any order, and on cameras with other resistors.
    #[test]
    fn steering_beside_up() {
        let u = KeySet::UP;
        let mut rng = Rng(7);
        for shift in [0i16, -6, -3, 4] {
            let at = |v: u16| v.wrapping_add_signed(shift);
            let at16 = |v: u16| v.wrapping_add_signed(shift * 16);
            let cal = Calibration::new16([at16(2102), 14621, 8221, 11280, 4069, 12592, 96], Wiring::OwnResistors)
                .with_measured16(u.with(KeySet::M), at16(1987)).with_measured16(u.with(KeySet::BACK), at16(1861));
            // SHUTTER is not moved: with UP it reads what is computed
            let both = (cal.value16(u.with(KeySet::SHUTTER)) + 8) / 16;
            // UP with DOWN, and an UP that reads low, never steer
            for (lo, hi, want) in [(130, 133, u), (127, 130, u), (127, 129, u), (115, 118, u.with(KeySet::BACK)), (123, 126, u.with(KeySet::M)), (both.wrapping_add_signed(-shift) - 1, both.wrapping_add_signed(-shift) + 1, u.with(KeySet::SHUTTER))] {
                let mut t = Decoder::new(&cal);
                hold(&mut t, 12, || at(131));
                let got = hold(&mut t, 4000, || at(lo + rng.below((hi - lo + 1) as u32) as u16));
                assert!(got.iter().all(|&k| k == want || k == u), "{shift} {lo}");
                let right = got.iter().filter(|&&k| k == want).count();
                assert!(right >= 950, "{shift} {lo}: {right} of 1000");
            }
        }
    }

    /// `together`, on the first camera and on others: every state it is said to tell, one key more or less each time. The noise is an
    /// assumption: half of it is taken as the same for a whole burst.
    #[test]
    fn bursts() {
        let k = |bits: &[KeySet]| bits.iter().fold(KeySet::NONE, |a, &b| a.with(b));
        let (u, d, b, m, s, p) = (KeySet::UP, KeySet::DOWN, KeySet::BACK, KeySet::M, KeySet::SHUTTER, KeySet::PRINT);
        let sets = [KeySet::NONE, u, d, b, m, s, p, KeySet::POWER, k(&[u, b]), k(&[u, m]), k(&[u, s]), k(&[u, s, b]), k(&[u, s, m]), k(&[s, b]), k(&[s, m]),
            k(&[d, b]), k(&[d, m]), k(&[d, p]), k(&[b, m]), k(&[b, p]), k(&[m, p]), k(&[d, s]), k(&[s, p]),
            k(&[s, b, m]), k(&[s, b, p]), k(&[s, b, d]), k(&[s, m, p]), k(&[s, m, d]), k(&[s, p, d]), k(&[b, m, p]), k(&[b, m, d]), k(&[b, p, d]), k(&[m, p, d])];
        const FIRST: [f64; 7] = [131.4, 913.8, 513.8, 705.0, 254.3, 787.0, 6.0];
        // the first camera, one of ../camera-app/tests/keys.py, and others with each key off by up to 1.5 %
        let mut rng = Rng(11);
        let mut cameras = vec![FIRST, [128.5, 910.0, 508.0, 697.0, 250.0, 781.0, 6.0]];
        cameras.extend((0..6).map(|_| FIRST.map(|v| v * (1.0 + 0.015 * rng.unit()))));
        for single in cameras {
            let reads = |keys: KeySet| 1023.0 / (1.0 + (0..7).filter(|i| keys.0 >> i & 1 != 0).map(|i| 1023.0 / single[i] - 1.0).sum::<f64>());
            let cal = Calibration::new16(single.map(|v| (v * 16.0).round() as u16), Wiring::OwnResistors);
            let mut wrong = [0; 2];
            let mut which_wrong = std::collections::BTreeMap::new();
            for (which, cal) in [Calibration::FIRST_CAMERA, cal].iter().enumerate() {
                let mut t = Decoder::new(cal);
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
                    if which == 1 && got != now {
                        *which_wrong.entry((now.0, got.0)).or_insert(0) += 1;
                    }
                }
            }
            println!("{single:.1?}: of 50000 states wrong, not calibrated {}, calibrated {}", wrong[0], wrong[1]);
            println!("  calibrated, (held, found): times {which_wrong:?}");
            assert!(wrong[1] < 500, "{single:?}: {wrong:?}");
        }
    }

    /// Presses and releases recorded on the second camera at full speed (`re/keys/settling.csv`): bursts half a millisecond apart, begun anywhere, find
    /// the keys before, then the keys after, and nothing on the way.
    #[test]
    fn recorded_contacts() {
        let text = "UP=133\nDOWN=915\nBACK=512\nM=705\nSHUTTER=254\nPRINT=787.1\nUP+M=126\nUP+BACK=117.9\nUP+PRINT=127.8\nUP+DOWN=130.9\n";
        let cal = Calibration::parse(text).unwrap();
        let (mut n, mut slowest) = (0, 0);
        for line in include_str!("../../../re/keys/settling.csv").lines().filter(|l| !l.starts_with('#')) {
            let readings: Vec<u16> = line.split(',').skip(1).map(|v| v.parse().unwrap()).collect();
            for apart in [4, 5, 8, 11] {
                for phase in 0..apart {
                    let mut t = Decoder::new(&cal);
                    (0..4).for_each(|_| _ = t.feed([133; BURST])); // UP has been read alone
                    let at = |i: usize| readings[i.min(readings.len() - 1)];
                    let find = |t: &mut Decoder, v: u16| (0..8).map(|_| t.feed([v; BURST])).last().unwrap();
                    let after = find(&mut Decoder::new(&cal), at(99));
                    let before = find(&mut t, at(0));
                    let after = if after.has(KeySet::UP) { find(&mut { let mut t = Decoder::new(&cal); find(&mut t, 133); t }, at(99)) } else { after };
                    let mut bursts = 0;
                    for start in (phase..readings.len() + 40).step_by(apart) {
                        let got = t.feed(core::array::from_fn(|i| at(start + i)));
                        assert!(got == before || got == after, "{line} {apart} {phase}: {got:?}");
                        bursts += (got != after && start + BURST > 8) as usize;
                    }
                    assert_eq!(t.keys(), after, "{line}");
                    slowest = slowest.max(bursts);
                    n += 1;
                }
            }
        }
        println!("{n} runs; at most {slowest} bursts after a change before it is found");
        assert!(n > 2000 && slowest <= 4);
    }

    /// With the emulator's noise (`--key-noise`), the same for a whole burst, and the second camera's: a second key held beside UP comes once and goes once, soon.
    #[test]
    fn noise_shared_by_a_burst() {
        let k = |bits: &[KeySet]| bits.iter().fold(KeySet::UP, |a, &b| a.with(b));
        let (d, b, m, s, p) = (KeySet::DOWN, KeySet::BACK, KeySet::M, KeySet::SHUTTER, KeySet::PRINT);
        let mut rng = Rng(23);
        for (camera, single, print_too) in [("first", [131.4, 913.8, 513.8, 705.0, 254.3, 787.0, 6.0], false), ("second", [133.0, 915.0, 512.0, 705.0, 254.0, 787.0, 6.0], true)] {
            let reads = |keys: KeySet| 1023.0 / (1.0 + (0..7).filter(|i| keys.0 >> i & 1 != 0).map(|i| 1023.0 / single[i] - 1.0f64).sum::<f64>());
            let mut cal = Calibration::new16(single.map(|v| (v * 16.0).round() as u16), Wiring::OwnResistors);
            if print_too {
                cal = cal.with_measured16(k(&[p]), (reads(k(&[p])) * 16.0) as u16).with_measured16(k(&[d]), (reads(k(&[d])) * 16.0) as u16);
            }
            for noise in 0..if print_too { 2 } else { 3 } {
                for (from, to) in [(k(&[]), k(&[m])), (k(&[]), k(&[b])), (k(&[]), k(&[s])), (k(&[s]), k(&[s, m])), (k(&[s]), k(&[s, b])), (k(&[]), k(&[p])), (k(&[]), k(&[d]))] {
                    let (mut spurious, mut on, mut off) = (0, 0, 0);
                    const TIMES: usize = 1000;
                    for _ in 0..TIMES {
                        let mut t = Decoder::new(&cal);
                        let mut feed = |t: &mut Decoder, keys| {
                            let mut v = || (reads(keys).round() as i32 + rng.below(2 * noise as u32 + 1) as i32 - noise) as u16;
                            let first = v();
                            // on the second camera single readings wander, 127 to 129 (2026-12-25); with more, the calibration does not keep PRINT and DOWN
                            t.feed(core::array::from_fn(|_| if print_too { v() } else { first }))
                        };
                        (0..30).for_each(|_| _ = feed(&mut t, k(&[])));
                        (0..30).for_each(|_| _ = feed(&mut t, from));
                        // one second held, one second after
                        let held: Vec<_> = (0..100).map(|_| feed(&mut t, to)).collect();
                        let after: Vec<_> = (0..100).map(|_| feed(&mut t, from)).collect();
                        on += held.iter().position(|&x| x == to).unwrap_or(100) + 1;
                        off += after.iter().position(|&x| x == from).unwrap_or(100) + 1;
                        let all: Vec<_> = held.into_iter().chain(after).collect();
                        spurious += (1..all.len()).filter(|&i| all[i] != all[i - 1]).count().saturating_sub(2);
                    }
                    let (on, off) = (on as f64 / TIMES as f64, off as f64 / TIMES as f64);
                    println!("{camera} camera, noise {noise}, UP{} and then {:?}: found after {on:.1} bursts, gone after {off:.1}; spurious changes a second {:.3}", if from.has(s) { ", SHUTTER" } else { "" }, to.without(from),
                        spurious as f64 / TIMES as f64 / 2.0);
                    let told = print_too || !(to.has(p) || to.has(d));
                    assert!(spurious < TIMES / 5 && (!told || on < 4.0 && off < 4.0), "{camera} {noise} {from:?} {to:?}");
                }
            }
        }
    }

    /// UP and two more, on the second camera: one key more or less each time, found soon, and nothing else on the way.
    #[test]
    fn two_beside_up() {
        let (u, d, b, m, p) = (KeySet::UP, KeySet::DOWN, KeySet::BACK, KeySet::M, KeySet::PRINT);
        let text = "UP=133\nDOWN=915\nBACK=512\nM=705\nSHUTTER=254\nPRINT=787.1\nUP+M=126\nUP+BACK=117.9\nUP+PRINT=127.8\nUP+DOWN=130.9\n";
        let cal = Calibration::parse(text).unwrap();
        let mut rng = Rng(31);
        for (x, y) in [(m, p), (m, d), (b, m), (b, p), (b, d)] {
            for (x, y) in [(x, y), (y, x)] {
                let (one, two) = (u.with(x), u.with(x).with(y));
                // how far the camera may be from what is computed for the three keys, in tenths of a count
                for off in [-4i32, 0, 4] {
                    let (mut slowest, mut wrong) = (0, 0);
                    for _ in 0..1000 {
                        let mut t = Decoder::new(&cal);
                        for (i, keys) in [u, one, two, one, u].into_iter().enumerate() {
                            let v = cal.value16(keys) as f64 / 16.0 + if keys == two { off as f64 / 10.0 } else { 0.0 };
                            let was = t.keys();
                            let got: Vec<_> = (0..40).map(|_| t.feed(core::array::from_fn(|_| (v + 0.8 * rng.unit()).round() as u16))).collect();
                            let at = got.iter().position(|&k| k == keys).unwrap_or(40);
                            slowest = slowest.max(at);
                            wrong += (got[..at].iter().any(|&k| k != was) || got[at..].iter().any(|&k| k != keys)) as u32;
                            assert!(i == 0 || at < 40, "{keys:?} never found, {off}");
                        }
                    }
                    println!("UP, {x:?}, then {y:?}, {off} tenths off ({:.1}): found after {slowest} bursts at most; {wrong} of 5000 changes not clean", cal.value16(two) as f64 / 16.0);
                    assert!(wrong < 50, "{two:?} {off}: {wrong}");
                }
            }
        }
        // without PRINT and DOWN beside UP in the calibration they are not looked for
        let mut t = Decoder::new(&Calibration::parse(&text.replace("UP+DOWN=130.9\n", "")).unwrap());
        hold(&mut t, 12, || 133);
        assert_eq!(hold(&mut t, 24, || 112)[5], u.with(b));
    }

    /// PRINT beside UP: only with a calibration that has it (the second camera, 2026-12-25), and then neither M nor DOWN is taken for it.
    #[test]
    fn print_beside_up() {
        let (u, m, p) = (KeySet::UP, KeySet::M, KeySet::PRINT);
        let text = "UP=133\nDOWN=915\nBACK=512\nM=705\nSHUTTER=254\nPRINT=787\nUP+M=126\nUP+BACK=118\n";
        for (text, print, down) in [(text.to_string(), KeySet::NONE, KeySet::NONE), (format!("{text}UP+PRINT=128\n"), p, KeySet::NONE),
            (format!("{text}UP+PRINT=127.8\nUP+DOWN=131\n"), p, KeySet::DOWN)] {
            let mut t = Decoder::new(&Calibration::parse(&text).unwrap());
            for (v, want) in [(133, u), (128, u.with(print)), (133, u), (126, u.with(m)), (128, u.with(print)), (126, u.with(m)), (133, u), (131, u.with(down)), (133, u), (131, u.with(down)), (128, u.with(print)), (118, u.with(KeySet::BACK))] {
                let got = (0..6).map(|i| t.feed([v, v, v + (i == 2) as u16, v])).last().unwrap();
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
                    let mut t = Decoder::new(&cal);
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

    /// What a camera reads with these keys down; `single` in the order of [`KeySet`]'s bits, UP first.
    fn reads(single: [f64; 6], keys: KeySet) -> f64 {
        1023.0 / (1.0 + (0..6).filter(|i| keys.0 >> i & 1 == 1).map(|i| 1023.0 / single[i] - 1.0).sum::<f64>())
    }
    // UP, DOWN, BACK, M, SHUTTER, PRINT
    const SECOND: [f64; 6] = [133.0, 915.0, 512.0, 705.0, 254.0, 787.1];
    /// M beside UP is not found on it without a calibration.
    const OTHER: [f64; 6] = [128.5, 910.0, 508.0, 697.0, 250.0, 781.0];

    /// Someone goes through a calibration: a reading every 6 ms, off by up to `noise`; each step held until it ends, the keys up for 0.4 s after it.
    /// Another key is held first. For the pair `missed`, UP alone is held.
    fn calibrated(single: [f64; 6], noise: i32, missed: Option<KeySet>) -> Calibrator {
        let (mut c, mut rng, mut ms) = (Calibrator::new(), Rng(0x9E37_79B9_7F4A_7C15), 0);
        let mut feed = |c: &mut Calibrator, keys: KeySet| {
            ms += 6;
            let off = if noise == 0 { 0 } else { rng.below(2 * noise as u32 + 1) as i32 - noise };
            c.feed((reads(single, keys).round() as i32 + off).clamp(0, 1023) as u16, ms)
        };
        for _ in 0..70 {
            assert!(feed(&mut c, KeySet::NONE).is_none() && !c.odd());
        }
        for _ in 0..80 {
            assert!(feed(&mut c, KeySet::M).is_none());
        }
        assert!(c.odd() && c.done() == 0, "M where UP is asked for");
        for i in 0..STEPS {
            assert_eq!(c.step(), i);
            let keys = if i < SINGLE.len() { SINGLE[i] } else { KeySet::UP.with(PAIRS[i - SINGLE.len()]) };
            assert_eq!(c.keys(), keys);
            let miss = missed.is_some_and(|k| keys == KeySet::UP.with(k));
            let held = if miss { KeySet::UP } else { keys };
            let (step, n) = (1..).find_map(|n| { assert!(n < 6000, "{keys:?} never ends"); feed(&mut c, held).map(|s| (s, n)) }).unwrap();
            match step {
                Step::Measured { mean, .. } => {
                    assert!(!miss && (200..260).contains(&n), "{keys:?} after {n} readings");
                    assert!((mean as f64 / 16.0 - reads(single, keys).round()).abs() < 0.3, "{keys:?}: {mean}/16");
                }
                Step::NotFound { .. } => assert!(miss && (5000..5100).contains(&n), "{keys:?} not found after {n} readings"),
            }
            for _ in 0..70 {
                assert!(feed(&mut c, KeySet::NONE).is_none());
            }
        }
        assert!(c.finished());
        c
    }

    /// Which pairs are kept: those a camera tells apart; and what the file then says makes the decoder find them.
    #[test]
    fn calibrations() {
        let (u, m, b, p, d) = (KeySet::UP, KeySet::M, KeySet::BACK, KeySet::PRINT, KeySet::DOWN);
        use Pair::*;
        for (name, single, noise, missed, pairs) in [
            ("second", SECOND, 0, None, [Measured; 4]),
            ("other", OTHER, 2, None, [Measured, Measured, Unclear, Unclear]),
            // nothing to compare PRINT and DOWN with
            ("M missed", SECOND, 0, Some(m), [Computed, Measured, Computed, Computed]),
            ("DOWN missed", SECOND, 0, Some(d), [Measured, Measured, Measured, Computed]),
        ] {
            let c = calibrated(single, noise, missed);
            assert_eq!(c.pairs(), pairs, "{name}");
            let text = c.calibration().to_string();
            for (pair, kept) in PAIRS.into_iter().zip(["UP+M=", "UP+BACK=", "UP+PRINT=", "UP+DOWN="]).zip(pairs).map(|((p, n), k)| ((p, n), k == Measured)) {
                assert_eq!(text.contains(pair.1), kept, "{name}: {text}");
            }
            let cal = Calibration::parse(&text).unwrap();
            for (keys, found) in [(u, true), (u.with(m), true), (u.with(b), true), (u.with(p), pairs[2] == Measured), (u.with(d), pairs[3] == Measured)] {
                let mut t = Decoder::new(&cal);
                let v = |k| reads(single, k).round() as u16;
                hold(&mut t, 12, || v(u));
                let got = *hold(&mut t, 24, || v(keys)).last().unwrap();
                assert_eq!(got == keys, found, "{name}: {keys:?} read as {got:?}");
            }
        }
    }
}
