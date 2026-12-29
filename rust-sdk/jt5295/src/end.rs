//! The ways out of a program: the BootROM's USB loader, a reset, power off. The launcher's kernel is a fourth (apx's exit.rs), which uses [`stop`].
//!
//! Ported from `runtime.c` of matu6968's [appotech-sdk](https://github.com/matu6968/appotech-sdk) (the way back to the loader): MIT licence, ../../LICENSE-appotech-sdk.
use crate::{clock, console, exception, pmic, service, spr, time, watchdog};

/// Files closed, the last USB packets sent, every device put away. False, and nothing stopped, if the card could not be closed.
pub fn stop() -> bool {
    if !service::close() {
        return false;
    }
    console::flush();
    time::delay_ms(100);
    service::stop();
    clock::normal();
    exception::restore();
    true
}

/// [`stop`] for a program that has neither opened a file nor started USB: at once.
pub fn stop_at_once() {
    console::flush();
    service::stop();
    clock::normal();
    exception::restore();
}

fn detach_usb() {
    spr::clear(0xa004, 0x40);
}

/// To the BootROM's USB loader, which waits for another program. Returns if the card could not be closed.
#[cfg(feature = "rt")]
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
    unsafe { jump_to_loader(rom_stack(crate::rt::loader_stack())) }
}

/// Where the stock bootstrap keeps the BootROM's stack while a program of the flash runs: the pointer, then the rest of its 256-byte page
/// (bootstrap 0x340, flash 0x540). The bootstrap puts the page back and takes that stack again when the program returns (0x384), which is how
/// the stock firmware gets to the loader.
#[cfg(feature = "rt")]
const KEPT_ROM_STACK: *const u32 = 0x1e6c as _;
/// The stack the BootROM's reset code starts with (0x104864). Its variables are from 0x4f74 on.
#[cfg(feature = "rt")]
const ROM_STACK_TOP: u32 = 0x4f6c;

/// The stack for the loader: it must be in the on-chip RAM. The loader changes the clock at once, counting its waits in words of its stack
/// (0x1044d8), and the PSRAM does not answer during a change of clock (clock.rs). After a start from RAM `given` is the loader's own. After
/// a start from the flash it is the bootstrap's, at the top of the PSRAM, and the loader did not come up from there (camera, 2026-12-25:
/// nothing on USB for six seconds, then a restart): the BootROM's own is taken back, as the bootstrap does.
#[cfg(feature = "rt")]
fn rom_stack(given: u32) -> u32 {
    let good = |stack: u32| (0x4000..=ROM_STACK_TOP).contains(&stack) && stack & 3 == 0;
    if good(given) {
        return given;
    }
    // SAFETY: on-chip RAM, which is always there; the bootstrap's own variables, read only.
    let kept = unsafe { KEPT_ROM_STACK.read_volatile() };
    // the bootstrap has pushed its return address there: the stack as it was is one word up
    if !good(kept) || !good(kept + 4) {
        return ROM_STACK_TOP;
    }
    let page = (kept & !0xff) as *mut u32;
    for word in 0..64 {
        // SAFETY: the BootROM's stack page, which nothing of ours uses, and the bootstrap's copy of it.
        unsafe { page.add(word).write_volatile(KEPT_ROM_STACK.add(word).read_volatile()) };
    }
    kept + 4
}
#[cfg(feature = "rt")]
unsafe extern "C" {
    fn jump_to_loader(stack: u32) -> !;
}
#[cfg(feature = "rt")]
// Without the stack from the first cache operation on: all of the RAM written back and invalidated, both caches off (the loader runs without, and what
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

/// Cuts the supply, as the stock firmware does (0x0200c7b4). Whoever calls it has waited for the POWER key to be let go, or the camera starts
/// again. With the USB cable in, the supply may stay: the camera stays dark. Returns if the card could not be closed or the PMIC
/// does not answer.
pub fn power_off() {
    let Some(supplies) = pmic::read(0x54) else { return };
    if !stop() {
        return;
    }
    watchdog::stop();
    detach_usb();
    spr::clear(0x18, 2);
    clock::restore();
    pmic::cut(supplies)
}
