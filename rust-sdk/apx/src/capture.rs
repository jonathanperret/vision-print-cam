//! Capture side: the SoC's sensor input block (0xb000..0xb1e8), its clock gate (0x8840 bit 27) and interrupt 14's mask bit
//! (0x4800 bit 14), as the stock firmware drives them (the stock routine is named at each function). No pin register here.
//! Interrupt 14 stays masked; the status is polled.
use crate::spr::{clear, read, set, write};
use crate::stock_tables::*;
use crate::{sys, time::ticks};

pub const STATUS_SCALED_DONE: u32 = 0x0000_0002;
pub const STATUS_ERRORS: u32 = 0x000e_0970;

const _: () = assert!(STK39_TYPE == 3 && STK39_CFG8 == 0 && STK39_CFG12 == 0 && STK39_CFG16 == 0 && STK39_CFG20 == 0);
const _: () = assert!(STK39_CFG32 == 2 && STK39_CFG36 == 1 && STK39_CFG40 == 1 && STK39_WIDTH == 640 && STK39_HEIGHT == 480);

static mut USED: bool = false;

pub const REGS: [u32; 17] =
    [0xb000, 0xb004, 0xb008, 0xb00c, 0xb014, 0xb018, 0xb01c, 0xb030, 0xb034, 0xb060, 0xb064, 0xb068, 0xb180, 0xb184, 0xb188, 0x8840, 0x4800];
pub fn snapshot() -> [u32; 17] {
    REGS.map(read)
}

/// Stock 0x0202f40c..0x0202f414: clear 0x8840 bit 27.
#[inline(never)]
pub fn gate_on() {
    unsafe { USED = true };
    clear(0x8840, 0x0800_0000);
}
/// Stock 0x0202feb0(0).
#[inline(never)]
pub fn disable() {
    clear(0xb014, 0x8000_0000);
    clear(0xb000, 1);
    clear(0x4800, 0x4000);
}
/// Stock 0x0202feb0(1), without unmasking interrupt 14 (NOT stock: the bit is cleared, as the SDK's camera.c does).
#[inline(never)]
pub fn enable() {
    set(0xb014, 0x8000_0000);
    set(0xb000, 1);
    clear(0x4800, 0x4000);
}
/// Stock 0x0202f8f4(0).
#[inline(never)]
pub fn scaled_off() {
    clear(0xb018, 0x0004_0000);
    clear(0xb014, 0x0008_0042);
    write(0xb00c, 0x0008_005a);
}

/// Stock 0x0203a528 for the ID 39 config, then 0x0202f370.
#[inline(never)]
pub fn dvp_setup_id39() {
    gate_on();
    write(0xb000, 0);
    clear(0xb000, 6);
    set(0xb000, 4);
    set(0xb000, 2);
    write(0xb01c, ((STK39_HEIGHT << 16).wrapping_add(0xffff_0000)) | (STK39_WIDTH - 1));
    clear(0xb000, 0x300);
    set(0xb000, STK39_CFG32 << 8);
    clear(0xb000, 0xc0);
    clear(0xb000, 0xc00);
    set(0xb000, ((STK39_TYPE - 1) & 3) << 6);
    clear(0xb000, 0x3c00_0000);
    clear(0xb000, 0x03c0_0000);
    clear(0xb000, 8);
    write(0xb014, 0x8002_f818);
}

/// Stock 0x02033f40 -> scaler 0x0202f9d4, whole 640 x 480 picture as the source. Returns whether the parameter latch cleared
/// within about 60 ms.
///
/// # Safety
/// Once [`enable`]d, the capture block writes a picture at these addresses: `pitch * height` bytes of luma, half as many of chroma, on
/// cache line boundaries, that nothing else uses until [`disable`].
pub unsafe fn scaled_start(luma: *mut u8, chroma: *mut u8, width: u32, height: u32, pitch: u32) -> bool {
    unsafe { scaled_window((0, STK39_WIDTH), (0, STK39_HEIGHT), luma, chroma, width, height, pitch) }
}

/// [`scaled_start`] from the columns `x.0..x.1` and lines `y.0..y.1` of the sensor's picture only, as the stock scaler takes a part of
/// it (its digital zoom). The output must not be larger than that part.
///
/// # Safety
/// As [`scaled_start`].
#[inline(never)]
pub unsafe fn scaled_window(x: (u32, u32), y: (u32, u32), luma: *mut u8, chroma: *mut u8, width: u32, height: u32, pitch: u32) -> bool {
    write(0xb030, x.1 << 16 | x.0);
    write(0xb034, y.1 << 16 | y.0);
    set(0xb004, 0x0002_0000);
    write(0xb180, (height << 16) | width);
    write(0xb184, ((x.1 - x.0) << 16) / (width >> 1));
    write(0xb188, ((y.1 - y.0) << 16) / (height >> 1));
    // one by one, not in a loop: every write's register is then a constant in the listing, which check_disasm.py asks for
    macro_rules! filter {
        ($($n:literal)*) => { $(write(0xb18c + 4 * $n, STK_SCALER_FILTER[$n]);)* };
    }
    filter!(0 1 2 3 4 5 6 7 8 9 10 11 12 13 14 15 16 17 18 19 20 21 22 23);
    write(0xb068, pitch);
    set(0xb004, 0x0040_0000);
    set(0xb008, 0x0008_0000);
    clear(0xb018, 0x0002_0000);
    set(0xb018, 0x0020_0000);
    write(0xb060, luma as u32);
    write(0xb064, chroma as u32);
    let mut latched = false;
    let end = ticks().wrapping_add(1966);
    while (ticks().wrapping_sub(end) as i32) < 0 {
        if read(0xb008) & 0x0008_0000 == 0 {
            latched = true;
            break;
        }
        unsafe { sys::apx_maintenance() };
    }
    write(0xb00c, 0x5a);
    set(0xb014, 0x8008_005a);
    set(0xb018, 0x0004_0000);
    latched
}

/// Whether the window last written has been taken by the capture (0xb008 bit 19, cleared at a frame's start).
pub fn latched() -> bool {
    read(0xb008) & 0x0008_0000 == 0
}
/// Changes the part of the sensor's picture that [`scaled_window`] takes, while the capture runs, keeping the output size: the
/// registers stock 0x0202f9d4 writes on each zoom step, in its order, ending with the latch (stock 0x0202fb84). Stock does it at
/// the end of a frame, before it gives the next buffer. Only once [`latched`].
#[inline(never)]
pub fn set_window(x: (u32, u32), y: (u32, u32), width: u32, height: u32) {
    write(0xb030, x.1 << 16 | x.0);
    write(0xb034, y.1 << 16 | y.0);
    set(0xb004, 0x0002_0000);
    write(0xb180, (height << 16) | width);
    write(0xb184, ((x.1 - x.0) << 16) / (width >> 1));
    write(0xb188, ((y.1 - y.0) << 16) / (height >> 1));
    write(0xb068, width);
    set(0xb004, 0x0040_0000);
    set(0xb008, 0x0008_0000);
}

pub fn status() -> u32 {
    read(0xb00c)
}
pub fn armed() -> bool {
    read(0xb018) & 0x0004_0000 != 0
}
#[inline(never)]
pub fn ack(status: u32) {
    write(0xb00c, status);
}
/// Stock 0x0202f8c8, then 0x0202f990.
///
/// # Safety
/// As [`scaled_start`], for buffers of the size given there.
#[inline(never)]
pub unsafe fn rearm(luma: *mut u8, chroma: *mut u8) {
    write(0xb060, luma as u32);
    write(0xb064, chroma as u32);
    if read(0xb018) & 0x0020_0000 != 0 {
        set(0xb018, 0x0004_0000);
    }
}
/// Stock 0x0202efe8..0x0202f00c and 0x0202f110..0x0202f1b8 (without 0x0202d8f4).
#[inline(never)]
pub fn recover(status: u32) {
    if status & 0x10 != 0 {
        clear(0xb000, 0x0c00_0000);
        set(0xb000, 0x0400_0000);
        if read(0xb018) & 0x0004_0000 != 0 {
            clear(0xb018, 0x0004_0000);
            set(0xb018, 0x0004_0000);
        }
    }
    if status & 0x40 != 0 {
        clear(0xb014, 0x40);
        clear(0xb018, 0x0004_0000);
        write(0xb00c, 0x40);
        set(0xb018, 0x0004_0000);
        set(0xb014, 0x40);
    }
}

/// Called by the SDK before power-off or a return to the BootROM loader (a weak empty function otherwise).
#[unsafe(no_mangle)]
pub extern "C" fn apx_camera_shutdown() {
    if unsafe { !USED } {
        return;
    }
    disable();
    scaled_off();
}
