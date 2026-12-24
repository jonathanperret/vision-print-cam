/* The devices example.
 *   EXTRA_RAM  ends with apx's screen buffers (77 + 230 KB) and the two live pictures (230 KB)
 *   CODEC_RAM  the page for the printer (192 KB); the rest is free
 *   LOW_RAM    the 640 x 480 photo, the second one of video, and the flash driver's 4 KB
 * With the USB disk and webcam EXTRA_RAM is full: the card, flash, UART, audio and ADC drivers, some tables and the compiler's
 * helpers go to the runtime window instead. */
MEMORY { CODEC_RAM (rw) : ORIGIN = 0x022e0000, LENGTH = 1096K
         LOW_RAM (rw) : ORIGIN = 0x02080000, LENGTH = 1024K }
SECTIONS {
 .entry : ALIGN(4) { KEEP(*(.text.entry)) } > RUNTIME
 /* EXTRA_RAM is full: the screen's small buffer (77 KB) goes after the pictures in LOW_RAM (CODEC_RAM is full in the media build) */
 .screen_small (NOLOAD) : ALIGN(32) { *(.screen_buffer.apx_frame) . = ALIGN(32); } > LOW_RAM
 .low_code : ALIGN(4) { *uart.o(.text .text.*) *spi.o(.text .text.*) *sd.o(.text .text.*) *storage.o(.text .text.*)
    *fatfs_diskio.o(.text .text.*) *ff.o(.text .text.*) *ffunicode.o(.text .text.*) *audio.o(.text .text.*) *adc.o(.text .text.*)
    *libvpc_devices.a:*compiler_builtins-*(.text .text.*) } > RUNTIME
 .low_tables : ALIGN(4) { *usb_all.o(.rodata .rodata.*) *uart.o(.rodata .rodata.*) *adc.o(.rodata .rodata.*) *audio.o(.rodata .rodata.*)
    *spi.o(.rodata .rodata.*) *sd.o(.rodata .rodata.*) *storage.o(.rodata .rodata.*) *fatfs_diskio.o(.rodata .rodata.*) *ff.o(.rodata .rodata.*) *ffunicode.o(.rodata .rodata.*) } > RUNTIME
}
INCLUDE ../apx/apx.ld
