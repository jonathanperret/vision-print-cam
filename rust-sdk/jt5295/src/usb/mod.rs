//! USB. This file is the contract between the core (`core.rs`: the controller, endpoint 0, the bus) and the functions (what the camera is
//! on the bus: `debug.rs`, `disk.rs`, `video.rs`). One function at a time; the debug link unless a program chooses another.
//!
//! No interrupts and no DMA: nothing moves unless the program's loop runs ([`crate::service::main`]) or waits ([`crate::time::delay_ms`]).
//! A function that has to wait itself (for the card) may do so in `poll` and in the requests: the link does not enter it a second time.
pub mod composite;
mod core;
pub mod debug;
pub mod disk;
pub mod video;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Setup {
    /// bmRequestType: bit 7 = data to the computer; bits 5, 6: 0 standard, 1 class, 2 vendor; bits 0..4: 0 device, 1 interface, 2 endpoint.
    pub kind: u8,
    pub request: u8,
    pub value: u16,
    pub index: u16,
    pub length: u16,
}

/// What the camera is on the bus. The debug link's requests as vendor requests (0x40 and 0xc0, request 0xa0) are answered by the core
/// whatever the function (`debug.rs`). The core answers the standard requests from the descriptors, opens the endpoints of the configuration
/// descriptor (alternate setting 0; those of another when it is chosen) and hands the rest over.
///
/// A function is a `static`; its state is in a [`crate::global::Global`], which its `with` must not hold while it calls something that waits.
pub trait Function: Sync {
    fn device(&self) -> &[u8; 18];
    /// The whole configuration descriptor, full speed or high speed.
    fn configuration(&self, high_speed: bool) -> &[u8];
    /// Strings from 1 on (at most 126 characters).
    fn string(&self, index: u8) -> Option<&str>;
    /// The computer chose the configuration (true: the endpoints are open); or the bus was reset, the configuration was dropped or the
    /// function is being replaced (false).
    fn configured(&self, on: bool);
    /// An alternate setting was chosen: its endpoints are open, those of the one before are closed.
    fn interface(&self, _interface: u8, _alternate: u8) {}
    /// The computer cleared this endpoint's halt feature, whether it was stalled or not (Linux closes a bulk webcam so): its packets are dropped.
    fn unstalled(&self, _endpoint: u8) {}
    /// A class or vendor request with data to the computer: the answer's length in `reply` (512 bytes); None stalls. The core cuts the
    /// answer to `setup.length`.
    fn request_in(&self, _setup: &Setup, _reply: &mut [u8]) -> Option<usize> {
        None
    }
    /// A class or vendor request whose data came from the computer (whole, 512 bytes at the most), or one without data. Before the status
    /// stage: false stalls.
    fn request_out(&self, _setup: &Setup, _data: &[u8]) -> bool {
        false
    }
    /// Called by every service of the USB link while configured and awake, after the core's work: moves data with the functions below.
    fn poll(&self);
}

// Endpoints, by address (0x81 = 1 to the computer, 0x01 = 1 from it). One packet at a time; a call for an endpoint that is closed, stalled or
// does not exist does nothing (false, None). 1 is bulk both ways, 2 and 3 bulk to the computer (they share their buffers: the core holds
// one back while the other's packet is under way), 4 isochronous to the computer.
/// Room for a packet? Endpoints 2 and up take two before the first is gone.
pub use self::core::can_send;
/// One packet, up to the endpoint's size (0 bytes too), any alignment. It is copied at once. False if there was no room.
pub use self::core::send;
/// All packets sent have gone out.
pub use self::core::all_sent;
/// Drops the packets that have not gone out. The computer's DATA0/DATA1 count goes on.
pub use self::core::flush;
/// A packet that came: its length. `to` has room for the endpoint's size.
pub use self::core::receive;
/// Stalls the endpoint, or ends that. The computer ends it too ([`Function::unstalled`]).
pub use self::core::stall;
pub use self::core::stalled;
/// The endpoint's packet size as opened (0: closed).
pub use self::core::packet_size;
pub use self::core::high_speed;
/// The computer has configured the camera and is not asleep.
pub use self::core::connected;
/// Leaves the bus if on it, stays off it 0.4 s (served, not waited for), and comes back as `function`. Starts the controller the first time.
pub use self::core::become_function;
/// Whether `function` is what the camera is, or is about to be.
pub use self::core::is;
/// Serves only the link: for a program that must not have anything else served just now. The services above do it otherwise.
pub use self::core::poll;
/// For a panic handler, before it goes on serving the link: the panic may have come out of the link's own service.
pub use self::core::after_panic;

/// The debug link, at the program's start and when another function is over.
pub fn start() {
    become_function(&debug::LINK)
}
