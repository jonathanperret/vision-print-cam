//! The volume of the camera application's settings, for the other programs. The application keeps it in the flash ([`jt5295::saved`]), or on the card of a
//! camera whose flash is not ours.
use crate::card::Card;
pub use jt5295::saved::VOLUME_MAX as MAX;
use jt5295::saved::{Record, volume};

/// The settings' file: `name=value` lines, the volume being `volume=`, 0 to [`MAX`].
pub const PATH: &str = "/CAMERA.CFG";

/// In percent, as the speaker takes it. None: neither the flash nor the card has one.
pub fn on(card: &Card) -> Option<u32> {
    Record::read().and_then(|r| r.volume()).or_else(|| volume(core::str::from_utf8(&card.read(PATH).ok()?).ok()?))
}
