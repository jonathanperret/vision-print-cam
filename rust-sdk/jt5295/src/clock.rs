//! The CPU's clock, PLL1: 96 MHz as the BootROM's USB loader leaves it, 144 MHz as the stock firmware runs. The change is made by one
//! instruction cache line that waits in itself, since the RAM does not answer meanwhile. The checks of the built file look for those two
//! blocks, `clock_up_critical` and `clock_down_critical`: 28 bytes, aligned to 32.
//!
//! Ported from `clock.c` and `clock_pair.S` of matu6968's [appotech-sdk](https://github.com/matu6968/appotech-sdk): MIT licence, ../../LICENSE-appotech-sdk.
use crate::spr;

pub const CPU_HZ: u32 = 144_000_000;
/// After [`faster`].
pub const FASTER_HZ: u32 = 192_000_000;

core::arch::global_asm!(
    ".nodelay",
    ".section .text.clock_pair, \"ax\"",
    ".macro clock_change name, critical, high, low, control",
    ".global \\name, \\critical",
    ".type \\name, @function",
    "\\name:",
    "l.movhi r5, \\high",
    "l.ori r5, r5, \\low",
    "l.addi r6, r0, \\control",
    ".balignl 32, 0x15000000",
    "\\critical:",
    "l.mtspr r0, r5, 0x885c",
    "l.mtspr r0, r6, 0x8858",
    "l.addi r4, r0, 500",
    "l.addi r4, r4, -1",
    "l.sfnei r4, 0",
    "l.bf .-8",
    "l.nop",
    "l.jr r9",
    "l.nop",
    ".size \\name, .-\\name",
    ".endm",
    "clock_change clock_apply_144, clock_up_critical, 0x112a, 0x8800, 0x1123",
    "clock_change clock_apply_96, clock_down_critical, 0x0b71, 0xb000, 0x1623",
    ".balignl 32, 0x15000000",
    // by itself, so that only a program that asks for it has it
    ".section .text.clock_faster, \"ax\"",
    "clock_change clock_apply_192, clock_faster_critical, 0x16e3, 0x6000, 0x1123",
    ".balignl 32, 0x15000000",
);
unsafe extern "C" {
    fn clock_apply_144();
    fn clock_apply_96();
    fn clock_apply_192();
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Pll {
    Mhz96,
    Mhz144,
    Mhz192,
    Other,
}
pub fn pll() -> Pll {
    match (spr::read(0x8858), spr::read(0x885c)) {
        (0x1623, 0x0b71_b000) => Pll::Mhz96,
        (0x1123, 0x112a_8800) => Pll::Mhz144,
        (0x1123, 0x16e3_6000) => Pll::Mhz192,
        _ => Pll::Other,
    }
}

/// Goes to 144 MHz. False if the clock is in neither of the states known.
pub(crate) fn start() -> bool {
    if spr::read(0x9808) != 0x3fff || !counter_on() {
        return false;
    }
    match pll() {
        Pll::Mhz144 => true,
        // a program that asked for it ended in a crash, and the register outlived the restart
        Pll::Mhz192 => {
            normal();
            true
        }
        Pll::Mhz96 => {
            // The loader's USB link is still up. Changing the PLL under it left the USB core unable to send in 9 starts of 100 (0 of 60 with this).
            spr::clear(0xa004, 0x40);
            unsafe { clock_apply_144() };
            pll() == Pll::Mhz144
        }
        Pll::Other => false,
    }
}

/// The CPU's clock now, which the peripherals' dividers count from.
pub fn hz() -> u32 {
    if pll() == Pll::Mhz192 { FASTER_HZ } else { CPU_HZ }
}
/// Goes to 192 MHz, beyond what the stock firmware uses, until the program ends: [`crate::end`] goes back. Before USB and every other device is started, since
/// each takes its divider from [`hz`] then. False, and nothing changed, if USB runs or the clock is not at 144 MHz.
/// Not with `apx`'s printer, whose delays are loops counted for 144 MHz.
pub fn faster() -> bool {
    if spr::read(0xa004) & 0x40 != 0 || pll() != Pll::Mhz144 {
        return false;
    }
    unsafe { clock_apply_192() };
    true
}
/// Back to 144 MHz after [`faster`], once every device is put away and USB is off the bus.
pub(crate) fn normal() {
    if pll() == Pll::Mhz192 {
        unsafe { clock_apply_144() };
    }
}
/// The 32768 Hz counter's control. The BootROM leaves 0x701 when it starts the flash, and the register takes a write only some time after
/// power-on: written until it reads back.
fn counter_on() -> bool {
    for _ in 0..768 {
        match spr::read(0x9800) {
            0x721 => return true,
            0x701 => spr::write(0x9800, 0x721),
            _ => return false,
        }
        let start = spr::read(0x9804);
        while spr::read(0x9800) != 0x721 && spr::read(0x9804).wrapping_sub(start) & 0x3fff < 131 {}
        crate::watchdog::poll();
    }
    spr::read(0x9800) == 0x721
}
/// Back to 96 MHz, for the BootROM and for the launcher. False if the clock is not as we set it.
pub fn restore() -> bool {
    if matches!(pll(), Pll::Mhz144 | Pll::Mhz192) {
        unsafe { clock_apply_96() };
    }
    spr::read(0x8858) == 0x1623
}
