//! The webcam with its microphone, and a disk, at once: 1908:3316. The functions of `video.rs` and `disk.rs` as they are, under one configuration:
//! the webcam's interfaces keep their numbers, the disk's comes after them. Endpoints 2 and 4 are the webcam's, 1 the disk's.
use super::disk::{self, DISK, Medium};
use super::video::{self, CAMERA};
use super::{Function, Setup};

const DISK_INTERFACE: u8 = 4;
/// The disk's own part of its configuration: the interface and its two endpoints.
const DISK_PART: usize = 9 + 7 + 7;
const LENGTH: usize = video::LENGTH + DISK_PART;

const fn configuration(camera: &[u8; video::LENGTH], disk: &[u8; 32]) -> [u8; LENGTH] {
    let mut out = [0; LENGTH];
    let mut i = 0;
    while i < LENGTH {
        out[i] = if i < video::LENGTH { camera[i] } else { disk[i - video::LENGTH + 9] };
        i += 1;
    }
    let [low, high] = (LENGTH as u16).to_le_bytes();
    (out[2], out[3], out[4]) = (low, high, DISK_INTERFACE + 1);
    out[video::LENGTH + 2] = DISK_INTERFACE;
    out
}
static CONFIGURATIONS: [[u8; LENGTH]; 2] =
    [configuration(&video::configuration(64, 1), &disk::configuration(64)), configuration(&video::configuration(512, 4), &disk::configuration(512))];
static DEVICE: [u8; 18] = [18, 1, 0, 2, 0xef, 2, 1, 64, 0x08, 0x19, 0x16, 0x33, 0, 1, 1, 2, 0, 1];

pub struct Composite;
pub static COMPOSITE: Composite = Composite;

/// Whose a class request is.
fn owner(setup: &Setup) -> &'static dyn Function {
    let disk = match setup.kind & 31 {
        2 => setup.index & 15 == 1,
        _ => setup.index as u8 == DISK_INTERFACE,
    };
    if disk { &DISK } else { &CAMERA }
}

impl Function for Composite {
    fn device(&self) -> &[u8; 18] {
        &DEVICE
    }
    fn configuration(&self, high_speed: bool) -> &[u8] {
        &CONFIGURATIONS[high_speed as usize]
    }
    fn string(&self, index: u8) -> Option<&str> {
        if index == 2 { Some("JT5295 SDK Camera and Disk") } else { CAMERA.string(index) }
    }
    fn configured(&self, on: bool) {
        CAMERA.configured(on);
        DISK.configured(on)
    }
    fn interface(&self, interface: u8, alternate: u8) {
        if interface == DISK_INTERFACE { DISK.interface(interface, alternate) } else { CAMERA.interface(interface, alternate) }
    }
    fn unstalled(&self, endpoint: u8) {
        if endpoint & 15 == 1 { DISK.unstalled(endpoint) } else { CAMERA.unstalled(endpoint) }
    }
    fn request_in(&self, setup: &Setup, reply: &mut [u8]) -> Option<usize> {
        owner(setup).request_in(setup, reply)
    }
    fn request_out(&self, setup: &Setup, data: &[u8]) -> bool {
        owner(setup).request_out(setup, data)
    }
    /// The sound first: it has a packet a millisecond, and the others wait without harm.
    fn poll(&self) {
        CAMERA.poll();
        DISK.poll()
    }
}

/// The camera becomes a webcam and a disk, until another function.
pub fn start(medium: &'static dyn Medium) {
    video::prepare();
    disk::prepare(medium);
    super::become_function(&COMPOSITE)
}
pub fn running() -> bool {
    super::is(&COMPOSITE)
}
