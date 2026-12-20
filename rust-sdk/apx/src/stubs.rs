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
