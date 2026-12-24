/* Sunday Drive.
 *   EXTRA_RAM  holds the town among the Rust tables, and ends with apx's screen buffers (77 + 230 KB)
 *   CODEC_RAM  the page for the printer (192 KB); the rest is free */
MEMORY { CODEC_RAM (rw) : ORIGIN = 0x022e0000, LENGTH = 1096K
         LOW_RAM (rw) : ORIGIN = 0, LENGTH = 0 }
INCLUDE ../apx/apx.ld
