//! A USB host on the other end of the cable, for programs (off unless asked for: `--usb`). Both halves are here:
//!
//! - the device side of the core, a Mentor MUSB at SPR 0xa000 + 4 * register with its packet RAM at 0x8000 and the vendor's
//!   address and start registers, as appotech-sdk/src/tusb/dcd_apx.c drives it and research/usb-musb.md measured it. What that
//!   driver does not use is not modelled. Endpoint 0 goes through the byte FIFO, the others through the packet RAM.
//! - a host that knows the USB standards and nothing of any program: it enumerates what connects and then, by the interfaces
//!   found: vendor class (the SDK's debug link) asks for its information; mass storage asks what the disk is, reads it, writes
//!   eight blocks near its end, reads them back and ejects it; video (UVC) takes pictures in each size offered and then the first again
//!   (closing the video in the middle of a frame each time) while it records the audio function's samples, then unplugs itself (suspend).
//! - with `--usb-reader`, a disk that says it is write protected is treated as macOS treats a removable one that refuses to be
//!   locked: TEST UNIT READY every second (Apple's IOSCSIBlockCommandsDevice.cpp) and, between them, the whole disk read again and
//!   again in 64 KB pieces, until the run ends (or its first blocks only: `--usb-reader-blocks`, for a card that is mostly empty). A write is tried first, and must be refused. Every 2 s the program's log is asked
//!   for by vendor requests on endpoint 0 (jt5295's usb/debug.rs), and `--usb-leave` ends it by sending the camera to its loader.
//! - a webcam and a disk at once: the disk is read as above, and the video is opened when `--usb-video` says; blocks are then read in the middle of
//!   the frames, and written too while the disk may be. A disk that comes back writable gets what a writable one gets, then is ejected.
//!   As macOS does it: a disk is locked in when it is found; one that refuses is for its user to take out, until it leaves the bus, and is not told
//!   of the eject. After an eject the host looks for a medium every second.
//!
//! **Invented**: how long anything takes (the host does one thing each time the device looks at its interrupt flags; an
//! isochronous packet leaves once a millisecond), and that nothing is ever lost. It shows that the program's descriptors and
//! class logic satisfy a host that follows the standards, not that a given computer or the controller behaves so.

use alloc::collections::VecDeque;
use alloc::string::String;
use alloc::vec::Vec;

use crate::{elog, Emu, Host};

const PACKET: usize = 512; // bulk, high speed

/// What the host got, for the front end to save.
#[derive(Default)]
pub struct UsbResults {
    /// Video frames: width, height, the JPEG.
    pub frames: Vec<(u16, u16, Vec<u8>)>,
    /// The microphone's samples, as they came (16-bit little endian).
    pub audio: Vec<u8>,
    /// Block 0 of a disk.
    pub block0: Vec<u8>,
    /// The reader's last whole pass over a read-only disk, and how many it made.
    pub image: Vec<u8>,
    /// The answers to [`crate::Emu::usb_request`], in order.
    pub answers: Vec<Vec<u8>>,
    pub passes: u32,
    /// The program's log, as the vendor requests gave it.
    pub log: Vec<u8>,
}

/// The reader of a read-only disk (`--usb-reader`).
#[derive(Clone, Default)]
struct Reader {
    /// The disk on the cable now is write protected: keep reading it.
    on: bool,
    medium: bool,
    tur_ps: u64,
    log_ps: u64,
    lba: u32,
    now: Vec<u8>,
    /// When the command now out was sent, and the longest waits for a status (ms), of TEST UNIT READY and of a read.
    sent_ps: u64,
    longest_tur: u64,
    longest: u64,
    turs: u32,
}

/// How the reader sends the camera away.
#[derive(Clone, Copy, PartialEq)]
pub enum UsbLeave {
    /// The APXD request BOOTROM, as a vendor request.
    Vendor,
    /// The vendor SCSI command 0xDA.
    Scsi,
}

#[derive(Clone, Default)]
struct Endpoint {
    csrl: u8, // TXCSRL
    csrh: u8,
    rxcsrl: u8,
    rxcount: u16,
    /// The packet latched by the start register, not yet given to the host.
    staged: Vec<u8>,
    queued: Option<Vec<u8>>,
    toggle: bool,
}

/// One thing the host does.
enum Do {
    /// bmRequestType, bRequest, wValue, wIndex, wLength, data for the device.
    Control([u8; 2], u16, u16, u16, Vec<u8>, What),
    Out(Vec<u8>),
    /// Bytes wanted from endpoint 1 (a short packet ends it early).
    In(usize, What),
    /// Video frames wanted, their size.
    Video(usize, u16, u16),
    /// One packet of the next video frame, which is then left unfinished: the program on the computer closes the video.
    Cut,
    Then(What),
    Unplug,
}

#[derive(Clone, Copy, PartialEq)]
enum What {
    Nothing,
    Device,
    Config,
    Product,
    Info,
    Inquiry,
    Ready,
    Sense,
    Capacity,
    Block0,
    ReadBack,
    Status,
    Probe(u8, u16, u16),
    Audio(bool),
    ModeSense,
    PreventRefused,
    Ejected,
    WriteRefused,
    LiveSense,
    LiveTur,
    LiveCapacity,
    LiveRead,
    Vendor(u8),
    Left,
    Piped,
    /// Eight blocks from the start of a disk that is beside a webcam, in the middle of a frame.
    Beside,
    /// The same, written before.
    BesideBack,
}

pub(crate) struct UsbHost {
    // the device side
    power: u8,
    intr_usb: u8,
    intr_tx: u8,
    index: usize,
    ep: [Endpoint; 7],
    csr0: u8,
    ep0_out: VecDeque<u8>,
    ep0_in: Vec<u8>,
    out_toggle: bool,
    // the host
    attached: bool,
    wait: u32,
    todo: VecDeque<Do>,
    got: Vec<u8>,
    /// The same of a control transfer's: one may come in the middle of a bulk transfer.
    ctl: Vec<u8>,
    data_done: bool,
    sent_setup: bool,
    stalled: bool,
    status_due: u32,
    tag: u32,
    blocks: u32,
    pattern: Vec<u8>,
    retries: u32,
    // video and audio
    vs_interface: u16,
    as_interface: Option<u16>,
    formats: Vec<(u8, u16, u16)>,
    product: String,
    class_debug: bool,
    class_disk: bool,
    payload: Vec<u8>,
    frame: Vec<u8>,
    frames_left: usize,
    closes: u32,
    max_payload: usize,
    listening: bool,
    audio_next_ps: u64,
    wants_reader: bool,
    /// The device has a disk beside its video.
    beside: bool,
    /// The disk has refused to be locked in: no eject command for it.
    by_hand: bool,
    /// The disk that is read may be written now.
    writable: bool,
    /// When to open the video of a device that has a disk too, in ps.
    video_at: Option<u64>,
    /// It reads this many blocks from the start, over and over.
    reader_blocks: u32,
    keep: bool,
    /// Requests come from outside ([`crate::Emu::usb_request`]): the log is theirs to ask for.
    piped: bool,
    leave: Option<(u64, UsbLeave)>,
    /// Steps to go before the current one, which is not over; and video frames that already had their questions.
    inject: Vec<Do>,
    asked_in: usize,
    reader: Reader,
    pub(crate) results: UsbResults,
}

impl UsbHost {
    pub(crate) fn new() -> Self {
        UsbHost {
            power: 0,
            intr_usb: 0,
            intr_tx: 0,
            index: 0,
            ep: Default::default(),
            csr0: 0,
            ep0_out: VecDeque::new(),
            ep0_in: Vec::new(),
            out_toggle: false,
            attached: false,
            wait: 0,
            todo: VecDeque::new(),
            got: Vec::new(),
            ctl: Vec::new(),
            data_done: false,
            sent_setup: false,
            stalled: false,
            status_due: 0,
            tag: 0,
            blocks: 0,
            pattern: Vec::new(),
            retries: 0,
            vs_interface: 0,
            as_interface: None,
            formats: Vec::new(),
            product: String::new(),
            class_debug: false,
            class_disk: false,
            payload: Vec::new(),
            frame: Vec::new(),
            frames_left: 0,
            closes: 0,
            max_payload: 0,
            listening: false,
            audio_next_ps: 0,
            wants_reader: false,
            beside: false,
            by_hand: false,
            writable: false,
            video_at: None,
            reader_blocks: u32::MAX,
            keep: false,
            piped: false,
            leave: None,
            inject: Vec::new(),
            asked_in: usize::MAX,
            reader: Reader::default(),
            results: UsbResults::default(),
        }
    }

    fn unplugged_by_device(&mut self) {
        let results = core::mem::take(&mut self.results);
        let power = self.power;
        let (wants_reader, reader_blocks, leave, keep, piped, video_at) = (self.wants_reader, self.reader_blocks, self.leave, self.keep, self.piped, self.video_at);
        *self = UsbHost::new();
        (self.wants_reader, self.reader_blocks, self.leave, self.keep, self.piped, self.video_at) = (wants_reader, reader_blocks, leave, keep, piped, video_at);
        self.results = results;
        self.power = power;
    }
}

fn le16(d: &[u8], at: usize) -> u16 {
    u16::from_le_bytes([d[at], d[at + 1]])
}
fn le32(d: &[u8], at: usize) -> u32 {
    u32::from_le_bytes([d[at], d[at + 1], d[at + 2], d[at + 3]])
}

/// A SCSI command block in its bulk-only wrapper.
fn cbw(tag: u32, length: u32, to_host: bool, command: &[u8]) -> Vec<u8> {
    let mut b = Vec::with_capacity(31);
    b.extend_from_slice(b"USBC");
    b.extend_from_slice(&tag.to_le_bytes());
    b.extend_from_slice(&length.to_le_bytes());
    b.extend_from_slice(&[if to_host { 0x80 } else { 0 }, 0, command.len() as u8]);
    b.extend_from_slice(command);
    b.resize(31, 0);
    b
}
fn command10(op: u8, lba: u32, blocks: u16) -> [u8; 10] {
    let (a, n) = (lba.to_be_bytes(), blocks.to_be_bytes());
    [op, 0, a[0], a[1], a[2], a[3], 0, n[0], n[1], 0]
}

impl<H: Host> Emu<H> {
    /// Puts a host on the cable. Call before the run.
    pub fn usb_attach(&mut self) {
        self.usb = Some(alloc::boxed::Box::new(UsbHost::new()));
    }
    /// The host reads a write-protected disk for as long as it is there; `leave` sends the camera to its loader at that emulated ms.
    pub fn usb_reader(&mut self, leave: Option<(u64, UsbLeave)>) {
        if let Some(u) = self.usb.as_mut() {
            u.wants_reader = true;
            u.leave = leave;
        }
    }
    /// The reader reads the first `blocks` only, again and again; the others are zeros in the image it gives.
    pub fn usb_reader_blocks(&mut self, blocks: u32) {
        if let Some(u) = self.usb.as_mut() {
            u.reader_blocks = blocks.max(1);
        }
    }
    /// The host opens the video of a device that has a disk too at that emulated ms, and reads the disk before, meanwhile and after.
    pub fn usb_video_at(&mut self, ms: u64) {
        if let Some(u) = self.usb.as_mut() {
            u.video_at = Some(ms * 1_000_000_000);
        }
    }
    /// The host does not eject the writable disk it has tried: it just keeps it, saying nothing.
    pub fn usb_keep(&mut self) {
        if let Some(u) = self.usb.as_mut() {
            u.keep = true;
        }
    }
    /// An APXD request as vendor requests on endpoint 0, after what the host is doing; its answer comes to the results.
    pub fn usb_request(&mut self, request: Vec<u8>) {
        if let Some(u) = self.usb.as_mut() {
            u.piped = true;
            // endpoint 0 does not wait for the disk's: before a read that is waiting, though not inside a control transfer
            let at = (u.sent_setup as usize).min(u.todo.len());
            u.todo.insert(at, Do::Control([0x40, 0xa0], 0, 0, request.len() as u16, request, What::Nothing));
            u.todo.insert(at + 1, Do::Control([0xc0, 0xa0], 0, 0, 4120, Vec::new(), What::Piped));
        }
    }
    pub fn usb_answers(&mut self) -> Vec<Vec<u8>> {
        self.usb.as_mut().map(|u| core::mem::take(&mut u.results.answers)).unwrap_or_default()
    }
    pub fn usb_results(&self) -> Option<&UsbResults> {
        self.usb.as_ref().map(|u| &u.results)
    }

    /// A read of a USB register; `None`: not one of them.
    pub(crate) fn usb_spr_read(&mut self, s: u32) -> Option<u32> {
        let mut u = self.usb.take()?;
        let v = match s {
            0xa000..=0xa07f => {
                let offset = (s - 0xa000) / 4;
                // The device asks what has happened: the host's turn. A packet of an answer goes also while the device only watches
                // endpoint 0 for it to be gone.
                if offset == 0x0a || offset == 0x12 && u.index == 0 && u.csr0 & 2 != 0 && u.sent_setup {
                    self.usb_step(&mut u);
                }
                let (n, e) = (u.index, &u.ep[u.index.min(6)]);
                Some(match offset {
                    1 => u.power as u32 | 0x10, // high speed
                    2 => core::mem::take(&mut u.intr_tx) as u32,
                    0x0a => core::mem::take(&mut u.intr_usb) as u32,
                    0x12 if n == 0 => u.csr0 as u32,
                    0x12 => (e.csrl | if e.queued.is_some() { 3 } else { 0 }) as u32,
                    0x13 => e.csrh as u32,
                    0x16 => e.rxcsrl as u32,
                    0x18 if n == 0 => (if u.csr0 & 1 != 0 { u.ep0_out.len() } else { 0 }) as u32 & 255,
                    0x18 => e.rxcount as u32 & 255,
                    0x19 => e.rxcount as u32 >> 8,
                    _ => self.sprv[s as usize],
                })
            }
            0xa080..=0xa0f0 if s & 15 == 0 => Some(if s == 0xa080 { u.ep0_out.pop_front().unwrap_or(0) as u32 } else { 0 }),
            0x9844 => {
                let mut v = 0;
                for n in 1..7 {
                    v |= (u.ep[n].toggle as u32) << (19 + n);
                }
                Some(v | (u.out_toggle as u32) << 26)
            }
            _ => None,
        };
        self.usb = Some(u);
        v
    }

    /// A write of a USB register; false: not one of them.
    pub(crate) fn usb_spr_write(&mut self, s: u32, v: u32) -> bool {
        if !(0xa000..=0xa0fc).contains(&s) && s != 0x9844 {
            return false;
        }
        let Some(mut u) = self.usb.take() else { return false };
        self.sprv[s as usize] = v;
        let v8 = v as u8;
        if s == 0x9844 {
            for n in 1..7 {
                if v & 1 << (13 + n) != 0 {
                    let base = self.sprv[0x9850 + 8 * (n - 1)] as usize;
                    // the second of an endpoint's two buffers: 0x200 above, 0x800 below for the isochronous EP4 (measured)
                    let at = if !u.ep[n].toggle { base } else if n == 4 { base.wrapping_sub(0x800) } else { base + 0x200 };
                    let length = (v & 0x1fff) as usize;
                    if at >= 0x8000 && at + length <= 0x9000 {
                        u.ep[n].staged = self.sram[at..at + length].to_vec();
                    } else {
                        elog!(self, "usb host: endpoint {n}: packet of {length} bytes at {at:04x}, outside the packet RAM");
                    }
                    u.ep[n].toggle ^= true;
                }
            }
        } else if s >= 0xa080 {
            if s == 0xa080 {
                u.ep0_in.push(v8);
            }
        } else {
            let offset = (s - 0xa000) / 4;
            let n = u.index.min(6);
            match offset {
                1 => {
                    let was = u.power & 0x40 != 0;
                    u.power = v8;
                    if was && v8 & 0x40 == 0 {
                        elog!(self, "usb host: the device left the bus");
                        u.unplugged_by_device();
                    }
                }
                0x0e => u.index = (v8 & 15) as usize,
                0x12 if n == 0 => {
                    if v8 & 0x40 != 0 {
                        u.csr0 &= !0x01; // the packet was taken
                        u.ep0_out.clear();
                    }
                    if v8 & 0x20 != 0 {
                        u.stalled = true;
                    }
                    if v8 & 0x02 != 0 {
                        u.csr0 |= 0x02;
                    }
                    if v8 & 0x08 != 0 {
                        if v8 & 0x02 == 0 {
                            u.status_due = 1; // the status stage of a request without data for the host
                        } else {
                            u.csr0 |= 0x08;
                        }
                    }
                }
                0x12 => {
                    let e = &mut u.ep[n];
                    if v8 & 0x08 != 0 {
                        e.queued = None; // flush
                    }
                    if v8 & 0x40 != 0 {
                        e.toggle = false;
                    }
                    e.csrl = v8 & 0x10; // send stall
                    if v8 & 0x01 != 0 {
                        e.queued = Some(core::mem::take(&mut e.staged));
                    }
                }
                0x13 => u.ep[n].csrh = v8,
                0x16 => {
                    if n == 1 && v8 & 0x80 != 0 {
                        u.out_toggle = false;
                    }
                    u.ep[n].rxcsrl = v8 & 0x20; // writing 0 releases the packet
                }
                _ => {}
            }
        }
        self.usb = Some(u);
        true
    }

    fn usb_step(&mut self, u: &mut UsbHost) {
        if u.power & 0x40 == 0 || !self.clocked(crate::wiring::Peripheral::Usb) {
            return;
        }
        u.wait += 1;
        if !u.attached {
            if u.wait > 20 {
                u.attached = true;
                u.intr_usb |= 4; // bus reset
                u.wait = 0;
                use Do::Control;
                u.todo.push_back(Control([0x80, 6], 0x100, 0, 18, Vec::new(), What::Device));
                u.todo.push_back(Control([0, 5], 5, 0, 0, Vec::new(), What::Nothing));
                u.todo.push_back(Control([0x80, 6], 0x200, 0, 1024, Vec::new(), What::Config));
                u.todo.push_back(Control([0x80, 6], 0x302, 0x409, 255, Vec::new(), What::Product));
                elog!(self, "usb host: connected, bus reset");
            }
            return;
        }
        if u.listening && u.ep[4].queued.is_some() && self.now_ps() >= u.audio_next_ps {
            u.audio_next_ps = self.now_ps() + 1_000_000_000;
            let packet = u.ep[4].queued.take().unwrap_or_default();
            u.results.audio.extend_from_slice(&packet);
            u.intr_tx |= 1 << 4;
        }
        // let the device answer the reset before the first request
        if u.wait < 10 && u.todo.len() == 4 {
            return;
        }
        if u.todo.is_empty() && u.beside && (u.reader.on || u.writable || !u.wants_reader) && u.video_at.is_some_and(|at| self.now_ps() >= at) {
            u.video_at = None;
            elog!(self, "usb host: opens the video");
            Self::usb_open_video(u);
        }
        if u.todo.is_empty() && u.reader.on {
            self.usb_reader_next(u);
        }
        // the way to the loader by a vendor request does not wait for a read that the camera is holding back
        let now = self.now_ps();
        if u.reader.on && !u.sent_setup && !u.todo.is_empty() && now.saturating_sub(u.reader.sent_ps) > 1_000_000_000_000
            && u.leave.is_some_and(|(at, how)| how == UsbLeave::Vendor && now >= at * 1_000_000_000)
        {
            u.leave = None;
            u.reader.on = false;
            elog!(self, "usb host: sending the camera to its loader, a read still waiting");
            let waiting = core::mem::take(&mut u.todo);
            Self::usb_vendor(u, 3);
            u.todo.extend(waiting);
        }
        let Some(mut todo) = u.todo.pop_front() else { return };
        let done = match &mut todo {
            Do::Control(kind, value, index, length, data, what) => self.usb_control(u, *kind, *value, *index, *length, data, *what),
            Do::Out(data) => {
                if u.ep[1].rxcsrl & 0x20 != 0 {
                    // a stalled endpoint: the data is given up, the halt cleared, the status still to come
                    u.ep[1].rxcsrl &= !0x20;
                    data.clear();
                    u.todo.push_front(Do::Control([2, 1], 0, 0x01, 0, Vec::new(), What::Nothing));
                    return;
                } else if u.ep[1].rxcsrl & 1 == 0 {
                    let n = data.len().min(PACKET);
                    let base = (self.sprv[0x9854] & 0xffff) as usize + if u.out_toggle { 0x200 } else { 0 };
                    // the start register says which buffer holds the packet being read
                    if base >= 0x8000 && base + PACKET <= 0x9000 {
                        self.sram[base..base + n].copy_from_slice(&data[..n]);
                        u.ep[1].rxcount = n as u16;
                        u.ep[1].rxcsrl |= 1;
                        data.drain(..n);
                        if !data.is_empty() {
                            u.todo.push_front(Do::Out(core::mem::take(data)));
                        }
                        true
                    } else {
                        false
                    }
                } else {
                    // the previous packet is still there; the toggle flips once it has been released
                    false
                }
            }
            Do::In(want, what) => match u.ep[1].queued.take() {
                Some(packet) => {
                    u.intr_tx |= 2;
                    let short = packet.len() < PACKET;
                    u.got.extend_from_slice(&packet);
                    if short || u.got.len() >= *want {
                        let got = core::mem::take(&mut u.got);
                        self.usb_done(u, *what, &got);
                        true
                    } else {
                        false
                    }
                }
                None => {
                    if u.ep[1].csrl & 0x10 != 0 {
                        // a stalled endpoint: the host clears it and goes on to the status
                        u.ep[1].csrl = 0;
                        u.got.clear(); // what had come of the refused transfer
                        u.todo.push_front(Do::Control([2, 1], 0, 0x81, 0, Vec::new(), What::Nothing));
                        u.todo.insert(1, todo);
                        return;
                    }
                    false
                }
            },
            Do::Video(wanted, width, height) => self.usb_video(u, *wanted, *width, *height),
            Do::Cut => {
                let came = u.ep[2].queued.take().is_some();
                if came {
                    u.intr_tx |= 4;
                    u.payload.clear();
                    u.frame.clear();
                    elog!(self, "usb host: video closed in the middle of a frame");
                }
                came
            }
            Do::Then(what) => {
                self.usb_done(u, *what, &[]);
                true
            }
            Do::Unplug => {
                elog!(self, "usb host: unplugged (suspend)");
                u.intr_usb |= 1;
                u.todo.clear();
                true
            }
        };
        if u.ep[1].rxcsrl & 1 == 0 && u.ep[1].rxcount != 0 {
            u.ep[1].rxcount = 0;
            u.out_toggle ^= true;
        }
        if !done {
            u.todo.push_front(todo);
            for step in core::mem::take(&mut u.inject).into_iter().rev() {
                u.todo.push_front(step);
            }
            if u.wait > 3_000_000 {
                elog!(self, "usb host: the device stopped answering; giving up");
                u.todo.clear();
            }
        } else {
            u.wait = 10;
        }
    }

    /// One step of a control transfer; true when it is over.
    #[allow(clippy::too_many_arguments)]
    fn usb_control(&mut self, u: &mut UsbHost, kind: [u8; 2], value: u16, index: u16, length: u16, data: &mut Vec<u8>, what: What) -> bool {
        if !u.sent_setup {
            let mut setup = [kind[0], kind[1], 0, 0, 0, 0, 0, 0];
            setup[2..4].copy_from_slice(&value.to_le_bytes());
            setup[4..6].copy_from_slice(&index.to_le_bytes());
            setup[6..8].copy_from_slice(&length.to_le_bytes());
            self.sram[0x8000..0x8008].copy_from_slice(&setup);
            u.ep0_out = setup.iter().copied().collect();
            u.ep0_in.clear();
            u.csr0 = 1;
            u.intr_tx |= 1;
            (u.sent_setup, u.data_done, u.stalled, u.status_due) = (true, length == 0, false, 0);
            return false;
        }
        let to_host = kind[0] & 0x80 != 0;
        if u.stalled {
            elog!(self, "usb host: request {:02x} {:02x} value {value:04x} index {index:04x}: stalled", kind[0], kind[1]);
            u.csr0 = 0x04;
            u.intr_tx |= 1;
            u.sent_setup = false;
            return true;
        }
        if !u.data_done {
            if to_host && u.csr0 & 2 != 0 {
                // a packet of the data stage
                let n = u.ep0_in.len();
                u.ctl.append(&mut u.ep0_in);
                u.data_done = n < 64 || u.ctl.len() >= length as usize || u.csr0 & 8 != 0;
                u.csr0 = 0;
                u.intr_tx |= 1;
                if u.data_done {
                    u.status_due = 2; // the status stage completes on a later interrupt
                }
            } else if !to_host && u.csr0 & 1 == 0 && !data.is_empty() {
                let n = data.len().min(64);
                u.ep0_out = data.drain(..n).collect();
                u.csr0 = 1;
                u.intr_tx |= 1;
                u.data_done = data.is_empty();
            }
            return false;
        }
        match u.status_due {
            0 => false, // waiting for the device to take the data and arm the status stage
            1 => {
                u.csr0 = 0;
                u.intr_tx |= 1;
                u.sent_setup = false;
                let got = core::mem::take(&mut u.ctl);
                self.usb_done(u, what, &got);
                true
            }
            _ => {
                u.status_due -= 1;
                false
            }
        }
    }

    /// A command of the mass-storage class: its block, its data, its status. Added in front of what is left to do, in order.
    fn usb_scsi(u: &mut UsbHost, at: usize, command: &[u8], length: usize, out: Option<Vec<u8>>, what: What) -> usize {
        u.tag += 1;
        let mut i = at;
        let mut add = |u: &mut UsbHost, d: Do| {
            u.todo.insert(i, d);
            i += 1;
        };
        add(u, Do::Out(cbw(u.tag, length as u32, out.is_none(), command)));
        match out {
            Some(data) => add(u, Do::Out(data)),
            None if length > 0 => add(u, Do::In(length, what)),
            None => {}
        }
        add(u, Do::In(13, if length == 0 && what != What::Nothing { what } else { What::Status }));
        i
    }

    /// The reader's next step, when nothing is left to do.
    fn usb_reader_next(&mut self, u: &mut UsbHost) {
        let now = self.now_ps();
        const SECOND: u64 = 1_000_000_000_000;
        if let Some((_, how)) = u.leave.filter(|&(at, _)| now >= at * 1_000_000_000) {
            u.leave = None;
            u.reader.on = false;
            elog!(self, "usb host: sending the camera to its loader");
            match how {
                UsbLeave::Vendor => Self::usb_vendor(u, 3),
                UsbLeave::Scsi => {
                    Self::usb_scsi(u, 0, &[0xda, 0, 0, 0, 0, 0], 0, None, What::Left);
                }
            }
        } else if now >= u.reader.log_ps && !u.piped {
            u.reader.log_ps = now + 2 * SECOND;
            Self::usb_vendor(u, 4);
        } else if now >= u.reader.tur_ps {
            u.reader.tur_ps = now + SECOND;
            u.reader.sent_ps = now;
            u.reader.turs += 1;
            Self::usb_scsi(u, 0, &[0, 0, 0, 0, 0, 0], 0, None, What::LiveTur);
        } else if u.reader.medium && !u.writable {
            let n = 128.min(u.blocks.min(u.reader_blocks) - u.reader.lba);
            u.reader.sent_ps = now;
            Self::usb_scsi(u, 0, &command10(0x28, u.reader.lba, n as u16), n as usize * 512, None, What::LiveRead);
        }
    }

    /// An APXD request as vendor requests on endpoint 0, and the fetching of its answer.
    fn usb_vendor(u: &mut UsbHost, operation: u8) {
        let mut request = b"APXD".to_vec();
        request.extend_from_slice(&[1, operation, 0, 1]);
        request.resize(24, 0);
        if operation == 4 {
            request[16..20].copy_from_slice(&4096u32.to_le_bytes());
        }
        u.todo.push_back(Do::Control([0x40, 0xa0], 0, 0, 24, request, What::Nothing));
        u.todo.push_back(Do::Control([0xc0, 0xa0], 0, 0, 4120, Vec::new(), What::Vendor(operation)));
    }

    /// The status of a reader's command came: how long it took.
    fn usb_waited(&mut self, u: &mut UsbHost, tur: bool) {
        let ms = (self.now_ps() - u.reader.sent_ps) / 1_000_000_000;
        let name = if tur { "TEST UNIT READY" } else { "a read" };
        let longest = if tur { &mut u.reader.longest_tur } else { &mut u.reader.longest };
        if ms > *longest {
            *longest = ms;
            elog!(self, "usb host: longest wait so far for {name}: {ms} ms");
        }
    }

    fn usb_done(&mut self, u: &mut UsbHost, what: What, got: &[u8]) {
        let passed = got.len() == 13 && got[..4] == *b"USBS" && got[12] == 0;
        match what {
            What::Nothing => {}
            What::ModeSense => {
                let protected = got.get(2).is_some_and(|&b| b & 0x80 != 0);
                elog!(self, "usb host: disk is {}", if protected { "write protected" } else { "writable" });
                u.writable = !protected;
                if protected && u.reader.on {
                    // the same disk, back
                    if !u.by_hand {
                        Self::usb_scsi(u, 1, &[0x1e, 0, 0, 0, 1, 0], 0, None, What::PreventRefused);
                    }
                } else if protected {
                    // a removable disk, and macOS tries to lock it in; then a write, to see it refused
                    u.reader = Reader { on: true, ..Reader::default() };
                    let mut at = Self::usb_scsi(u, 1, &[0x1e, 0, 0, 0, 1, 0], 0, None, What::PreventRefused);
                    u.todo.remove(at - 1);
                    u.todo.insert(at - 1, Do::In(13, What::PreventRefused));
                    at = Self::usb_scsi(u, at, &[3, 0, 0, 0, 18, 0], 18, None, What::LiveSense);
                    at = Self::usb_scsi(u, at, &command10(0x2a, 100, 1), 512, Some(alloc::vec![0xa5; 512]), What::Nothing);
                    u.todo.remove(at - 1);
                    u.todo.insert(at - 1, Do::In(13, What::WriteRefused));
                    Self::usb_scsi(u, at, &[3, 0, 0, 0, 18, 0], 18, None, What::LiveSense);
                } else {
                    u.class_disk = true;
                    let mut at = 1;
                    if u.wants_reader && !u.by_hand {
                        at = Self::usb_scsi(u, at, &[0x1e, 0, 0, 0, 1, 0], 0, None, What::PreventRefused);
                    }
                    Self::usb_scsi(u, at, &[0, 0, 0, 0, 0, 0], 0, None, What::Ready);
                }
            }
            What::PreventRefused => {
                elog!(self, "usb host: locking the medium in: {}", if passed { "accepted" } else { "refused" });
                u.by_hand = !passed;
            }
            What::Ejected => {
                elog!(self, "usb host: eject: {}", if passed { "done" } else { "REFUSED" });
                u.writable = false;
                (u.reader.on, u.reader.medium) = (u.wants_reader, false);
                u.reader.tur_ps = self.now_ps() + 1_000_000_000_000;
            }
            What::WriteRefused => elog!(self, "usb host: a write to it: {}", if passed { "ACCEPTED" } else { "refused" }),
            What::LiveTur => {
                self.usb_waited(u, true);
                if !passed {
                    Self::usb_scsi(u, 0, &[3, 0, 0, 0, 18, 0], 18, None, What::LiveSense);
                } else if !u.reader.medium {
                    Self::usb_scsi(u, 0, &command10(0x25, 0, 0)[..], 8, None, What::LiveCapacity);
                }
            }
            What::LiveSense => {
                if got.len() >= 14 {
                    let (key, code) = (got[2] & 15, got[12]);
                    elog!(self, "usb host: sense key {key:x}, code {code:02x}");
                    if code == 0x28 || (code == 0x3a && u.reader.medium) {
                        // as macOS: the volume is torn down, and the medium looked for afresh
                        (u.reader.medium, u.writable) = (false, false);
                        u.reader.tur_ps = self.now_ps();
                    }
                }
            }
            What::LiveCapacity => {
                if got.len() == 8 {
                    let be = |a: usize| u32::from_be_bytes([got[a], got[a + 1], got[a + 2], got[a + 3]]);
                    u.blocks = be(0).wrapping_add(1);
                    elog!(self, "usb host: medium of {} blocks", u.blocks);
                    (u.reader.medium, u.reader.lba) = (true, 0);
                    u.reader.now.clear();
                    // it may have come back otherwise than it went
                    let at = u.todo.len();
                    Self::usb_scsi(u, at, &[0x1a, 0, 0x3f, 0, 192, 0], 192, None, What::ModeSense);
                }
            }
            What::LiveRead => {
                self.usb_waited(u, false);
                if got.len() == 13 && got[..4] == *b"USBS" {
                    elog!(self, "usb host: read at block {} refused", u.reader.lba);
                    if matches!(u.todo.front(), Some(Do::In(13, _))) {
                        u.todo.pop_front();
                    }
                    u.reader.medium = false;
                } else {
                    u.reader.now.extend_from_slice(got);
                    u.reader.lba += got.len() as u32 / 512;
                    if u.reader.lba >= u.blocks.min(u.reader_blocks) {
                        u.results.image = core::mem::take(&mut u.reader.now);
                        u.results.image.resize(u.blocks as usize * 512, 0);
                        u.results.passes += 1;
                        u.reader.lba = 0;
                        let what = if u.reader_blocks < u.blocks { "start of the disk" } else { "whole disk" };
                        elog!(self, "usb host: {what} read, pass {}", u.results.passes);
                    }
                }
            }
            // refused (the card has been taken out): what came is the status
            What::Beside | What::BesideBack if got.len() == 13 => {
                elog!(self, "usb host: a read in the middle of a frame: refused");
                if matches!(u.todo.front(), Some(Do::In(13, _))) {
                    u.todo.pop_front();
                }
            }
            What::BesideBack => {
                let same = got == &u.pattern[..];
                elog!(self, "usb host: wrote 8 blocks in the middle of a frame and read them back: {}", if same { "same" } else { "DIFFERENT" });
            }
            What::Beside => {
                elog!(self, "usb host: read {} bytes of the disk in the middle of a frame, signature {:02x?}", got.len(), got.get(510..512));
            }
            What::Piped => u.results.answers.push(got.to_vec()),
            What::Vendor(operation) => {
                if got.len() >= 24 {
                    let status = le32(got, 20);
                    match operation {
                        4 => u.results.log.extend_from_slice(&got[24..]),
                        3 => elog!(self, "usb host: vendor request BOOTROM: status {status}"),
                        _ => {
                            let text = String::from_utf8_lossy(&got[24..]).into_owned();
                            elog!(self, "usb host: vendor request INFO: status {status}: {text}");
                        }
                    }
                } else {
                    elog!(self, "usb host: vendor request answered {} bytes", got.len());
                }
            }
            What::Left => elog!(self, "usb host: command 0xDA: {}", if passed { "taken" } else { "REFUSED" }),
            What::Device => {
                if got.len() >= 18 {
                    elog!(self, "usb host: device {:04x}:{:04x} class {:02x}", le16(got, 8), le16(got, 10), got[4]);
                }
            }
            What::Config => self.usb_configure(u, got),
            What::Product => {
                u.product = got.get(2..).map(|d| d.chunks_exact(2).map(|c| c[0] as char).collect()).unwrap_or_default();
                elog!(self, "usb host: product \"{}\"", u.product);
            }
            What::Info => {
                let text = got.get(24..).map(|d| String::from_utf8_lossy(&d[..d.len().min(100)]).into_owned()).unwrap_or_default();
                elog!(self, "usb host: debug link: {} bytes, status {}: {text}", got.len(), if got.len() >= 24 { le32(got, 20) } else { 99 });
            }
            What::Inquiry => {
                if got.len() >= 36 {
                    elog!(self, "usb host: disk \"{}\" \"{}\"", String::from_utf8_lossy(&got[8..16]), String::from_utf8_lossy(&got[16..32]));
                }
            }
            What::Ready => {
                if got.len() == 13 && got[12] == 0 {
                    elog!(self, "usb host: disk ready");
                    if u.class_disk {
                        let at = Self::usb_scsi(u, 0, &command10(0x25, 0, 0)[..], 8, None, What::Capacity);
                        let _ = at;
                    }
                } else {
                    Self::usb_scsi(u, 0, &[3, 0, 0, 0, 18, 0], 18, None, What::Sense);
                }
            }
            What::Sense => {
                if got.len() >= 14 {
                    elog!(self, "usb host: disk not ready: sense key {:x}, code {:02x}", got[2] & 15, got[12]);
                    u.retries += 1;
                    if got[2] & 15 == 6 && u.retries < 4 {
                        Self::usb_scsi(u, 1, &[0, 0, 0, 0, 0, 0], 0, None, What::Ready); // the medium changed: ask again
                    }
                }
            }
            What::Capacity => {
                if got.len() == 8 {
                    let be = |a: usize| u32::from_be_bytes([got[a], got[a + 1], got[a + 2], got[a + 3]]);
                    u.blocks = be(0).wrapping_add(1);
                    elog!(self, "usb host: disk of {} blocks of {} bytes", u.blocks, be(4));
                    if u.blocks > 64 {
                        let lba = u.blocks - 8;
                        u.pattern = (0..8 * 512u32).map(|i| (i * 13 + i / 512) as u8).collect();
                        let pattern = u.pattern.clone();
                        let mut at = Self::usb_scsi(u, 1, &command10(0x28, 0, 8), 4096, None, What::Block0);
                        at = Self::usb_scsi(u, at, &command10(0x2a, lba, 8), 4096, Some(pattern), What::Nothing);
                        at = Self::usb_scsi(u, at, &command10(0x35, 0, 0), 0, None, What::Nothing);
                        at = Self::usb_scsi(u, at, &command10(0x28, lba, 8), 4096, None, What::ReadBack);
                        if !u.keep && u.by_hand {
                            elog!(self, "usb host: ejected, and the disk is not told: it did not want to be locked in");
                        } else if !u.keep {
                            at = Self::usb_scsi(u, at, &[0x1e, 0, 0, 0, 0, 0], 0, None, What::Nothing);
                            at = Self::usb_scsi(u, at, &[0x1b, 0, 0, 0, 2, 0], 0, None, What::Ejected);
                        }
                        Self::usb_scsi(u, at, &[0, 0, 0, 0, 0, 0], 0, None, What::Ready);
                        u.class_disk = false;
                    }
                }
            }
            What::Block0 => {
                elog!(self, "usb host: read 8 blocks from 0: {} bytes, signature {:02x?}", got.len(), got.get(510..512));
                u.results.block0 = got[..got.len().min(512)].to_vec();
            }
            What::ReadBack => {
                let same = got == &u.pattern[..];
                elog!(self, "usb host: wrote 8 blocks and read them back: {}", if same { "same" } else { "DIFFERENT" });
            }
            What::Status => {
                if got.len() != 13 || &got[..4] != b"USBS" || got[12] != 0 {
                    elog!(self, "usb host: command {} failed: {got:02x?}", u.tag);
                }
            }
            What::Probe(format, width, height) => {
                if got.len() < 26 {
                    elog!(self, "usb host: video probe answered {} bytes", got.len());
                    return;
                }
                u.max_payload = le32(got, 22) as usize;
                elog!(self, "usb host: video {width}x{height}: frame {} interval {} us, up to {} bytes a frame, {} a payload",
                    got[3], le32(got, 4) / 10, le32(got, 18), u.max_payload);
                let _ = format;
                let commit = got.to_vec();
                let n = commit.len() as u16;
                u.todo.insert(0, Do::Control([0x21, 1], 0x200, u.vs_interface, n, commit, What::Nothing));
                u.todo.insert(1, Do::Video(3, width, height));
                // close in the middle of a frame (bulk has no stop): alternate setting 0, and every other time the halt feature
                // cleared too
                u.closes += 1;
                u.todo.insert(2, Do::Cut);
                u.todo.insert(3, Do::Control([1, 11], 0, u.vs_interface, 0, Vec::new(), What::Nothing));
                if u.closes % 2 == 1 {
                    u.todo.insert(4, Do::Control([2, 1], 0, 0x82, 0, Vec::new(), What::Nothing));
                }
            }
            What::Audio(on) => {
                u.listening = on;
                if !on {
                    let a = &u.results.audio;
                    let peak = a.chunks_exact(2).map(|c| (i16::from_le_bytes([c[0], c[1]]) as i32).abs()).max().unwrap_or(0);
                    elog!(self, "usb host: microphone: {} samples, peak {peak}", a.len() / 2);
                }
            }
        }
    }

    /// The configuration descriptor: which interfaces there are, and what the host does with them.
    fn usb_configure(&mut self, u: &mut UsbHost, d: &[u8]) {
        let (mut at, mut class, mut subclass) = (0, 0u8, 0u8);
        let (mut vendor, mut disk, mut video, mut interfaces, mut disk_interface) = (false, false, false, 0, 0u8);
        while at + 2 <= d.len() && d[at] >= 2 && at + d[at] as usize <= d.len() {
            let x = &d[at..at + d[at] as usize];
            match x[1] {
                4 if x.len() >= 9 => {
                    let number = x[2];
                    (class, subclass) = (x[5], x[6]);
                    interfaces += (x[3] == 0) as u32;
                    vendor |= class == 0xff;
                    disk |= class == 8;
                    if class == 8 {
                        disk_interface = number;
                    }
                    video |= class == 0x0e;
                    if class == 0x0e && subclass == 2 {
                        u.vs_interface = number as u16;
                    }
                    if class == 1 && subclass == 2 {
                        u.as_interface = Some(number as u16);
                    }
                }
                0x24 if class == 0x0e && subclass == 2 && x.len() >= 9 && x[2] == 7 => u.formats.push((x[3], le16(x, 5), le16(x, 7))),
                _ => {}
            }
            at += d[at] as usize;
        }
        elog!(self, "usb host: configuration of {} bytes, {interfaces} interfaces", d.len());
        u.todo.push_back(Do::Control([0, 9], 1, 0, 0, Vec::new(), What::Nothing));
        u.class_debug = vendor;
        u.class_disk = disk && !video;
        u.beside = disk && video;
        if vendor {
            let mut request = b"APXD".to_vec();
            request.extend_from_slice(&[1, 0, 0, 1]); // version, INFO, memory, width 1
            request.resize(24, 0);
            u.todo.push_back(Do::Out(request));
            u.todo.push_back(Do::In(4120, What::Info));
        }
        if disk {
            u.todo.push_back(Do::Control([0xa1, 0xfe], 0, disk_interface as u16, 1, Vec::new(), What::Nothing)); // maximum LUN
            let at = u.todo.len();
            let at = Self::usb_scsi(u, at, &[0x12, 0, 0, 0, 36, 0], 36, None, What::Inquiry);
            if u.wants_reader {
                Self::usb_vendor(u, 0);
                let at = u.todo.len();
                Self::usb_scsi(u, at, &[0x1a, 0, 0x3f, 0, 192, 0], 192, None, What::ModeSense);
            } else {
                Self::usb_scsi(u, at, &[0, 0, 0, 0, 0, 0], 0, None, What::Ready);
            }
        }
        // beside a disk the video waits for its moment, if it has one: a computer does not open a camera on finding it
        if video && !disk {
            Self::usb_open_video(u);
            u.todo.push_back(Do::Unplug);
        }
    }

    /// The steps of a program that takes pictures and sound, then closes the camera.
    fn usb_open_video(u: &mut UsbHost) {
        let formats = u.formats.clone();
        if let Some(interface) = u.as_interface {
            u.todo.push_back(Do::Control([1, 11], 1, interface, 0, Vec::new(), What::Nothing));
            u.todo.push_back(Do::Then(What::Audio(true)));
        }
        // each size, then the first once more
        for &(frame, width, height) in formats.iter().chain(formats.first()) {
            // the device's default, then the choice of this frame size
            let mut probe = alloc::vec![0u8; 48];
            probe[..4].copy_from_slice(&[1, 0, 1, frame]);
            probe[4..8].copy_from_slice(&666_666u32.to_le_bytes());
            u.todo.push_back(Do::Control([0x21, 1], 0x100, u.vs_interface, 48, probe, What::Nothing));
            u.todo.push_back(Do::Control([0xa1, 0x81], 0x100, u.vs_interface, 48, Vec::new(), What::Probe(1, width, height)));
        }
        if let Some(interface) = u.as_interface {
            u.todo.push_back(Do::Then(What::Audio(false)));
            u.todo.push_back(Do::Control([1, 11], 0, interface, 0, Vec::new(), What::Nothing));
        }
    }

    /// Takes a packet of the video stream (endpoint 2); true when the frames wanted have come.
    fn usb_video(&mut self, u: &mut UsbHost, wanted: usize, width: u16, height: u16) -> bool {
        let Some(packet) = u.ep[2].queued.take() else { return false };
        u.intr_tx |= 4;
        u.wait = 10;
        let short = packet.len() < PACKET;
        u.payload.extend_from_slice(&packet);
        if !short && u.payload.len() < u.max_payload {
            return false;
        }
        let payload = core::mem::take(&mut u.payload);
        let header = payload.first().copied().unwrap_or(0) as usize;
        if header < 2 || header > payload.len() {
            return false;
        }
        u.frame.extend_from_slice(&payload[header..]);
        if payload[1] & 2 == 0 {
            // --usb-reader: in the middle of a frame, once a frame, a vendor request on endpoint 0 (INFO, then the log in turn)
            if u.wants_reader && u.asked_in != u.results.frames.len() {
                u.asked_in = u.results.frames.len();
                let leave = u.leave.filter(|&(at, _)| self.now_ps() >= at * 1_000_000_000);
                let steps = u.todo.len();
                if leave.is_some() {
                    u.leave = None;
                    elog!(self, "usb host: sending the camera to its loader, in the middle of the video");
                    Self::usb_vendor(u, 3);
                } else {
                    Self::usb_vendor(u, if u.asked_in % 4 == 1 { 0 } else { 4 });
                    if u.beside {
                        let at = u.todo.len();
                        let at = Self::usb_scsi(u, at, &command10(0x28, 0, 8), 4096, None, What::Beside);
                        if u.writable && u.blocks > 64 {
                            let (lba, times) = (u.blocks - 16, u.asked_in as u32 + 3);
                            u.pattern = (0..8 * 512u32).map(|i| (i * times + i / 512) as u8).collect();
                            let pattern = u.pattern.clone();
                            let at = Self::usb_scsi(u, at, &command10(0x2a, lba, 8), 4096, Some(pattern), What::Nothing);
                            Self::usb_scsi(u, at, &command10(0x28, lba, 8), 4096, None, What::BesideBack);
                        }
                    }
                }
                u.inject = u.todo.split_off(steps).into();
            }
            return false;
        }
        let mut jpeg = core::mem::take(&mut u.frame);
        // a host's decoder stops at the end marker: a pad byte may follow
        if let Some(end) = jpeg.windows(2).rposition(|w| w == [0xff, 0xd9]) {
            jpeg.truncate(end + 2);
        }
        let whole = jpeg.starts_with(&[0xff, 0xd8]) && jpeg.ends_with(&[0xff, 0xd9]);
        u.frames_left = if u.frames_left == 0 { wanted } else { u.frames_left };
        u.frames_left -= 1;
        elog!(self, "usb host: frame {width}x{height} of {} bytes{}", jpeg.len(), if whole { "" } else { ", NOT A WHOLE JPEG" });
        u.results.frames.push((width, height, jpeg));
        u.frames_left == 0
    }
}
