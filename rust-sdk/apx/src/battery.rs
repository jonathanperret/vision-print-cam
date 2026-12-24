//! The battery: its voltage, a level from it, and whether external power is there. Feature `battery`. Emulator only so far.
//!
//! [`crate::service`] keeps measuring once [`start`] has been called; the first value takes about a second.
pub use jt5295::battery::{Battery, FULL, read, start};
