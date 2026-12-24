/* The camera application.
 *   EXTRA_RAM  the code, apx's screen buffers (77 + 230 KB) and the two live pictures (230 KB)
 *   CODEC_RAM  the page for the printer (192 KB); the rest is for the picture codec and work buffers (README)
 *   LOW_RAM    the 640 x 480 photo */
MEMORY { CODEC_RAM (rw) : ORIGIN = 0x022e0000, LENGTH = 1152K
         LOW_RAM (rw) : ORIGIN = 0x02080000, LENGTH = 512K }
INCLUDE ../apx/apx.ld
