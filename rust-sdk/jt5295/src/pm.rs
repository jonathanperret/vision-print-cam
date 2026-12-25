//! The power chip, on a serial bus of its own: control 0x88e0, data 0x88ec (stock 0x0202a668, 0x0202a6b8). A register is read at an even
//! address and written at the next one; other commands reach its clock and its memory.
use crate::{
    adc,
    spr::{self, fixed},
    time,
};

const CONTROL: u32 = 0x88e0;
const DATA: u32 = 0x88ec;

fn byte(value: u8) -> Option<u8> {
    fixed::write::<DATA>(value as u32);
    let start = time::ticks();
    while spr::read(CONTROL) & 8 != 0 {
        if time::ticks().wrapping_sub(start) > 164 {
            return None;
        }
    }
    Some(spr::read(DATA) as u8)
}
/// Sends the bytes of `send`, then fills `answer` (stock 0x0202a8dc, 0x0202a854). `None` if the chip stays busy.
pub fn command(send: &[u8], answer: &mut [u8]) -> Option<()> {
    if spr::read(CONTROL) & 0x100 != 0 {
        return None;
    }
    fixed::set::<CONTROL>(0x140);
    let done = send.iter().try_for_each(|&b| byte(b).map(|_| ())).and_then(|()| {
        answer.iter_mut().try_for_each(|b| {
            *b = byte(0)?;
            Some(())
        })
    });
    fixed::clear::<CONTROL>(0x100);
    done
}
/// Register 0x40 to 0x5a, even.
pub fn read(register: u32) -> Option<u8> {
    let mut value = [0];
    command(&[register as u8], &mut value)?;
    Some(value[0])
}
pub fn write(register: u32, value: u8) -> Option<()> {
    command(&[register as u8 + 1, value], &mut [])
}
/// The bits of `mask` become those of `bits`.
pub fn update(register: u32, mask: u8, bits: u8) -> Option<()> {
    write(register, read(register)? & !mask | bits & mask)
}

/// Whether the camera keeps itself on and its devices have their supplies: so after the stock firmware, not after a start from the flash.
pub fn supplies_on() -> Option<bool> {
    spr::set(CONTROL, 0x40);
    Some(read(0x40)? & 0x16 == 0x16 && read(0x58)? & 8 != 0)
}
/// Keeps the camera on and gives its devices their supplies. Every program's start calls it ([`crate::cold`]) if it is needed: from RAM, the
/// stock firmware has done it, and this finds so and writes nothing. In the order of the stock start (0x0202ad48, 0x0202af3c, 0x0202a964).
/// Without it the camera turns off when POWER is let go.
pub fn enable_supplies() -> Option<()> {
    if supplies_on()? {
        return Some(());
    }
    write(0x40, 0x06)?;
    write(0x42, 0xe0)?;
    write(0x44, 0x00)?;
    update(0x58, 0x08, 0x08)?;
    update(0x40, 0x10, 0x10)?;
    write(0x5a, 0x08)?;
    spr::clear(0x8840, 1 << 17);
    spr::write(CONTROL, 0x240);
    spr::write(0x88e4, 7);
    update(0x42, 0xe0, 0xe0)?;
    write(0x54, 0x01)?; // 0x0202a9d0..0x0202a9f0, at a power-on; bit 0 is not known, bit 6 is the screen's light
    update(0x54, 0x20, 0x20) // 0x0202b130, at the opening of the battery driver
}

/// Whether something supplies the camera from outside: the USB cable (stock 0x0202aef4).
pub fn external_power() -> bool {
    spr::read(CONTROL) & 1 << 21 != 0
}

/// Cuts the supply, given what [`read`] says of register 0x54: the registers, values and order of the stock firmware (0x0200c828..0x0200c83c).
/// With the USB cable in, the supply may stay, and the program go on: then the camera stays dark until [`wait_dark`] sees a reason to restart it.
pub fn cut(supplies: u8) -> ! {
    let off = || {
        write(0x54, supplies & !0x20)?;
        write(0x44, 0x10)?;
        write(0x42, 0xe0)?;
        write(0x40, 0x02)
    };
    let _ = off();
    wait_dark(off)
}

/// The camera looks off, but the program still runs. Restarts it when the cable is plugged in again, or when POWER is pressed again; never
/// because the cable is there. The stock firmware only waits here (0x0200c870), its watchdog still on.
fn wait_dark(off: impl Fn() -> Option<()>) -> ! {
    const PERIOD: u32 = time::ms(10);
    // Readings in a row that count: 0.5 s without the cable or without a key, 0.1 s with the cable back or with POWER down.
    const GONE: u32 = 50;
    const BACK: u32 = 10;
    let (mut unplugged, mut released) = (false, false);
    let (mut cable, mut key, mut between) = (0, 0, 0);
    loop {
        let start = time::ticks();
        while time::ticks().wrapping_sub(start) < PERIOD {
            core::hint::spin_loop();
        }
        cable = if external_power() == unplugged { cable + 1 } else { 0 };
        if !unplugged && cable >= GONE {
            (unplugged, cable) = (true, 0);
            let _ = off(); // nothing holds the supply any more
        }
        // Without its supply the ladder could sink to a low reading by itself: POWER counts only straight after readings without a key,
        // with two at most in between.
        let value = adc::once(LADDER);
        let wanted = value.is_some_and(|v| if released { v <= POWER } else { v >= NO_KEY });
        key = if wanted { key + 1 } else { 0 };
        if !released {
            released = key >= GONE;
            key = if released { 0 } else { key };
        } else {
            between = if wanted || value.is_some_and(|v| v >= NO_KEY) { 0 } else { between + 1 };
            released = between <= 2;
        }
        if unplugged && cable >= BACK || released && key >= BACK {
            crate::watchdog::reset()
        }
    }
}
/// The key ladder's channel, and what it reads with POWER down and with no key ([`crate::keys`]).
const LADDER: u32 = 3;
const POWER: u16 = 44;
const NO_KEY: u16 = 1000;
