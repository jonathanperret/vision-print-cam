//! The converter and the keys' ladder against what was measured on the camera on 2026-12-25 (docs/hardware/soc/adc.md, re/keys/README.md).
use super::*;
use alloc::{borrow::ToOwned, format};
struct Silent;
impl Host for Silent {
    fn log(&mut self, _: u64, _: u32, _: fmt::Arguments) {}
    fn uart_line(&mut self, _: u64, _: &[u8]) {}
    fn audio(&mut self, _: &[i16], _: u32) {}
}
fn emu() -> Emu<Silent> {
    let mut e = Emu::new(Silent);
    e.set_cpu_hz(144_000_000);
    e
}
fn wait_us(e: &mut Emu<Silent>, us: f64) {
    e.cycles += (us * 144.0) as u64;
}
/// Starts a conversion and waits for it; how long it took in us, and the result.
fn convert(e: &mut Emu<Silent>, control: u32) -> (f64, u32) {
    e.spr_write(0x9170, control);
    let from = e.now_ps();
    e.spr_write(0x9170, control | 0x80);
    assert!(e.spr_read(0x9170) & 0x40 != 0, "busy at once");
    while e.spr_read(0x9170) & 0x40 != 0 {}
    ((e.now_ps() - from) as f64 / 1e6, e.spr_read(0x9178))
}

#[test]
fn a_conversion_takes_its_time() {
    let mut e = emu();
    e.set_key_adc(705);
    for divider in [71, 127] {
        e.spr_write(0x9174, divider);
        wait_us(&mut e, 14.0);
        let (us, value) = convert(&mut e, 0x13);
        assert!((us - 11.5).abs() < 0.1 && value == 705, "{us} {value}");
        // at once after another
        let (us, value) = convert(&mut e, 0x13);
        assert!((us - 3.9).abs() < 0.1 && value == 705, "{us} {value}");
        // 61 us later: long again
        wait_us(&mut e, 61.0);
        assert!(convert(&mut e, 0x13).0 > 11.0);
        wait_us(&mut e, 20.0);
    }
    // the result is the old one until the end, and one start gives one conversion
    e.set_key_adc(514);
    wait_us(&mut e, 5.0);
    e.spr_write(0x9170, 0x13);
    e.spr_write(0x9170, 0x93);
    wait_us(&mut e, 5.0);
    assert_eq!(e.spr_read(0x9178), 705);
    wait_us(&mut e, 10.0);
    assert_eq!((e.spr_read(0x9178), e.spr_read(0x9170)), (514, 0x13));
    e.set_key_adc(131);
    wait_us(&mut e, 100.0);
    assert_eq!((e.spr_read(0x9178), e.spr_read(0x9170)), (514, 0x13));
}

#[test]
fn control_register() {
    let mut e = emu();
    e.set_key_adc(705);
    for next in 0..16 {
        assert_eq!(convert(&mut e, 0x1013 | next << 8).1, 705); // the channel of the start, not the next
        assert_eq!(e.spr_read(0x9170), 0x1010 | next << 8 | next);
        convert(&mut e, 0x0013 | next << 8); // without bit 12 it stays
        assert_eq!(e.spr_read(0x9170), 0x0013 | next << 8);
    }
    // 13 to 31 read 0, 5 stays, and neither 5 nor 8 raises a line or starts a second conversion
    e.spr_write(0x9170, 0xffff_ff33);
    assert_eq!(e.spr_read(0x9170), 0x1f33);
    e.spr_write(0x4800, !(1 << 12));
    convert(&mut e, 0x133);
    assert_eq!(e.spr_read(0x480c), 0);
    wait_us(&mut e, 50.0);
    assert_eq!(e.spr_read(0x9170), 0x133);
}

#[test]
fn line_12_is_always_pending() {
    let plain = emu();
    let mut bench = emu();
    let mut options = lab::LabOptions::default();
    options.set("IRQ", "on").unwrap();
    bench.set_lab(options);
    for mut e in [plain, bench] {
        for converter in [0, 0x13] {
            e.spr_write(0x9170, converter);
            let pending: Vec<u32> = (0..32).filter(|&n| { e.spr_write(0x4800, 1 << n); n != 0 && e.spr_read(0x480c) & 0x1f == n }).collect();
            assert_eq!(pending, [12]);
        }
        e.spr_write(0x4800, 1 << 12);
        e.spr_write(0x4804, 1 << 12);
        assert_eq!(e.spr_read(0x480c), 12 << 16);
        e.spr_write(0x4800, 0);
        assert_eq!(e.spr_read(0x480c), 0);
    }
}

/// What a conversion gives when the input changes from `a` to `b` before each of its bits in turn.
fn caught(a: u32, b: u32) -> Vec<u32> {
    (1..=10).map(|bit| {
        let mut e = emu();
        e.set_key_adc(a);
        wait_us(&mut e, 5.0);
        let change = e.now_ps() + 1_000_000 * bit + 1_000_000;
        e.set_key_wave(&[(e.now_ps(), a), (change, b)]);
        convert(&mut e, 0x13).1
    }).collect()
}
/// The readings between two values recorded on the camera: all but the two bounces and one other are a conversion caught by the change.
#[test]
fn readings_during_a_change() {
    let (mut found, mut others) = (0, vec![]);
    for line in include_str!("../../../re/keys/settling.csv").lines().filter(|l| !l.starts_with('#')) {
        let v: Vec<i32> = line.split(',').skip(1).map(|v| v.parse().unwrap()).collect();
        let (a, b) = (v[0], v[39]);
        let odd: Vec<i32> = v.iter().copied().filter(|x| (x - a).abs() > 4 && (x - b).abs() > 4).collect();
        for x in odd {
            // the values before and after move by a count
            let near = (-1..=1).any(|d| (-1..=1).any(|g| caught((a + d).min(1023) as u32, (b + g).min(1023) as u32).contains(&(x as u32))));
            if near { found += 1 } else { others.push(line.split(',').next().unwrap().to_owned() + &format!(" {a} {x} {b}")) }
        }
    }
    assert!(found >= 12 && others.len() <= 2, "{found}, not explained: {others:?}");
}

/// A press through [`Keys::drive`], looked at every 20 us: 0.3 ms later it is settled, and with a bounce the key opened once on the way.
#[test]
fn contacts() {
    for (bounce, held, opened) in [(Bounce::Always, true, true), (Bounce::Always, false, true), (Bounce::Never, true, false)] {
        let mut e = emu();
        let mut keys = Keys { bounce, ..Default::default() };
        keys.set_camera("second");
        if !held {
            keys.script.push((0.0103, 0.0305, key_index("M").unwrap()));
        }
        let mut open_at = vec![];
        let (mut closed, mut released) = (None, None);
        for slice in 0..40 {
            if held && slice == 10 { keys.press(key_index("M").unwrap()) }
            if held && slice == 30 { keys.release(key_index("M").unwrap()) }
            keys.drive(&mut e);
            for _ in 0..50 {
                let (t, value) = (e.now(), convert(&mut e, 0x13).1);
                match (closed, value) {
                    (None, 705) => closed = Some(t),
                    (Some(from), 1023) if t - from < 1e-3 => open_at.push(t - from),
                    (Some(_), 1023) if released.is_none() => released = Some(t),
                    _ => {}
                }
                let next = ((e.now_ps() / 20_000_000) + 1) * 20_000_000;
                e.cycles += (next - e.now_ps()) / e.period_ps as u64 + 1;
            }
        }
        assert_eq!(!open_at.is_empty(), opened, "{open_at:?}");
        assert!(open_at.iter().all(|t| (150e-6..300e-6).contains(t)), "{open_at:?}");
        assert!(closed.is_some() && released.is_some());
        if !held {
            assert!((closed.unwrap() - 0.0103).abs() < 50e-6 && (released.unwrap() - 0.0305).abs() < 50e-6, "at its own time: {closed:?} {released:?}");
        }
    }
    let keys = Keys::default();
    let bouncing = (0..27_000).filter(|n| { let t = *n as f64 * 0.0137; !keys.closed(t, t + 230e-6) }).count();
    assert!((800..1200).contains(&bouncing), "1 in 27: {bouncing}");
}

/// The second camera's pairs, as the calibration measured them.
#[test]
fn second_camera() {
    for (names, value) in [(&["UP", "M"][..], 126.0), (&["UP", "BACK"], 117.9), (&["UP", "PRINT"], 127.8), (&["UP", "DOWN"], 130.9), (&["UP", "SHUTTER"], 95.0), (&["PRINT"], 787.1)] {
        let mut keys = Keys::default();
        assert!(keys.set_camera("second") && !keys.set_camera("third"));
        names.iter().for_each(|n| keys.press(key_index(n).unwrap()));
        let read = keys.adc_at(1.0) as f64;
        assert!((read - value).abs() <= 1.0, "{names:?}: {read}, measured {value}");
    }
}
