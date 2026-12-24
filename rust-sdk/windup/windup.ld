/* Windup Post: no optional range. */
MEMORY { CODEC_RAM (rw) : ORIGIN = 0x022e0000, LENGTH = 0
         LOW_RAM (rw) : ORIGIN = 0, LENGTH = 0 }
INCLUDE ../apx/apx.ld
