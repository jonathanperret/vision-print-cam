//! The memory card's controller. (to be written: sd agent)
//! The contract that `fat` users and `usb::disk` count on; bodies are the sd agent's.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Error {
    NoCard,
    /// It stopped answering, or a transfer failed after retries.
    Io,
    /// Out of the card, or not whole sectors.
    Range,
}
/// Starts the controller and the card; the number of sectors. Again after a removal.
pub fn start() -> Result<u32, Error> {
    Err(Error::NoCard)
}
/// 0 when there is no card started.
pub fn sectors() -> u32 {
    0
}
/// Whole sectors of 512 bytes, any alignment of `to` (a buffer aligned to 16 bytes is the fast way).
pub fn read(_sector: u32, _to: &mut [u8]) -> Result<(), Error> {
    Err(Error::NoCard)
}
pub fn write(_sector: u32, _from: &[u8]) -> Result<(), Error> {
    Err(Error::NoCard)
}
/// Returns when the card has programmed everything written.
pub fn sync() -> Result<(), Error> {
    Err(Error::NoCard)
}
/// The controller off, the pins as they were.
pub fn stop() {}
