/* The first Rust program: neither optional range. In EXTRA_RAM, .screen_buffer is the two NV21 planes of the screen (src/lib.rs); the
 * program fills them before use. */
MEMORY { CODEC_RAM (rw) : ORIGIN = 0, LENGTH = 0
         LOW_RAM (rw) : ORIGIN = 0, LENGTH = 0 }
INCLUDE ../apx/apx.ld
