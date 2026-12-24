//! The power chip, on a serial bus of its own: control 0x88e0, data 0x88ec (stock 0x0202a8dc, 0x0202a668). A register is read at an even
//! address and written at the next one.
use crate::{spr, time};

fn byte(value: u32) -> Option<u8> {
    spr::write(0x88ec, value);
    time::wait_while(164, || spr::read(0x88e0) & 8 != 0).then(|| spr::read(0x88ec) as u8)
}
fn transfer(address: u32, value: u8) -> Option<u8> {
    if spr::read(0x88e0) & 0x100 != 0 {
        return None;
    }
    spr::set(0x88e0, 0x140);
    let answer = byte(address).and_then(|_| byte(value as u32));
    spr::clear(0x88e0, 0x100);
    answer
}
/// Register 0x40 to 0x5a, even.
pub fn read(register: u32) -> Option<u8> {
    transfer(register, 0)
}
pub fn write(register: u32, value: u8) -> Option<()> {
    transfer(register + 1, value).map(|_| ())
}
/// The bits of `mask` become those of `bits`.
pub fn update(register: u32, mask: u8, bits: u8) -> Option<()> {
    write(register, read(register)? & !mask | bits & mask)
}
