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

// compiler_builtins' __bswapsi2 and __bswapdi2 call themselves on this target (GCC turns their byte swapping back into the call), so
// any u32::from_be_bytes or swap_bytes recursed until the stack ran out. These strong symbols replace its weak ones.
core::arch::global_asm!(
    ".pushsection .text.__bswapsi2,\"ax\",@progbits",
    ".global __bswapsi2",
    ".type __bswapsi2,@function",
    "__bswapsi2:",
    "l.slli r11,r3,24",
    "l.srli r13,r3,24",
    "l.or r11,r11,r13",
    "l.andi r13,r3,0xff00",
    "l.slli r13,r13,8",
    "l.or r11,r11,r13",
    "l.srli r13,r3,8",
    "l.andi r13,r13,0xff00",
    "l.or r11,r11,r13",
    "l.jr r9",
    "l.nop",
    ".size __bswapsi2, . - __bswapsi2",
    ".popsection",
    ".pushsection .text.__bswapdi2,\"ax\",@progbits",
    ".global __bswapdi2",
    ".type __bswapdi2,@function",
    "__bswapdi2:",
    "l.addi r1,r1,-12",
    "l.sw 0(r1),r9",
    "l.sw 4(r1),r3",
    "l.or r3,r4,r4",
    "l.jal __bswapsi2",
    "l.nop",
    "l.sw 8(r1),r11",
    "l.lwz r3,4(r1)",
    "l.jal __bswapsi2",
    "l.nop",
    "l.or r12,r11,r11",
    "l.lwz r11,8(r1)",
    "l.lwz r9,0(r1)",
    "l.addi r1,r1,12",
    "l.jr r9",
    "l.nop",
    ".size __bswapdi2, . - __bswapdi2",
    ".popsection",
);
