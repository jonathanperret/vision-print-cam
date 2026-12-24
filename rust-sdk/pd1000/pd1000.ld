/* Pocket Dimensional 1000.
 *   RUNTIME    holds the game engine's state among its variables
 *   EXTRA_RAM  ends with the two 320 x 240 NV21 capture destinations and the 240 x 320 panel frame
 *   CODEC_RAM  the 320 x 240 RGB565 viewfinder, the frozen scene, the 384 x 500 receipt, the sound buffer
 *   LOW_RAM    the 640 x 480 NV21 photograph */
MEMORY { CODEC_RAM (rw) : ORIGIN = 0x022e0000, LENGTH = 1096K
         LOW_RAM (rw) : ORIGIN = 0x02080000, LENGTH = 512K }
INCLUDE ../apx/apx.ld
