/* The devices example.
 *   EXTRA_RAM  ends with apx's screen buffers (77 + 230 KB) and the two live pictures (230 KB)
 *   CODEC_RAM  the page for the printer (192 KB); the rest is free
 *   LOW_RAM    the 640 x 480 photo and the flash driver's 4 KB */
MEMORY { CODEC_RAM (rw) : ORIGIN = 0x022e0000, LENGTH = 1096K
         LOW_RAM (rw) : ORIGIN = 0x02080000, LENGTH = 512K }
INCLUDE ../apx/apx.ld
