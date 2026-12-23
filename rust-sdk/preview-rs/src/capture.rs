//! Capture side: the SoC's sensor input block (0xb000..0xb1e8), its clock gate (0x8840 bit 27) and interrupt 14's mask bit
//! (0x4800 bit 14), as `c-programs/preview/capture_stock.c` (which names the stock routine behind every write). No pin register here.
//! Interrupt 14 stays masked; the status is polled.
use crate::hw::{self, clear, read, set, write};
use crate::tables::*;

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
pub fn gate_on() {
    unsafe { USED = true };
    clear(0x8840, 0x0800_0000);
}
/// Stock 0x0202feb0(0).
pub fn disable() {
    clear(0xb014, 0x8000_0000);
    clear(0xb000, 1);
    clear(0x4800, 0x4000);
}
/// Stock 0x0202feb0(1), without unmasking interrupt 14 (NOT stock: the bit is cleared, as the SDK's camera.c does).
pub fn enable() {
    set(0xb014, 0x8000_0000);
    set(0xb000, 1);
    clear(0x4800, 0x4000);
}
/// Stock 0x0202f8f4(0).
pub fn scaled_off() {
    clear(0xb018, 0x0004_0000);
    clear(0xb014, 0x0008_0042);
    write(0xb00c, 0x0008_005a);
}

/// Stock 0x0203a528 for the ID 39 config, then 0x0202f370.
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
pub fn scaled_start(luma: *mut u8, chroma: *mut u8, width: u32, height: u32, pitch: u32) -> bool {
    write(0xb030, STK39_WIDTH << 16);
    write(0xb034, STK39_HEIGHT << 16);
    set(0xb004, 0x0002_0000);
    write(0xb180, (height << 16) | width);
    write(0xb184, (STK39_WIDTH << 16) / (width >> 1));
    write(0xb188, (STK39_HEIGHT << 16) / (height >> 1));
    for (n, w) in STK_SCALER_FILTER.iter().enumerate() {
        write(0xb18c + 4 * n as u32, *w);
    }
    write(0xb068, pitch);
    set(0xb004, 0x0040_0000);
    set(0xb008, 0x0008_0000);
    clear(0xb018, 0x0002_0000);
    set(0xb018, 0x0020_0000);
    write(0xb060, luma as u32);
    write(0xb064, chroma as u32);
    let mut latched = false;
    let end = hw::ticks().wrapping_add(1966);
    while !hw::expired(end) {
        if read(0xb008) & 0x0008_0000 == 0 {
            latched = true;
            break;
        }
        hw::maintenance();
    }
    write(0xb00c, 0x5a);
    set(0xb014, 0x8008_005a);
    set(0xb018, 0x0004_0000);
    latched
}

pub fn status() -> u32 {
    read(0xb00c)
}
pub fn armed() -> bool {
    read(0xb018) & 0x0004_0000 != 0
}
pub fn ack(status: u32) {
    write(0xb00c, status);
}
/// Stock 0x0202f8c8, then 0x0202f990.
pub fn rearm(luma: *mut u8, chroma: *mut u8) {
    write(0xb060, luma as u32);
    write(0xb064, chroma as u32);
    if read(0xb018) & 0x0020_0000 != 0 {
        set(0xb018, 0x0004_0000);
    }
}
/// Stock 0x0202efe8..0x0202f00c and 0x0202f110..0x0202f1b8 (without 0x0202d8f4).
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
