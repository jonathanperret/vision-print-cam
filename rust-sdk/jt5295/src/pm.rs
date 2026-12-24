//! The power chip, on a serial bus of its own: control 0x88e0, data 0x88ec (stock 0x0202a8dc, 0x0202a668). A register is read at an even
//! address and written at the next one.
use crate::{spr::{self, fixed}, time};

fn byte(value: u32) -> Option<u8> {
    fixed::write::<0x88ec>(value);
    let start = time::ticks();
    while spr::read(0x88e0) & 8 != 0 {
        if time::ticks().wrapping_sub(start) > 164 {
            return None;
        }
    }
    Some(spr::read(0x88ec) as u8)
}
fn transfer(address: u32, value: u8) -> Option<u8> {
    if spr::read(0x88e0) & 0x100 != 0 {
        return None;
    }
    fixed::set::<0x88e0>(0x140);
    let answer = byte(address).and_then(|_| byte(value as u32));
    fixed::clear::<0x88e0>(0x100);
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
/// Cuts the supply, as the stock firmware does (0x0200ad7c), given what [`read`] says of register 0x54. With the USB cable in, it may stay: the camera
/// stays dark.
pub fn cut(supplies: u8) -> ! {
    let _ = write(0x54, supplies & !0x20)
        .and_then(|_| write(0x44, 0x10))
        .and_then(|_| write(0x42, 0xe0))
        .and_then(|_| write(0x40, 0x02));
    loop {
        core::hint::spin_loop();
    }
}
