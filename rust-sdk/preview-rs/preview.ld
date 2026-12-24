/* The preview: neither optional range. In EXTRA_RAM, .screen_buffer is the five buffers of src/lib.rs: two capture destinations, the message
 * screen, the copy for fetch_frame.py (320 x 240 NV21, 115200 bytes each) and the 240 x 320 frame sent to the screen (122880 bytes). */
MEMORY { CODEC_RAM (rw) : ORIGIN = 0, LENGTH = 0
         LOW_RAM (rw) : ORIGIN = 0, LENGTH = 0 }
INCLUDE ../apx/apx.ld
