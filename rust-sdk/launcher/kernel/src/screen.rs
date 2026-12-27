//! What the screen says while the kernel brings back who started a program: a box with a text, over whatever the program left there. The panel
//! and its controller stay as the program's driver (../../../jt5295/src/lcd.rs) set them up; this sends one more small picture, as that driver does. In the loader's place (../kernel.ld).
use crate::{WORK, record::Message};
use jt5295::{cache, pmic, spr::fixed, time};

const LUMA: u32 = WORK + 0x2000;
const CHROMA: u32 = WORK + 0x4000;
const WIDTH: u32 = Message::WIDTH as u32;
const HEIGHT: u32 = Message::HEIGHT as u32;
const X: u32 = (320 - WIDTH) / 2;
/// Below the face that a program ends with (../../../apx/src/hold.rs).
const Y: u32 = 196;
const SIZE: u32 = (HEIGHT - 1) << 16 | (WIDTH - 1);

/// One byte to the panel, a command or data.
#[inline(never)]
fn byte(value: u32, data: bool) -> bool {
    if data {
        fixed::set::<0x8010>(4)
    } else {
        fixed::clear::<0x8010>(4)
    }
    // the driver waits for 200 turns of a loop
    for _ in 0..200 {
        unsafe { core::arch::asm!("l.nop", options(nomem, nostack)) };
    }
    fixed::write::<0xa858>(value & 0xff);
    time::wait_while(164, || fixed::read::<0xa804>() & 0x8000_0000 == 0)
}

/// Shows it and switches the light on. False: the screen does not answer.
#[inline(never)]
pub fn show(message: &Message) -> bool {
    for (n, &four) in message.0.iter().enumerate() {
        let shades = [0, 1, 2, 3].map(|n| 24 + 72 * (four >> (2 * n) & 3));
        // SAFETY: free memory, now that the program has ended.
        unsafe { ((LUMA + 4 * n as u32) as *mut [u8; 4]).write(shades) };
    }
    unsafe { core::ptr::write_bytes(CHROMA as *mut u8, 128, (WIDTH * HEIGHT / 2) as usize) };
    cache::clean(LUMA, CHROMA as usize - LUMA as usize + (WIDTH * HEIGHT / 2) as usize);

    fixed::write::<0xc800>(0);
    fixed::write::<0xa800>(0x11);
    let window = |from: u32, length: u32| [from >> 8, from, (from + length - 1) >> 8, from + length - 1];
    let mut good = byte(0x36, false) && byte(0xa0, true); // as the camera is held
    for (command, range) in [(0x2a, window(X, WIDTH)), (0x2b, window(Y, HEIGHT))] {
        good = good && byte(command, false) && range.iter().all(|&b| byte(b, true));
    }
    if !(good && byte(0x2c, false)) {
        return false;
    }
    fixed::set::<0x8010>(4);
    fixed::write::<0xa800>(0);
    fixed::write::<0xa804>(0x0080_9f00);
    fixed::write::<0xc80c>(0);
    fixed::write::<0xc810>(SIZE);
    fixed::write::<0xc820>(SIZE);
    fixed::write::<0xc828>(LUMA);
    fixed::write::<0xc830>(CHROMA);
    fixed::write::<0xc82c>(WIDTH / 4);
    fixed::write::<0xc834>(WIDTH / 4);
    fixed::write::<0xc920>(1 << 16);
    fixed::write::<0xc924>(1 << 16);
    fixed::write::<0xc928>(SIZE);
    fixed::write::<0xc92c>(SIZE);
    fixed::write::<0xc818>(0x52081);
    fixed::write::<0xa840>(WIDTH);
    fixed::write::<0xa844>(HEIGHT);
    fixed::write::<0xa848>(WIDTH - 1);
    fixed::write::<0xa84c>(HEIGHT - 1);
    fixed::write::<0xa854>(WIDTH * HEIGHT * 2 - 1);
    fixed::write::<0xa85c>(0x0210_0008);
    fixed::write::<0xa868>(0);
    fixed::write::<0xa86c>(0);
    fixed::write::<0xa800>(0x11);
    fixed::write::<0xc800>(3);
    fixed::write::<0xa800>(0x13);
    let sent = time::wait_while(time::ms(100), || fixed::read::<0xa804>() & 0x8000_0008 != 0x8000_0008 || fixed::read::<0xc80c>() & 1 == 0);
    // both engines off, as the driver leaves them at a program's end
    fixed::write::<0xa800>(0);
    fixed::write::<0xc800>(0);
    fixed::write::<0xc818>(0);
    fixed::write::<0xc828>(0);
    fixed::write::<0xc830>(0);
    fixed::write::<0xc80c>(0);
    fixed::write::<0xa804>(0x0080_0800);
    fixed::write::<0xa85c>(0);
    sent && pmic::update(0x54, 0x40, 0x40).is_some()
}
