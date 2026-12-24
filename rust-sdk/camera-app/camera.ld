/* The camera application.
 *   EXTRA_RAM  the code, apx's screen buffers (230 KB) and the two live pictures (230 KB): nearly full, so the card's drivers
 *              and FatFs go to the runtime window
 *   CODEC_RAM  the page for the printer (192 KB); the rest is for the picture codec and work buffers (README)
 *   LOW_RAM    the two 640 x 480 pictures the sensor fills in turn; the photo is one of them; the screen's small buffer (77 KB) */
MEMORY { CODEC_RAM (rw) : ORIGIN = 0x022e0000, LENGTH = 1096K
         LOW_RAM (rw) : ORIGIN = 0x02080000, LENGTH = 1024K }
SECTIONS {
 .entry : ALIGN(4) { KEEP(*(.text.entry)) } > RUNTIME
 /* EXTRA_RAM is full: the screen's small buffer (77 KB) goes after the pictures in LOW_RAM */
 .screen_small (NOLOAD) : ALIGN(32) { *(.screen_buffer.apx_frame) . = ALIGN(32); } > LOW_RAM
 .low_code : ALIGN(4) { *sd.o(.text .text.*) *storage.o(.text .text.*) *fatfs_diskio.o(.text .text.*) *ff.o(.text .text.*)
    *ffunicode.o(.text .text.*) } > RUNTIME
}
INCLUDE ../apx/apx.ld
