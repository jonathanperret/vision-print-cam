/* The SDK's runtime.c names four functions that only an SPI (flash) boot reaches: apx_boot_context[4] == 'SPIB', which a RAM launch
 * never sets (startup.S: _start stores 0). Their real definitions live in spi_boot.c, spi.c and battery.c, which this image does not
 * build: spi.c is the flash driver (erase and program) and must not be in the image; battery.c writes 0x8868 bit 15.
 * So they are defined here, empty. If one were ever reached it would be a bug: say so and stay on the debug link. */
#include <stdint.h>
#include <stdio.h>
#include <appotech/debug.h>

void apx_spi_boot_prepare(void) {}
void apx_spi_boot_recovery(void) {}
void apx_battery_probe(unsigned n) { (void)n; }
_Noreturn void apx_spi_boot_fail(unsigned id, uint32_t arg) {
    printf("photo-print: apx_spi_boot_fail(%u, %lu) reached, which should be impossible\n", id, (unsigned long)arg);
    for (;;) apx_debug_poll();
}
