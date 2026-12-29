//! Webcam and microphone: motion JPEG over a bulk endpoint (UVC 1.5, 640 x 480 or 320 x 240) and mono 16-bit sound at 32 kHz over an
//! isochronous one (UAC 1). The stock firmware's webcam is laid out the same but sends video over three isochronous packets of 1024 bytes,
//! for which the controller's 4 KB of packet memory leaves no room beside the rest.
//!
//! The program gives JPEG frames ([`send_frame`]) and samples ([`write_audio`]); [`crate::service::poll`] moves them.
//!
//! Written after `tusb/uac.c` of matu6968's [appotech-sdk](https://github.com/matu6968/appotech-sdk) (the microphone's packets), and this camera's firmware: MIT licence, ../../../LICENSE-appotech-sdk.
use super::{Function, Setup};
use crate::{global::Global, time};

const VIDEO_CONTROL: u8 = 0;
const VIDEO_STREAM: u8 = 1;
const AUDIO_CONTROL: u8 = 2;
const AUDIO_STREAM: u8 = 3;
const VIDEO: u8 = 0x82;
const AUDIO: u8 = 0x84;

// entities of the video function and of the audio function
const CAMERA_TERMINAL: u8 = 1;
const USB_TERMINAL: u8 = 2;
const PROCESSING: u8 = 3;
const FEATURE: u8 = 2;

pub const AUDIO_RATE: u32 = 32_000;
/// The computer's choices, by frame index less one.
const SIZES: [(u16, u16); 2] = [(640, 480), (320, 240)];
// time between frames, in 100 ns
const FASTEST: u32 = 333_333;
const USUAL: u32 = 666_666;
const SLOWEST: u32 = 10_000_000;
/// The largest payload (header and data) offered to the computer.
const PAYLOAD_MOST: u32 = 16_384;

// ---- Descriptors

static DEVICE: [u8; 18] = [18, 1, 0, 2, 0xef, 2, 1, 64, 0x08, 0x19, 0x17, 0x33, 0x01, 0x01, 1, 2, 0, 1];
static HIGH: [u8; LENGTH] = configuration(512, 4);
static FULL: [u8; LENGTH] = configuration(64, 1);

pub(super) const LENGTH: usize = 310;
pub(super) const fn configuration(packet: u16, audio_interval: u8) -> [u8; LENGTH] {
    const L: [u8; 2] = (LENGTH as u16).to_le_bytes();
    const R: [u8; 4] = AUDIO_RATE.to_le_bytes();
    let p = packet.to_le_bytes();
    let (f1, f2) = (frame_descriptor(1), frame_descriptor(2));
    let all: [&[u8]; 27] = [
        &[9, 2, L[0], L[1], 4, 1, 0, 0x80, 250], // 500 mA
        // video: its two interfaces together; control: header, camera, processing unit, USB
        &[8, 11, VIDEO_CONTROL, 2, 14, 3, 0, 3],
        &[9, 4, VIDEO_CONTROL, 0, 0, 14, 1, 1, 3],
        &[13, 0x24, 1, 0x50, 0x01, 53, 0, 0xc0, 0xfc, 0x9b, 0x01, 1, VIDEO_STREAM], // UVC 1.5, 27 MHz
        &[18, 0x24, 2, CAMERA_TERMINAL, 0x01, 0x02, 0, 0, 0, 0, 0, 0, 0, 0, 3, 0x0e, 0, 0], // exposure: mode, priority, time
        &[13, 0x24, 5, PROCESSING, CAMERA_TERMINAL, 0, 0, 3, 0x03, 0x12, 0, 0, 0], // brightness, contrast, gain, automatic white balance
        &[9, 0x24, 3, USB_TERMINAL, 0x01, 0x01, 0, PROCESSING, 0],
        // stream: header, motion JPEG, its sizes, colours
        &[9, 4, VIDEO_STREAM, 0, 1, 14, 2, 1, 3],
        &[14, 0x24, 1, 1, 107, 0, VIDEO, 0, USB_TERMINAL, 0, 0, 0, 1, 0],
        &[11, 0x24, 6, 1, 2, 0, 1, 0, 0, 0, 0],
        &f1,
        &f2,
        &[6, 0x24, 13, 1, 1, 4],
        &[7, 5, VIDEO, 2, p[0], p[1], 1],
        // audio: control: header, microphone, feature unit (mute, volume, automatic gain), USB
        &[8, 11, AUDIO_CONTROL, 2, 1, 0, 0, 0],
        &[9, 4, AUDIO_CONTROL, 0, 0, 1, 1, 0, 0],
        &[9, 0x24, 1, 0x00, 0x01, 39, 0, 1, AUDIO_STREAM],
        &[12, 0x24, 2, 1, 0x01, 0x02, 0, 1, 1, 0, 0, 0],
        &[9, 0x24, 6, FEATURE, 1, 1, 0x43, 0, 0],
        &[9, 0x24, 3, 3, 0x01, 0x01, 0, FEATURE, 0],
        // stream: setting 0 is silent, setting 1 has the endpoint: PCM, 16 bits, one packet a millisecond
        &[9, 4, AUDIO_STREAM, 0, 0, 1, 2, 0, 0],
        &[9, 4, AUDIO_STREAM, 1, 1, 1, 2, 0, 0],
        &[7, 0x24, 1, 3, 1, 1, 0],
        &[11, 0x24, 2, 1, 1, 2, 16, 1, R[0], R[1], R[2]],
        &[9, 5, AUDIO, 5, 2 * SAMPLES_MOST as u8, 0, audio_interval, 0, 0],
        &[7, 0x25, 1, 0, 0, 0, 0],
        &[],
    ];
    let mut out = [0; LENGTH];
    let (mut i, mut at) = (0, 0);
    while i < all.len() {
        let mut j = 0;
        while j < all[i].len() {
            out[at] = all[i][j];
            (at, j) = (at + 1, j + 1);
        }
        i += 1;
    }
    assert!(at == LENGTH);
    out
}
/// Any interval between the two.
const fn frame_descriptor(index: u8) -> [u8; 38] {
    let (w, h) = SIZES[index as usize - 1];
    let pixels = w as u32 * h as u32;
    let mut out = [0; 38];
    (out[0], out[1], out[2], out[3]) = (38, 0x24, 7, index);
    (out[5], out[6], out[7], out[8]) = (w as u8, (w >> 8) as u8, h as u8, (h >> 8) as u8);
    // bits a second, slowest and usual; bytes of a frame; intervals: usual, (continuous), shortest, longest, step
    let numbers = [(9, pixels * 16), (13, pixels * 16 * 15), (17, pixels * 2), (21, USUAL), (26, FASTEST), (30, SLOWEST), (34, FASTEST)];
    let mut i = 0;
    while i < numbers.len() {
        let (at, b) = (numbers[i].0, numbers[i].1.to_le_bytes());
        (out[at], out[at + 1], out[at + 2], out[at + 3]) = (b[0], b[1], b[2], b[3]);
        i += 1;
    }
    out
}

// ---- Requests

const SET_CUR: u8 = 0x01;
const GET_CUR: u8 = 0x81;
const GET_MIN: u8 = 0x82;
const GET_MAX: u8 = 0x83;
const GET_RES: u8 = 0x84;
const GET_LEN: u8 = 0x85;
const GET_INFO: u8 = 0x86;
const GET_DEF: u8 = 0x87;

/// What the computer reads after a video request was refused.
#[derive(Clone, Copy, PartialEq, Debug)]
#[repr(u8)]
enum Refused {
    OutOfRange = 4,
    Control = 6,
    Request = 7,
}

/// The picture controls: the values are kept, and applied to nothing.
struct Control {
    entity: u8,
    selector: u8,
    length: u8,
    least: i32,
    most: i32,
    step: i32,
    usual: i32,
}
const fn control(entity: u8, selector: u8, length: u8, least: i32, most: i32, step: i32, usual: i32) -> Control {
    Control { entity, selector, length, least, most, step, usual }
}
/// Exposure mode: 1 manual, 8 automatic. It has no range: its "step" is the modes there are.
const EXPOSURE_MODE: usize = 0;
const CONTROLS: [Control; 7] = [
    control(CAMERA_TERMINAL, 2, 1, 1, 8, 9, 8),
    control(CAMERA_TERMINAL, 3, 1, 0, 1, 1, 1),        // the exposure may lengthen the frames
    control(CAMERA_TERMINAL, 4, 4, 7, 1200, 1, 333),   // exposure, 100 us
    control(PROCESSING, 2, 2, -100, 100, 1, 0),        // brightness
    control(PROCESSING, 3, 2, 0, 160, 1, 136),         // contrast
    control(PROCESSING, 4, 2, 32, 240, 1, 240),        // gain
    control(PROCESSING, 11, 1, 0, 1, 1, 1),            // automatic white balance
];
const USUAL_CONTROLS: [i32; 7] = {
    let (mut v, mut i) = ([0; 7], 0);
    while i < 7 {
        v[i] = CONTROLS[i].usual;
        i += 1;
    }
    v
};

/// The video parameters being agreed on, as they travel (UVC 1.5, 4.3.1.1).
#[derive(Clone, Copy)]
struct Probe([u8; 48]);
impl Probe {
    const fn number(&self, at: usize) -> u32 {
        u32::from_le_bytes([self.0[at], self.0[at + 1], self.0[at + 2], self.0[at + 3]])
    }
    fn put(&mut self, at: usize, bytes: &[u8]) {
        self.0[at..at + bytes.len()].copy_from_slice(bytes)
    }
    fn frame(&self) -> usize {
        self.0[3] as usize
    }
    fn interval(&self) -> u32 {
        self.number(4)
    }
    fn payload(&self) -> usize {
        self.number(22) as usize
    }
    /// The nearest the camera has to what is asked, with everything that follows from it.
    fn settle(&mut self) {
        let frame = self.0[3].clamp(1, SIZES.len() as u8);
        let interval = if self.interval() == 0 { USUAL } else { self.interval().clamp(FASTEST, SLOWEST) };
        let (w, h) = SIZES[frame as usize - 1];
        let bytes = w as u32 * h as u32 * 2;
        let payload = (bytes.div_ceil(interval / 10_000) + 2).min(PAYLOAD_MOST);
        self.0[2] = 1;
        self.0[3] = frame;
        self.put(4, &interval.to_le_bytes());
        self.put(8, &[1, 0, 0, 0]); // one key frame each time
        self.put(14, &[1, 0, 0, 0]);
        self.put(18, &bytes.to_le_bytes());
        self.put(22, &payload.to_le_bytes());
        self.put(26, &27_000_000u32.to_le_bytes());
        self.put(30, &[3, 1, 1, 1, 0, 8]); // the payload headers have the frame's parity and its end; versions; 8 bits
    }
    fn asked(data: &[u8]) -> Probe {
        let mut p = Probe([0; 48]);
        let n = data.len().min(48);
        p.put(0, &data[..n]);
        p.settle();
        p
    }
}

fn le(value: i32, length: usize, reply: &mut [u8]) -> usize {
    reply[..length].copy_from_slice(&value.to_le_bytes()[..length]);
    length
}

// ---- Video

/// A frame on its way. It goes as payloads of the size agreed on, each a header of two bytes and data. A payload ends with a packet that is not
/// full, or by reaching that size.
struct Frame {
    data: *const u8,
    length: usize,
    sent: usize,
    /// Where the current payload ends.
    end: usize,
    /// The last payload would end with a full packet, and the computer would take the next frame for its continuation: a zero follows it, which
    /// JPEG decoders ignore after the end mark.
    pad: bool,
}
impl Frame {
    fn data(&self, from: usize, n: usize) -> &[u8] {
        // SAFETY: inside the frame, which `send_frame`'s caller keeps.
        unsafe { core::slice::from_raw_parts(self.data.add(from), n) }
    }
    /// Gives `send` the next packet; if it takes it, whether that was the last. `None`: not taken.
    fn step(&mut self, payload: usize, packet: usize, parity: u8, send: impl FnOnce(&[u8]) -> bool) -> Option<bool> {
        if self.sent == self.length {
            return send(&[0]).then_some(true);
        }
        if self.sent < self.end {
            let n = packet.min(self.end - self.sent);
            if !send(self.data(self.sent, n)) {
                return None;
            }
            self.sent += n;
        } else {
            let chunk = (payload - 2).min(self.length - self.sent);
            let last = self.sent + chunk == self.length;
            let n = chunk.min(packet - 2);
            let mut first = Aligned([0; 512]);
            first.0[0] = 2;
            first.0[1] = 0x80 | parity | (last as u8) << 1;
            first.0[2..2 + n].copy_from_slice(self.data(self.sent, n));
            if !send(&first.0[..2 + n]) {
                return None;
            }
            self.end = self.sent + chunk;
            self.sent += n;
            self.pad = last && (chunk + 2) % packet == 0 && chunk + 2 < payload;
        }
        Some(self.sent == self.length && !self.pad)
    }
}
#[repr(align(4))]
struct Aligned<const N: usize>([u8; N]);

struct Video {
    probe: Probe,
    /// What was agreed on last. The computer wants frames once it has said so.
    agreed: Option<Probe>,
    refused: u8,
    controls: [i32; 7],
    frame: Option<Frame>,
    /// Changes with every frame.
    parity: u8,
    /// When a packet last went, in ticks.
    moved: u32,
    sent: u32,
    dropped: u32,
    opened: u32,
}
impl Video {
    const NEW: Video =
        Video { probe: Probe([0; 48]), agreed: None, refused: 0, controls: USUAL_CONTROLS, frame: None, parity: 0, moved: 0, sent: 0, dropped: 0, opened: 0 };

    fn drop_frame(&mut self) {
        if self.frame.take().is_some() {
            self.dropped += 1;
        }
    }
    fn poll(&mut self) {
        let Some(payload) = self.agreed.map(|p| p.payload()) else { return };
        // no more in one go, so that the rest is served too
        for _ in 0..8 {
            let Some(frame) = &mut self.frame else { return };
            let packet = super::packet_size(VIDEO);
            if packet == 0 || !super::can_send(VIDEO) {
                return;
            }
            let Some(last) = frame.step(payload, packet, self.parity, |p| super::send(VIDEO, p)) else { return };
            self.moved = time::ticks();
            if last {
                self.frame = None;
                self.sent += 1;
            }
        }
    }

    fn get(&self, s: &Setup, reply: &mut [u8]) -> Result<usize, Refused> {
        let (entity, selector) = ((s.index >> 8) as u8, (s.value >> 8) as u8);
        if s.index as u8 == VIDEO_STREAM {
            if entity != 0 || !matches!(selector, 1 | 2) {
                return Err(Refused::Control);
            }
            let mut p = self.probe;
            match s.request {
                GET_LEN => return Ok(le(48, 2, reply)),
                GET_INFO => return Ok(le(3, 1, reply)),
                GET_CUR => {}
                GET_MIN => p.put(4, &FASTEST.to_le_bytes()),
                GET_MAX => p.put(4, &SLOWEST.to_le_bytes()),
                GET_DEF => p = Probe([0; 48]),
                GET_RES => p.put(4, &FASTEST.to_le_bytes()),
                _ => return Err(Refused::Request),
            }
            if s.request != GET_CUR {
                p.put(12, &[1, 0]); // quality
            }
            p.settle();
            reply[..48].copy_from_slice(&p.0);
            return Ok(48);
        }
        if entity == 0 {
            return match (selector, s.request) {
                (1, GET_CUR) => Ok(le(0, 1, reply)), // full power
                (1, GET_INFO) => Ok(le(3, 1, reply)),
                (2, GET_CUR) => Ok(le(self.refused as i32, 1, reply)),
                (2, GET_INFO) => Ok(le(1, 1, reply)),
                (1 | 2, _) => Err(Refused::Request),
                _ => Err(Refused::Control),
            };
        }
        let i = CONTROLS.iter().position(|c| c.entity == entity && c.selector == selector).ok_or(Refused::Control)?;
        let c = &CONTROLS[i];
        let value = match s.request {
            GET_CUR => self.controls[i],
            GET_DEF => c.usual,
            GET_RES => c.step,
            GET_MIN if i != EXPOSURE_MODE => c.least,
            GET_MAX if i != EXPOSURE_MODE => c.most,
            GET_INFO => return Ok(le(3, 1, reply)),
            GET_LEN => return Ok(le(c.length as i32, 2, reply)),
            _ => return Err(Refused::Request),
        };
        Ok(le(value, c.length as usize, reply))
    }

    fn set(&mut self, s: &Setup, data: &[u8]) -> Result<(), Refused> {
        let (entity, selector) = ((s.index >> 8) as u8, (s.value >> 8) as u8);
        if s.request != SET_CUR {
            return Err(Refused::Request);
        }
        if s.index as u8 == VIDEO_STREAM {
            match (entity, selector) {
                (0, 1) => {
                    self.probe = Probe::asked(data);
                    self.agreed = None;
                }
                (0, 2) => {
                    // a new viewer: what is left of the last one's frame must not reach it
                    self.probe = Probe::asked(data);
                    self.agreed = Some(self.probe);
                    self.opened += 1;
                    self.drop_frame();
                    super::flush(VIDEO);
                    self.moved = time::ticks();
                }
                _ => return Err(Refused::Control),
            }
            return Ok(());
        }
        if (entity, selector) == (0, 1) {
            return Ok(());
        }
        let i = CONTROLS.iter().position(|c| c.entity == entity && c.selector == selector).ok_or(Refused::Control)?;
        let c = &CONTROLS[i];
        let value = match *data {
            [a] if c.length == 1 => a as i32,
            [a, b] if c.length == 2 => i16::from_le_bytes([a, b]) as i32,
            [a, b, x, y] if c.length == 4 => i32::from_le_bytes([a, b, x, y]),
            _ => return Err(Refused::Request),
        };
        if value < c.least || value > c.most || i == EXPOSURE_MODE && value != c.least && value != c.most {
            return Err(Refused::OutOfRange);
        }
        self.controls[i] = value;
        Ok(())
    }
}

// ---- Sound

/// 64 ms; a power of two.
const RING: usize = 2048;
/// Samples of a usual packet, one a millisecond, and of the longest.
const SAMPLES: usize = AUDIO_RATE as usize / 1000;
const SAMPLES_MOST: usize = 2 * SAMPLES;

const LOUDEST_DB: i32 = 45;
/// 0 to 45 dB, 256 = 1.
const GAIN: [u16; LOUDEST_DB as usize + 1] = [
    256, 287, 322, 362, 406, 455, 511, 573, 643, 722, 810, 908, 1019, 1144, 1283, 1440, 1615, 1812, 2033, 2282, 2560, 2872, 3223, 3616, 4057, 4552,
    5108, 5731, 6430, 7215, 8095, 9083, 10192, 11435, 12830, 14396, 16153, 18123, 20335, 22816, 25600, 28724, 32228, 36161, 40573, 45524,
];
const fn gain(db: i32) -> i32 {
    (GAIN[db as usize] as i32) << 8
}
/// The gain a recording starts with, and comes back to in silence.
const REST: i32 = gain(18);
/// The peak the automatic gain aims at; below the gate it takes the sound for noise (a quiet room peaks at 70, speech nearby at 100 to 250).
const TARGET: i32 = 9000;
const GATE: i32 = 96;
const LIMIT: i32 = 30_000;

struct Sound {
    ring: [i16; RING],
    /// Samples written and read, ever.
    written: u32,
    read: u32,
    on: bool,
    /// Enough was collected to begin.
    flowing: bool,
    mute: bool,
    automatic: bool,
    /// 1/256 dB: the gain, or the most the automatic one may use.
    volume: i16,
    /// 65536 = 1.
    gain: i32,
    last_in: i32,
    /// Times 256, or rounding would leave an offset.
    steady: i32,
    peak: i32,
    phase: u8,
}
impl Sound {
    const NEW: Sound = Sound {
        ring: [0; RING],
        written: 0,
        read: 0,
        on: false,
        flowing: false,
        mute: false,
        automatic: true,
        volume: 36 * 256,
        gain: REST,
        last_in: 0,
        steady: 0,
        peak: 0,
        phase: 0,
    };

    fn most(&self) -> i32 {
        gain(((self.volume as i32 + 128) >> 8).clamp(0, LOUDEST_DB))
    }
    fn begin(&mut self, on: bool) {
        (self.on, self.flowing, self.written, self.read) = (on, false, 0, 0);
        (self.last_in, self.steady, self.peak, self.phase) = (0, 0, 0, 0);
        self.gain = if self.automatic { REST.min(self.most()) } else { self.most() };
    }

    /// Takes the offset out (a corner at 20 Hz) and sets the level.
    fn level(&mut self, x: i32) -> i16 {
        self.steady += ((x - self.last_in) << 8) - (self.steady >> 8);
        self.last_in = x;
        let y = (self.steady >> 8).clamp(-32767, 32767);
        self.peak = if y.abs() > self.peak { y.abs() } else { (self.peak - (self.peak >> 9) - 1).max(0) }; // falls in about 16 ms
        self.phase = self.phase.wrapping_add(1);
        let most = self.most();
        if !self.automatic {
            self.gain = most;
        } else if self.phase & 7 == 0 {
            self.gain = self.gain.min(most);
            let up = self.gain + (self.gain >> 11) + 1; // about 17 dB a second
            if self.peak < GATE {
                let rest = REST.min(most);
                if self.gain < rest {
                    self.gain = up.min(rest);
                }
            } else {
                let want = ((TARGET << 16) / self.peak).min(most).max(1 << 16);
                self.gain = if want < self.gain { want } else { up.min(want) };
            }
        }
        let mut out = (y * (self.gain >> 8)) >> 8;
        if out.abs() > LIMIT {
            if self.automatic {
                self.gain = (LIMIT << 16) / y.abs();
            }
            out = out.clamp(-LIMIT, LIMIT);
        }
        if self.mute { 0 } else { out as i16 }
    }

    fn write(&mut self, samples: &[i16]) {
        for &x in samples {
            let y = self.level(x as i32);
            if self.written - self.read == RING as u32 {
                self.read += 1;
            }
            self.ring[self.written as usize % RING] = y;
            self.written += 1;
        }
    }

    /// The samples of the next packet. The microphone's clock is not the computer's: longer packets when much is waiting, shorter ones when
    /// little is. Nothing before 8 ms are there, at the start (a computer that got a packet at once was seen to give the recording up) and after the
    /// ring has run dry: an empty packet is no data to the computer, zeros would be sound.
    fn due(&mut self) -> usize {
        let waiting = (self.written - self.read) as usize;
        self.flowing |= waiting >= 8 * SAMPLES;
        let n = match waiting {
            w if w > 6 * SAMPLES => SAMPLES + ((w - 6 * SAMPLES) / 8).clamp(1, SAMPLES_MOST - SAMPLES),
            w if w < 4 * SAMPLES => SAMPLES - 1,
            _ => SAMPLES,
        };
        self.flowing &= waiting >= n;
        if self.flowing { n } else { 0 }
    }
    fn poll(&mut self) {
        while self.on && super::can_send(AUDIO) {
            let n = self.due();
            if n == 0 {
                return;
            }
            let mut packet = Aligned([0; 2 * SAMPLES_MOST]);
            for (i, two) in packet.0[..2 * n].chunks_exact_mut(2).enumerate() {
                two.copy_from_slice(&self.ring[(self.read as usize + i) % RING].to_le_bytes());
            }
            if !super::send(AUDIO, &packet.0[..2 * n]) {
                return;
            }
            self.read += n as u32;
        }
    }

    /// The feature unit's: mute, volume, automatic gain.
    fn get(&self, s: &Setup, reply: &mut [u8]) -> Option<usize> {
        if s.index >> 8 != FEATURE as u16 || s.value as u8 != 0 {
            return None;
        }
        Some(match (s.value >> 8, s.request) {
            (1, GET_CUR) => le(self.mute as i32, 1, reply),
            (7, GET_CUR) => le(self.automatic as i32, 1, reply),
            (2, GET_CUR) => le(self.volume as i32, 2, reply),
            (2, GET_MIN) => le(0, 2, reply),
            (2, GET_MAX) => le(LOUDEST_DB * 256, 2, reply),
            (2, GET_RES) => le(256, 2, reply),
            _ => return None,
        })
    }
    fn set(&mut self, s: &Setup, data: &[u8]) -> bool {
        if s.index >> 8 != FEATURE as u16 || s.value as u8 != 0 || s.request != SET_CUR {
            return false;
        }
        match (s.value >> 8, data) {
            (1, &[on]) => self.mute = on != 0,
            (7, &[on]) => self.automatic = on != 0,
            (2, &[a, b]) => self.volume = i16::from_le_bytes([a, b]).clamp(0, (LOUDEST_DB * 256) as i16),
            _ => return false,
        }
        self.gain = self.gain.min(self.most());
        true
    }
}

// ---- The function

static STATE: Global<(Video, Sound)> = Global::new((Video::NEW, Sound::NEW));

pub(super) struct Camera;
pub(super) static CAMERA: Camera = Camera;

impl Function for Camera {
    fn device(&self) -> &[u8; 18] {
        &DEVICE
    }
    fn configuration(&self, high_speed: bool) -> &[u8] {
        if high_speed { &HIGH } else { &FULL }
    }
    fn string(&self, index: u8) -> Option<&str> {
        ["AppoTech SDK", "JT5295 SDK Camera", "JT5295 Camera"].get((index as usize).wrapping_sub(1)).copied()
    }
    fn configured(&self, _on: bool) {
        STATE.with(|(v, a)| {
            v.drop_frame();
            v.agreed = None;
            a.begin(false);
        })
    }
    fn interface(&self, interface: u8, alternate: u8) {
        STATE.with(|(v, a)| match interface {
            // the computer may choose the stream's only setting before or after it says what it wants: only the frame is over
            VIDEO_STREAM => v.drop_frame(),
            AUDIO_STREAM => a.begin(alternate == 1),
            _ => {}
        })
    }
    fn unstalled(&self, endpoint: u8) {
        if endpoint == VIDEO {
            STATE.with(|(v, _)| v.drop_frame())
        }
    }
    fn request_in(&self, setup: &Setup, reply: &mut [u8]) -> Option<usize> {
        if setup.kind != 0xa1 {
            return None;
        }
        STATE.with(|(v, a)| match setup.index as u8 {
            VIDEO_CONTROL | VIDEO_STREAM => {
                let answer = v.get(setup, reply);
                v.refused = answer.err().map_or(0, |e| e as u8);
                answer.ok()
            }
            AUDIO_CONTROL => a.get(setup, reply),
            _ => None,
        })
    }
    fn request_out(&self, setup: &Setup, data: &[u8]) -> bool {
        if setup.kind != 0x21 {
            return false;
        }
        STATE.with(|(v, a)| match setup.index as u8 {
            VIDEO_CONTROL | VIDEO_STREAM => {
                let answer = v.set(setup, data);
                v.refused = answer.err().map_or(0, |e| e as u8);
                answer.is_ok()
            }
            AUDIO_CONTROL => a.set(setup, data),
            _ => false,
        })
    }
    fn poll(&self) {
        STATE.with(|(v, a)| {
            a.poll();
            v.poll();
        })
    }
}

/// The camera becomes a webcam on the bus.
pub fn start() {
    prepare();
    super::become_function(&CAMERA)
}
pub(super) fn prepare() {
    STATE.with(|(v, a)| {
        *v = Video { opened: v.opened, ..Video::NEW };
        a.begin(false);
    })
}
/// Back to the debug link. The last frame's memory is free.
pub fn stop() {
    cancel();
    super::start()
}

/// Queues a JPEG. False if the computer wants none, or the last one is not through.
///
/// # Safety
/// `jpeg` must stay as it is until [`busy`] is false, or [`cancel`] or [`stop`] was called.
pub unsafe fn send_frame(jpeg: &[u8]) -> bool {
    STATE.with(|(v, _)| {
        if v.agreed.is_none() || v.frame.is_some() || jpeg.is_empty() {
            return false;
        }
        v.parity ^= 1;
        v.moved = time::ticks();
        v.frame = Some(Frame { data: jpeg.as_ptr(), length: jpeg.len(), sent: 0, end: 0, pad: false });
        true
    })
}
/// A frame is on its way.
pub fn busy() -> bool {
    STATE.with(|(v, _)| v.frame.is_some())
}
/// Gives up the frame on its way, if any.
pub fn cancel() {
    STATE.with(|(v, _)| {
        if v.frame.is_some() {
            v.drop_frame();
            super::flush(VIDEO);
        }
    })
}
/// The computer has asked for video, and takes it: a frame that has not moved for a second means that it no longer looks (a bulk stream has no
/// end of its own). The frame stays, and goes on if the computer looks again.
pub fn watching() -> bool {
    super::connected() && STATE.with(|(v, _)| v.agreed.is_some() && (v.frame.is_none() || time::ticks().wrapping_sub(v.moved) < time::HZ))
}
/// How many times the computer has asked for video since the program began.
pub fn opened() -> u32 {
    STATE.with(|(v, _)| v.opened)
}
/// The picture size the computer has chosen.
pub fn size() -> (u16, u16) {
    STATE.with(|(v, _)| v.agreed.map_or(SIZES[0], |p| SIZES[p.frame() - 1]))
}
/// The time between frames it has chosen, in microseconds.
pub fn interval_us() -> u32 {
    STATE.with(|(v, _)| v.agreed.map_or(USUAL, |p| p.interval()) / 10)
}
/// Frames sent, and given up, since [`start`].
pub fn frames() -> (u32, u32) {
    STATE.with(|(v, _)| (v.sent, v.dropped))
}
/// A program on the computer is recording.
pub fn listening() -> bool {
    STATE.with(|(_, a)| a.on)
}
/// Microphone samples, mono at [`AUDIO_RATE`]. Their offset goes, and their level is set as the computer's mixer says (mute, volume, automatic gain).
/// 64 ms are held; then the oldest go.
pub fn write_audio(samples: &[i16]) {
    STATE.with(|(_, a)| {
        if a.on {
            a.write(samples)
        }
    })
}
