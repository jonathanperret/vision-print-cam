//! The USB controller (being written).
use super::Function;
pub fn can_send(_endpoint: u8) -> bool {
    false
}
pub fn send(_endpoint: u8, _packet: &[u8]) -> bool {
    false
}
pub fn all_sent(_endpoint: u8) -> bool {
    true
}
pub fn flush(_endpoint: u8) {}
pub fn receive(_endpoint: u8, _to: &mut [u8]) -> Option<usize> {
    None
}
pub fn stall(_endpoint: u8, _on: bool) {}
pub fn stalled(_endpoint: u8) -> bool {
    false
}
pub fn packet_size(_endpoint: u8) -> usize {
    0
}
pub fn high_speed() -> bool {
    false
}
pub fn connected() -> bool {
    false
}
pub fn become_function(_function: &'static dyn Function) {}
