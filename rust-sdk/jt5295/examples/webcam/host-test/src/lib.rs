//! `cargo test` here: the webcam's descriptors, requests, packets and sound (`../../../src/usb/video.rs`), with a bus that is only a list of packets.
#![cfg(test)]
#[path = "../../../../src/global.rs"]
pub mod global;
pub mod time {
    pub const HZ: u32 = 32_768;
    pub fn ticks() -> u32 {
        super::usb::BUS.with(|b| b.ticks)
    }
}
#[path = "."]
pub mod usb {
    use crate::global::Global;
    #[path = "../../../../src/usb/video.rs"]
    pub mod video;

    #[derive(Clone, Copy, Debug)]
    pub struct Setup {
        pub kind: u8,
        pub request: u8,
        pub value: u16,
        pub index: u16,
        pub length: u16,
    }
    pub trait Function: Sync {
        fn device(&self) -> &[u8; 18];
        fn configuration(&self, high_speed: bool) -> &[u8];
        fn string(&self, index: u8) -> Option<&str>;
        fn configured(&self, on: bool);
        fn interface(&self, interface: u8, alternate: u8);
        fn unstalled(&self, endpoint: u8);
        fn request_in(&self, setup: &Setup, reply: &mut [u8]) -> Option<usize>;
        fn request_out(&self, setup: &Setup, data: &[u8]) -> bool;
        fn poll(&self);
    }

    pub struct Bus {
        pub ticks: u32,
        pub room: usize,
        pub packet: usize,
        pub sent: Vec<(u8, Vec<u8>)>,
        pub flushed: usize,
        pub function: Option<&'static dyn Function>,
    }
    pub static BUS: Global<Bus> = Global::new(Bus { ticks: 0, room: 0, packet: 512, sent: Vec::new(), flushed: 0, function: None });
    pub fn can_send(_: u8) -> bool {
        BUS.with(|b| b.room > 0)
    }
    pub fn send(e: u8, p: &[u8]) -> bool {
        BUS.with(|b| {
            assert!(b.room > 0 && p.len() <= if e == 0x82 { b.packet } else { 128 });
            b.room -= 1;
            b.sent.push((e, p.to_vec()));
            true
        })
    }
    pub fn flush(_: u8) {
        BUS.with(|b| b.flushed += 1)
    }
    pub fn packet_size(_: u8) -> usize {
        BUS.with(|b| b.packet)
    }
    pub fn connected() -> bool {
        true
    }
    pub fn start() {}
    pub fn become_function(f: &'static dyn Function) {
        BUS.with(|b| b.function = Some(f))
    }
}

use usb::{BUS, Function, Setup, video};

fn function() -> &'static dyn Function {
    video::start();
    BUS.with(|b| (b.sent.clear(), b.room = 0, b.flushed = 0, b.packet = 512));
    let f = BUS.with(|b| b.function.unwrap());
    f.configured(true);
    f
}
fn get(f: &dyn Function, request: u8, value: u16, index: u16) -> Option<Vec<u8>> {
    let mut reply = [0; 512];
    f.request_in(&Setup { kind: 0xa1, request, value, index, length: 48 }, &mut reply).map(|n| reply[..n].to_vec())
}
fn set(f: &dyn Function, value: u16, index: u16, data: &[u8]) -> bool {
    f.request_out(&Setup { kind: 0x21, request: 1, value, index, length: data.len() as u16 }, data)
}
fn le32(d: &[u8], at: usize) -> u32 {
    u32::from_le_bytes(d[at..at + 4].try_into().unwrap())
}
fn agree(f: &dyn Function, frame: u8, interval: u32) -> usize {
    let mut p = [0; 48];
    (p[2], p[3]) = (1, frame);
    p[4..8].copy_from_slice(&interval.to_le_bytes());
    assert!(set(f, 0x100, 1, &p[..34]));
    let p = get(f, 0x81, 0x100, 1).unwrap();
    assert!(set(f, 0x200, 1, &p));
    le32(&p, 22) as usize
}

/// The C SDK's, which ran on the camera (from devices.elf), without its empty disk: 23 bytes at the end.
const HIGH: &str = "09024d0105010080fa080b00020e03000309040000000e0101030d240150013500c0fc9b0101011224020101020000000000000000030e00000d24050301000003031200000009240302010100030009040100010e0201030e2401016b0082000200000001000b2406010200010000000026240701008002e00100004b0000006504006009002a2c0a000015160500809698001516050026240702004001f00000c0120000401901005802002a2c0a000015160500809698001516050006240d01010407058202000201080b0302010000000904030000010100000924010001270001040c2402010102000101000000092406020101430000092403030101000200090404000001020000090404010101020000072401030101000b24020101021001007d00090584058000040000072501000000000904020002080650000705010200020007058102000200";

fn descriptors() {
    let f = function();
    let mut c: Vec<u8> = (0..HIGH.len()).step_by(2).map(|i| u8::from_str_radix(&HIGH[i..i + 2], 16).unwrap()).collect();
    c.truncate(c.len() - 23);
    let n = c.len() as u16;
    c[2..4].copy_from_slice(&n.to_le_bytes());
    c[4] = 4;
    // the sound's interfaces move from 3 and 4 to 2 and 3
    let sound = c.windows(3).position(|w| w == [8, 11, 3]).unwrap();
    c[sound + 2] = 2;
    c[sound + 8 + 2] = 2;
    c[sound + 8 + 9 + 8] = 3;
    let mut at = sound;
    while at < c.len() {
        if c[at + 1] == 4 && c[at + 2] == 4 {
            c[at + 2] = 3;
        }
        at += c[at] as usize;
    }
    assert_eq!(f.configuration(true), &c[..]);
    let full = f.configuration(false);
    let differ: Vec<_> = (0..c.len()).filter(|&i| full[i] != c[i]).map(|i| full[i]).collect();
    assert_eq!(differ, [64, 0, 1]);
}

fn negotiation() {
    let f = function();
    assert!(!video::watching());
    assert_eq!(agree(f, 1, 666_666), 9312); // what TinyUSB answered
    assert_eq!(agree(f, 2, 666_666), 2330);
    assert_eq!((video::size(), video::interval_us()), ((320, 240), 66_666));
    assert_eq!(agree(f, 1, 333_333), 16_384);
    assert_eq!(agree(f, 9, 0), 2330);
    let p = get(f, 0x87, 0x100, 1).unwrap();
    assert_eq!((p.len(), p[3], le32(&p, 4), le32(&p, 18)), (48, 1, 666_666, 614_400));
    assert_eq!(get(f, 0x85, 0x100, 1).unwrap(), [48, 0]);
    // refused, and why
    assert_eq!(get(f, 0x81, 0x900, 1), None);
    assert_eq!(get(f, 0x81, 0x200, 0).unwrap(), [6]);
    assert_eq!(get(f, 0x81, 0x200, 0).unwrap(), [0]);
    // brightness
    assert!(set(f, 0x200, 0x300, &(-100i16).to_le_bytes()));
    assert_eq!(get(f, 0x81, 0x200, 0x300).unwrap(), (-100i16).to_le_bytes());
    assert!(!set(f, 0x200, 0x300, &101i16.to_le_bytes()));
    assert_eq!(get(f, 0x81, 0x200, 0).unwrap(), [4]);
    // the exposure mode has no range, but a list
    assert_eq!((get(f, 0x82, 0x200, 0x100), get(f, 0x84, 0x200, 0x100)), (None, Some(vec![9])));
    assert!(set(f, 0x200, 0x100, &[1]) && !set(f, 0x200, 0x100, &[2]));
}

/// What a computer makes of the packets: a payload ends with a packet that is not full, or at the size agreed on.
fn frames(packets: &[(u8, Vec<u8>)], payload: usize, packet: usize) -> Vec<(u8, Vec<u8>)> {
    let (mut all, mut frame, mut now) = (Vec::new(), Vec::new(), Vec::new());
    for (_, p) in packets.iter().filter(|p| p.0 == 0x82) {
        now.extend_from_slice(p);
        assert!(now.len() <= payload);
        if p.len() == packet && now.len() < payload {
            continue;
        }
        assert_eq!(now[0], 2);
        frame.extend_from_slice(&now[2..]);
        if now[1] & 2 != 0 {
            all.push((now[1] & 1, std::mem::take(&mut frame)));
        }
        now.clear();
    }
    assert!(now.is_empty() && frame.is_empty());
    all
}

fn packets() {
    for (packet, size, interval) in [(512, 1, 666_666), (512, 2, 666_666), (512, 1, 333_333), (64, 1, 666_666)] {
        let f = function();
        BUS.with(|b| b.packet = packet);
        let payload = agree(f, size, interval);
        let all: Vec<u8> = (0..70_000u32).map(|i| (i * 7 + i / 251) as u8).collect();
        for length in (1..1200).chain(payload - 600..payload + 1200).chain([2 * (payload - 2), 60_000, 60_001]) {
            BUS.with(|b| b.sent.clear());
            for _ in 0..2 {
                assert!(unsafe { video::send_frame(&all[..length]) });
                assert!(!unsafe { video::send_frame(&all) });
                while video::busy() {
                    BUS.with(|b| b.room = 3);
                    f.poll();
                }
            }
            let got = BUS.with(|b| frames(&b.sent, payload, packet));
            assert_eq!(got.len(), 2);
            assert_ne!(got[0].0, got[1].0);
            for (_, g) in got {
                assert!(g[..length] == all[..length] && (g.len() == length || g[length..] == [0]));
            }
        }
    }
}

fn closing() {
    let f = function();
    let picture = [7u8; 30_000];
    assert!(!unsafe { video::send_frame(&picture) });
    agree(f, 1, 666_666);
    assert!(unsafe { video::send_frame(&picture) });
    BUS.with(|b| b.room = 2);
    f.poll();
    assert!(video::watching() && video::busy());
    BUS.with(|b| b.ticks += 40_000);
    assert!(!video::watching() && video::busy());
    BUS.with(|b| b.room = 1);
    f.poll();
    assert!(video::watching());
    agree(f, 2, 666_666);
    assert!(!video::busy() && video::watching() && BUS.with(|b| b.flushed) == 2);
    assert!(unsafe { video::send_frame(&picture) });
    f.unstalled(0x82);
    assert!(!video::busy());
    assert_eq!(video::frames(), (0, 2));
}

fn sound() {
    let f = function();
    f.interface(3, 1);
    assert!(video::listening());
    // a tone on an offset, from a clock 1 % fast, in blocks of 32 ms
    let tone = |i: usize| (1000.0 + 300.0 * (i as f32 * 0.1).sin()) as i16;
    let mut at = 0;
    for ms in 0..3000 {
        if ms % 32 == 0 {
            let block: Vec<i16> = (at..at + 1034).map(tone).collect();
            at += block.len();
            video::write_audio(&block);
        }
        BUS.with(|b| b.room = 1);
        f.poll();
    }
    let out: Vec<i16> = BUS.with(|b| b.sent.iter().flat_map(|p| p.1.chunks(2).map(|c| i16::from_le_bytes([c[0], c[1]])).collect::<Vec<_>>()).collect());
    assert!(at - out.len() < 1300, "{at} {}", out.len());
    let end = &out[out.len() - 16_000..];
    let (low, high) = (*end.iter().min().unwrap() as i32, *end.iter().max().unwrap() as i32);
    assert!((8000..10_000).contains(&high) && (low + high).abs() < 300, "{low} {high}");
    // mixer
    assert_eq!(get(f, 0x81, 0x200, 0x202).unwrap(), (36i16 * 256).to_le_bytes());
    assert!(set(f, 0x100, 0x202, &[1]));
    video::write_audio(&[5000; 2048]);
    BUS.with(|b| (b.sent.clear(), b.room = 10));
    f.poll();
    assert!(BUS.with(|b| b.sent.iter().all(|p| p.1.iter().all(|&x| x == 0)) && b.sent.len() == 10));
    f.interface(3, 0);
    assert!(!video::listening());
}

/// One after the other: the state is the camera's.
#[test]
fn all() {
    descriptors();
    negotiation();
    packets();
    closing();
    sound();
}
