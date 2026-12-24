/* Windup Post.
 *   EXTRA_RAM  ends with apx's screen buffers and the two live pictures of the sensors (230 KB)
 *   CODEC_RAM  the page for the printer (192 KB) and the player's pictures (100 KB); the rest is free */
MEMORY { CODEC_RAM (rw) : ORIGIN = 0x022e0000, LENGTH = 1096K
         LOW_RAM (rw) : ORIGIN = 0, LENGTH = 0 }
INCLUDE ../apx/apx.ld
