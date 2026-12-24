//! USB. This file is the contract between the core (`core.rs`: the controller, endpoint 0, the bus) and the functions (what the camera is
//! on the bus: `debug.rs`, `disk.rs`, `video.rs`). One function at a time. (bodies to be written: usb agent)

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Setup {
    pub kind: u8,
    pub request: u8,
    pub value: u16,
    pub index: u16,
    pub length: u16,
}

/// What the camera is on the bus. The core answers the standard requests from the descriptors, opens the endpoints of the configuration
/// descriptor (alternate setting 0; those of another when it is chosen) and hands the rest over.
pub trait Function {
    fn device(&self) -> &[u8; 18];
    /// The whole configuration descriptor, full speed or high speed.
    fn configuration(&self, high_speed: bool) -> &[u8];
    /// Strings from 1 on.
    fn string(&self, index: u8) -> Option<&str>;
    /// The computer chose the configuration (true); or the bus was reset, or the cable went (false).
    fn configured(&mut self, on: bool);
    /// An alternate setting was chosen: its endpoints are open, those of the one before are closed.
    fn interface(&mut self, _interface: u8, _alternate: u8) {}
    /// A class or vendor request with data to the computer, or none: the answer's length in `reply` (512 bytes); None stalls.
    fn request_in(&mut self, _setup: &Setup, _reply: &mut [u8]) -> Option<usize> {
        None
    }
    /// A class or vendor request whose data came from the computer (or that has none in that direction). False stalls.
    fn request_out(&mut self, _setup: &Setup, _data: &[u8]) -> bool {
        false
    }
    /// Called by every service of the USB link, after the core's work: moves data with the functions below.
    fn poll(&mut self);
}

// Endpoints, by address (0x81 = 1 to the computer, 0x01 = 1 from it). One packet at a time.
/// Room for a packet?
pub fn can_send(_endpoint: u8) -> bool {
    false
}
/// One packet, up to the endpoint's size (0 bytes too). False if there was no room.
pub fn send(_endpoint: u8, _packet: &[u8]) -> bool {
    false
}
/// A packet that came: its length. `to` has room for the endpoint's size.
pub fn receive(_endpoint: u8, _to: &mut [u8]) -> Option<usize> {
    None
}
pub fn stall(_endpoint: u8, _on: bool) {}
pub fn stalled(_endpoint: u8) -> bool {
    false
}
/// The endpoint's packet size as opened (0: closed).
pub fn packet_size(_endpoint: u8) -> usize {
    0
}
pub fn high_speed() -> bool {
    false
}
/// The computer has configured the camera and is not asleep.
pub fn connected() -> bool {
    false
}
/// Leaves the bus if on it, stays off it 0.4 s (served, not waited for, if the caller polls), and comes back as `function`.
pub fn become_function(_function: &'static mut dyn Function) {}
