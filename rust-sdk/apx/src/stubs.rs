//! The SDK's runtime.c names four functions that only a boot from the SPI flash reaches (`apx_boot_context[4] == 'SPIB'`, which a
//! RAM launch never sets). Their real definitions are in the flash and battery drivers, which a RAM image does not link: the flash
//! driver can erase and program, and must stay out. Reaching one would be a bug, so it panics.
#[unsafe(no_mangle)]
pub extern "C" fn apx_spi_boot_prepare() {}
#[unsafe(no_mangle)]
pub extern "C" fn apx_spi_boot_recovery() {}
#[unsafe(no_mangle)]
pub extern "C" fn apx_battery_probe(_n: u32) {}
#[unsafe(no_mangle)]
pub extern "C" fn apx_spi_boot_fail(id: u32, arg: u32) -> ! {
    panic!("apx_spi_boot_fail({id}, {arg}) reached in a RAM image");
}

// The byte swaps of compiler_builtins, as this compiler builds them, call themselves until the stack is gone (seen in TinyUSB's
// mass-storage code; `u32::from_be_bytes` and `swap_bytes` call the same). These take their place.
core::arch::global_asm!(
    ".section .text.apx_bswap, \"ax\"",
    ".global __bswapsi2",
    ".type __bswapsi2, @function",
    ".global __bswapdi2",
    ".type __bswapdi2, @function",
    // a 64-bit value in r3, r4, the answer in r11, r12: each word swapped, and the words exchanged
    "__bswapdi2:",
    "l.ori r6, r3, 0",
    "l.ori r3, r4, 0",
    "l.ori r7, r9, 0",
    "l.jal __bswapsi2",
    "l.nop",
    "l.ori r12, r11, 0",
    "l.ori r3, r6, 0",
    "l.jal __bswapsi2",
    "l.nop",
    "l.ori r8, r11, 0",
    "l.ori r11, r12, 0",
    "l.ori r12, r8, 0",
    "l.jr r7",
    "l.nop",
    "__bswapsi2:",
    "l.srli r11, r3, 24",
    "l.srli r4, r3, 8",
    "l.andi r4, r4, 0xff00",
    "l.or r11, r11, r4",
    "l.andi r4, r3, 0xff00",
    "l.slli r4, r4, 8",
    "l.or r11, r11, r4",
    "l.slli r4, r3, 24",
    "l.or r11, r11, r4",
    "l.jr r9",
    "l.nop",
);
