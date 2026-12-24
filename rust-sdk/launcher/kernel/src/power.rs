//! Turning the camera off, as `apx_power_off` does (appotech-sdk/src/power.c): the same writes to the power chip, over the same bus.
//! The bus: 0x0202a8dc, 0x0202a668.
use crate::spr::{Timer, clear, read, set, write};

fn byte(value: u32) -> Option<u32> {
    write::<0x88ec>(value);
    let mut time = Timer::start();
    while read::<0x88e0>() & 8 != 0 {
        if time.ticks() > 164 {
            return None;
        }
    }
    Some(read::<0x88ec>() & 0xff)
}
/// A register is read at an even address and written at the next one.
fn transfer(address: u32, value: u32) -> Option<u32> {
    set::<0x88e0>(0x140);
    let answer = byte(address).and_then(|_| byte(value));
    clear::<0x88e0>(0x100);
    answer
}

/// With the USB cable in, the supply may stay: the camera then stays dark, as after `apx_power_off`.
pub fn off() -> ! {
    let _ = transfer(0x54, 0).and_then(|supplies| {
        transfer(0x55, supplies & !0x20)?;
        transfer(0x45, 0x10)?;
        transfer(0x43, 0xe0)?;
        transfer(0x41, 0x02)
    });
    loop {}
}
