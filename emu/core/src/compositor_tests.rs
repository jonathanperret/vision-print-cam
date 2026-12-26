//! The compositor and the run-length encoder against what was measured or seen on the camera on 2026-12-26 (docs/hardware/soc/display.md, copy.md).
use super::*;
struct Silent;
impl Host for Silent {
    fn log(&mut self, _: u64, _: u32, _: fmt::Arguments) {}
    fn uart_line(&mut self, _: u64, _: &[u8]) {}
    fn audio(&mut self, _: &[i16], _: u32) {}
}
const LUMA: u32 = 0x0210_0000;
const CHROMA: u32 = 0x0214_0000;
const OVERLAY: u32 = 0x0218_0000;
const PITCH: u32 = 448;
fn dims(w: u32, h: u32) -> u32 {
    (h - 1) << 16 | (w - 1)
}
/// A grey picture of 320 x 240 whose brightness tells the place, and the colours' plane at rest.
fn emu() -> Emu<Silent> {
    let mut e = Emu::new(Silent);
    e.set_cpu_hz(144_000_000);
    let luma = e.mem_mut(LUMA, PITCH * 240).unwrap();
    for y in 0..240 {
        for x in 0..320 {
            luma[y * PITCH as usize + x] = grey(x as u32, y as u32);
        }
    }
    e.mem_mut(CHROMA, PITCH * 120).unwrap().fill(128);
    for i in 0..512 {
        let word = 31 << 16 | (i & 255) | (i >> 8) << 15; // the second palette: bit 15 as well
        e.mem_mut(0x50000 + 4 * i, 4).unwrap().copy_from_slice(&word.to_le_bytes());
    }
    for (r, v) in [(0xa800, 0x11), (0xa85c, 0x0210_0008), (0x887c, 10 << 2), (0xc81c, 0x707), (0xc82c, PITCH / 4), (0xc834, PITCH / 4)] {
        e.spr_write(r, v);
    }
    e
}
fn grey(x: u32, y: u32) -> u8 {
    ((x * 7 + y * 13) % 32 * 8) as u8
}
fn rgb(x: u32, y: u32) -> u16 {
    let v = grey(x, y) as u16;
    (v >> 3) << 11 | (v >> 2) << 5 | v >> 3
}
/// Sends; what came out, or none after the compositor's error. The panel is not looked at: the pixels are made again from its memory by `sent`.
fn send(e: &mut Emu<Silent>, registers: &[(u32, u32)], out: (u32, u32)) -> Option<Vec<u16>> {
    for &(r, v) in registers {
        e.spr_write(r, v);
    }
    // the panel in its own order, a window of the size sent
    let (w, h) = out;
    for (data, byte) in [(false, 0x36), (true, 0), (false, 0x2a), (true, 0), (true, 0), (true, (w - 1) >> 8), (true, (w - 1) & 255), (false, 0x2b), (true, 0), (true, 0), (true, (h - 1) >> 8), (true, (h - 1) & 255), (false, 0x2c)] {
        e.panel_byte(byte, data);
    }
    e.spr_write(0x8010, 4);
    for (r, v) in [(0xc810, dims(w, h)), (0xa854, 2 * w * h - 1), (0xa804, 0x0080_9f00), (0xc80c, 0), (0xc800, 3), (0xa800, 0x13), (0xa800, 0x11)] {
        e.spr_write(r, v);
    }
    e.cycles += 144_000 * 13;
    let (events, state) = (e.spr_read(0xa804), e.spr_read(0xc80c));
    if events & 0x80 != 0 {
        assert_eq!(state & 1, 0, "never done after an error");
        return None;
    }
    assert!(events & 8 != 0 && state & 1 != 0, "done: {events:x} {state:x}");
    Some((0..h).flat_map(|y| (0..w).map(move |x| (x, y))).map(|(x, y)| e.panel_at(x as usize, y as usize)).collect())
}
fn picture(order: u32, luma: u32, chroma: u32, memory: (u32, u32), shown: (u32, u32)) -> Vec<(u32, u32)> {
    vec![
        (0xc818, 0x52081 | order << 8), (0xc820, dims(memory.0, memory.1)), (0xc824, 0), (0xc828, LUMA + luma), (0xc830, CHROMA + chroma),
        (0xc920, 0x10000), (0xc924, 0x10000), (0xc928, dims(shown.0, shown.1)), (0xc92c, dims(shown.0, shown.1)),
    ]
}

#[test]
fn the_orders() {
    let mut e = emu();
    let (w, h) = (64, 48);
    let (last, bottom, half) = (w - 1, (h - 1) * PITCH, (h / 2 - 1) * PITCH);
    type Place = fn(u32, u32) -> (u32, u32); // where in memory the pixel shown at x, y is
    let cases: [(u32, u32, u32, Place); 7] = [
        (0, 0, 0, |x, y| (x, y)),
        (1, bottom, half, |x, y| (x, 47 - y)),
        (2, last, last, |x, y| (63 - x, y)),
        (3, last + bottom, last + half, |x, y| (63 - x, 47 - y)),
        (4, last, last, |x, y| (63 - y, x)),
        (5, bottom, half, |x, y| (y, 47 - x)),
        (7, last + bottom, last + half, |x, y| (63 - y, 47 - x)),
    ];
    for (order, luma, chroma, place) in cases {
        let out = if order < 4 { (w, h) } else { (h, w) };
        let got = send(&mut e, &picture(order, luma, chroma, (w, h), out), out).unwrap();
        for (i, &p) in got.iter().enumerate() {
            let (x, y) = place(i as u32 % out.0, i as u32 / out.0);
            assert_eq!(p, rgb(x, y), "order {order}, pixel {i}");
        }
    }
}

#[test]
fn a_whole_landscape_picture_in_the_panels_order() {
    let mut e = emu();
    let got = send(&mut e, &picture(4, 319, 319, (320, 240), (240, 320)), (240, 320)).unwrap();
    assert!(got.iter().enumerate().all(|(i, &p)| p == rgb(319 - i as u32 / 240, i as u32 % 240)));
}

#[test]
fn colours_follow_the_order_and_c81c() {
    let mut e = emu();
    e.mem_mut(LUMA, PITCH * 240).unwrap().fill(100);
    e.mem_mut(CHROMA + 62, 2).unwrap().copy_from_slice(&[228, 128]); // the last pair of the first line: red
    let settings = picture(4, 63, 63, (64, 48), (48, 64));
    let got = send(&mut e, &settings, (48, 64)).unwrap();
    let plain = got[2];
    for (i, &p) in got.iter().enumerate() {
        assert_eq!(p != plain, i % 48 < 2 && i / 48 < 2, "pixel {i}");
    }
    e.spr_write(0xc81c, 0);
    assert!(send(&mut e, &settings, (48, 64)).unwrap().iter().all(|&p| p == plain));
}

#[test]
fn nothing_is_scaled() {
    let mut e = emu();
    let sizes = |memory, before: (u32, u32), after: (u32, u32)| {
        let mut s = picture(0, 0, 0, memory, after);
        s.push((0xc928, dims(before.0, before.1)));
        s
    };
    // to twice its size with the small one in c820: the error; with the large one: the memory around it
    assert!(send(&mut e, &sizes((32, 24), (32, 24), (64, 48)), (64, 48)).is_none());
    let got = send(&mut e, &sizes((64, 48), (32, 24), (64, 48)), (64, 48)).unwrap();
    assert!(got.iter().enumerate().all(|(i, &p)| p == rgb(i as u32 % 64, i as u32 / 64)));
    // to a half: a corner; to a third: the error, which writing bit 15 of a804 clears
    let got = send(&mut e, &sizes((32, 24), (64, 48), (32, 24)), (32, 24)).unwrap();
    assert_eq!(got[33], rgb(1, 1));
    assert!(send(&mut e, &sizes((32, 24), (96, 72), (32, 24)), (32, 24)).is_none());
    assert_eq!(e.spr_read(0xc80c), 0x200);
    e.spr_write(0xa804, 0x0080_8000);
    assert_eq!(e.spr_read(0xa804) & 0x80, 0);
}

fn overlay(layer: u32, size: (u32, u32), place: (i32, i32), length: u32) -> Vec<(u32, u32)> {
    let base = 0xc83c + 0x10 * layer;
    vec![
        (0xc818, 0x52080 | 2 << layer), (0xc85c, 0), (base, dims(size.0, size.1)), (base + 4, (place.1 as u32) << 16 | place.0 as u32 & 0xffff),
        (base + 8, OVERLAY), (base + 12, length - 1),
    ]
}

#[test]
fn an_overlay_alone_and_its_palettes() {
    let mut e = emu();
    for (i, b) in e.mem_mut(OVERLAY, 16 * 8).unwrap().iter_mut().enumerate() {
        *b = i as u8;
    }
    for layer in 0..2 {
        let got = send(&mut e, &overlay(layer, (16, 8), (4, 2), 128), (32, 16)).unwrap();
        for (i, &p) in got.iter().enumerate() {
            let (x, y) = (i % 32, i / 32);
            let inside = (4..20).contains(&x) && (2..10).contains(&y);
            let want = if inside { ((y - 2) * 16 + x - 4) as u16 | (layer as u16) << 15 } else { 0 };
            assert_eq!(p, want, "layer {layer}, {x},{y}");
        }
    }
    // a negative place, and the option that hides
    assert!(send(&mut e, &overlay(0, (16, 8), (-8, -4), 128), (32, 16)).unwrap().iter().all(|&p| p == 0));
    let mut hidden = overlay(0, (16, 8), (4, 2), 128);
    hidden.push((0xc85c, 0x20));
    assert!(send(&mut e, &hidden, (32, 16)).unwrap().iter().all(|&p| p == 0));
    // wider than what goes out: each line goes on where the one before stopped
    let got = send(&mut e, &overlay(0, (16, 8), (0, 0), 128), (12, 8)).unwrap();
    assert!(got.iter().enumerate().all(|(i, &p)| p == i as u16));
}

#[test]
fn an_overlay_does_not_follow_the_order() {
    let mut e = emu();
    for (i, b) in e.mem_mut(OVERLAY, 128).unwrap().iter_mut().enumerate() {
        *b = i as u8;
    }
    let mut settings = overlay(0, (16, 8), (0, 0), 128);
    settings.extend(picture(4, 63, 63, (64, 48), (48, 64)));
    settings.push((0xc818, 0x52483));
    let got = send(&mut e, &settings, (48, 64)).unwrap();
    assert_eq!((got[1], got[48], got[20]), (1, 16, rgb(63, 20)));
}

fn pack(e: &mut Emu<Silent>, source: &[u8], backwards: bool) -> Vec<u8> {
    let n = source.len() as u32;
    e.mem_mut(LUMA, n).unwrap().copy_from_slice(source);
    let first = LUMA + if backwards { n - 4 } else { 0 };
    let control = 1 | (backwards as u32) << 4;
    for (r, v) in [(0xd018, control), (0xd000, first), (0xd004, n / 4), (0xd008, OVERLAY), (0xd010, n / 4), (0xd014, 3), (0xd018, control | 2)] {
        e.spr_write(r, v);
    }
    assert_eq!((e.spr_read(0xd014) & 3, e.spr_read(0xd018) & 2), (0, 2), "busy at once");
    e.cycles += 144 * 70;
    assert_eq!((e.spr_read(0xd014) & 3, e.spr_read(0xd018) & 2), (1, 0));
    let words = e.spr_read(0xd00c);
    e.mem(OVERLAY, words * 4).unwrap().to_vec()
}

#[test]
fn the_run_length_encoder() {
    let mut e = emu();
    assert_eq!(pack(&mut e, &[0xf9; 1024], false), [0xff, 0x03, 0xf9, 0xff]);
    let source = [1, 2, 3, 4, 5, 5, 5, 5, 6, 7, 8, 0xff, 9, 9, 9, 9, 9, 9, 9, 9];
    assert_eq!(pack(&mut e, &source, false), [1, 2, 3, 4, 5, 5, 5, 5, 6, 7, 8, 0xff, 7, 0, 9, 0xff]);
    assert_eq!(pack(&mut e, &source, true), [7, 0, 9, 0xff, 0xff, 8, 7, 6, 5, 5, 5, 5, 4, 3, 2, 1]);
    // and the compositor undoes it by itself
    let source: Vec<u8> = (0..128).map(|i| if i < 64 { 3 } else { i }).collect();
    let n = pack(&mut e, &source, false).len() as u32;
    assert_eq!(n, 4 + 64);
    let got = send(&mut e, &overlay(0, (16, 8), (0, 0), n + 7 & !7), (16, 8)).unwrap();
    assert!(got.iter().zip(&source).all(|(&p, &b)| p == b as u16));
}
