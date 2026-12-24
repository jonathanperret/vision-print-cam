//! The debug link (being written).
use super::Function;
pub struct Link;
pub static LINK: Link = Link;
impl Function for Link {
    fn device(&self) -> &[u8; 18] {
        &[0; 18]
    }
    fn configuration(&self, _high_speed: bool) -> &[u8] {
        &[]
    }
    fn string(&self, _index: u8) -> Option<&str> {
        None
    }
    fn configured(&self, _on: bool) {}
    fn poll(&self) {}
}
