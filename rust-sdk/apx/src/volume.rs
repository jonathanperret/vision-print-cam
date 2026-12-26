//! The volume of the camera application's settings, for the other programs. The application writes it to the card.
use crate::card::Card;

/// The settings' file: `name=value` lines, the volume being `volume=`, 0 to [`MAX`].
pub const PATH: &str = "/CAMERA.CFG";
pub const MAX: u8 = 7;

/// In percent, as the speaker takes it. None: the card has no such file, or no volume in it.
pub fn on(card: &Card) -> Option<u32> {
    parse(core::str::from_utf8(&card.read(PATH).ok()?).ok()?)
}
fn parse(text: &str) -> Option<u32> {
    let value = text.lines().filter_map(|l| l.trim().strip_prefix("volume=")).last()?;
    value.parse::<u8>().ok().filter(|&n| n <= MAX).map(|n| n as u32 * 100 / MAX as u32)
}
