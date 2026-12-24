//! The ways out of a program: the BootROM's USB loader, a reset, power off. The launcher's kernel is a fourth (apx's exit.rs), which uses [`stop`].
use crate::{clock, console, exception, pm, service, spr, time, watchdog};

/// Files closed, the last USB packets sent, every device put away. False, and nothing stopped, if the card could not be closed.
pub fn stop() -> bool {
    if !service::close() {
        return false;
    }
    console::flush();
    time::delay_ms(100);
    service::stop();
    exception::restore();
    true
}

fn detach_usb() {
    spr::clear(0xa004, 0x40);
}

/// To the BootROM's USB loader, which waits for another program. Returns if the card could not be closed.
pub fn to_loader() {
    if !stop() {
        return;
    }
    watchdog::stop();
    detach_usb();
    let start = time::ticks();
    while time::ticks().wrapping_sub(start) < time::ms(100) {}
    // As the stock firmware before it goes there (0x0203c1cc). Bit 14 is only set after a start from the flash.
    spr::clear(0x18, 0x4006);
    spr::clear(0x4800, 0x8000);
    spr::clear(0x9840, 0xc_0005);
    spr::set(0xd804, 8);
    if !clock::restore() {
        watchdog::reset();
    }
    unsafe { jump_to_loader(crate::rt::loader_stack()) }
}
unsafe extern "C" {
    fn jump_to_loader(stack: u32) -> !;
}
// Without the stack from the first cache operation on: all of the RAM written back and dropped, both caches off (the loader runs without, and what
// it starts turns them on), then the loader's entry in the BootROM.
core::arch::global_asm!(
    ".nodelay",
    ".section .text.jump_to_loader, \"ax\"",
    ".global jump_to_loader",
    ".type jump_to_loader, @function",
    "jump_to_loader:",
    "l.movhi r4, 0x0200",
    "l.movhi r10, 0x0240",
    "l.addi r5, r0, 255",
    "1:",
    "l.mtspr r0, r5, 0x181c",
    "l.mtspr r0, r4, 0x180c",
    "l.mtspr r0, r5, 0x181c",
    "l.mtspr r0, r4, 0x1814",
    "l.addi r4, r4, 2048",
    "l.addi r4, r4, 2048",
    "l.sfne r4, r10",
    "l.bf 1b",
    "l.nop",
    "l.addi r6, r0, 0x1800",
    "l.mfspr r7, r6, 0",
    "l.andi r8, r7, 0xfffe",
    "l.mtspr r6, r8, 0",
    "l.addi r6, r0, 0x2000",
    "l.mfspr r7, r6, 0",
    "l.andi r8, r7, 0xfffe",
    "l.mtspr r6, r8, 0",
    "l.ori r1, r3, 0",
    "l.movhi r9, 0x0010",
    "l.ori r9, r9, 0x385c",
    "l.jr r9",
    "l.nop",
);

/// Restarts the camera: the stock firmware, from the flash. Returns if the card could not be closed.
pub fn reboot() {
    if stop() {
        detach_usb();
        spr::clear(0x18, 2);
        clock::restore();
        watchdog::reset()
    }
}

/// Cuts the supply, as the stock firmware does (0x0200ad7c). Whoever calls it has waited for the POWER key to be let go, or the camera starts
/// again. With the USB cable in, the supply may stay: the camera stays dark. Returns if the card could not be closed or the power chip
/// does not answer.
pub fn power_off() {
    let Some(supplies) = pm::read(0x54) else { return };
    if !stop() {
        return;
    }
    watchdog::stop();
    detach_usb();
    spr::clear(0x18, 2);
    clock::restore();
    let _ = pm::write(0x54, supplies & !0x20)
        .and_then(|_| pm::write(0x44, 0x10))
        .and_then(|_| pm::write(0x42, 0xe0))
        .and_then(|_| pm::write(0x40, 0x02));
    loop {
        core::hint::spin_loop();
    }
}
