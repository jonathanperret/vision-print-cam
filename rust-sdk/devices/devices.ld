/* The devices example.
 *   EXTRA_RAM  ends with apx's screen buffers (77 + 230 KB) and the two live pictures (230 KB)
 *   CODEC_RAM  the page for the printer (192 KB); the rest is free
 *   LOW_RAM    the 640 x 480 photo, the second one of video, and the flash driver's 4 KB
 * With the USB disk and webcam EXTRA_RAM is full: the card, flash and UART drivers go to the runtime window instead. */
MEMORY { CODEC_RAM (rw) : ORIGIN = 0x022e0000, LENGTH = 1096K
         LOW_RAM (rw) : ORIGIN = 0x02080000, LENGTH = 1024K }
SECTIONS {
 .entry : ALIGN(4) { KEEP(*(.text.entry)) } > RUNTIME
 .low_code : ALIGN(4) { *uart.o(.text .text.*) *spi.o(.text .text.*) *sd.o(.text .text.*) *storage.o(.text .text.*)
    *fatfs_diskio.o(.text .text.*) *ff.o(.text .text.*) *ffunicode.o(.text .text.*) } > RUNTIME
}
INCLUDE ../apx/apx.ld
