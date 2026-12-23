/* Memory map of the Pocket Dimensional 1000 image: photo-print's (../../c-programs/photo-print/photo-print.ld) plus the codec bank for the game's buffers.
 *
 *   0x02180000  RUNTIME    128K  startup, SDK core, libc, photo-print's sensor/capture/printer C, the game engine's state (.bss)
 *   0x02200000  STACK       16K
 *   0x02210000  LCD_DMA     64K  the display driver's workspace
 *   0x02220000  EXTRA_RAM  768K  UART, ADC, audio and TinyUSB code placed by object name as in doom.ld, the Rust code and tables, the
 *                                SDK's .extra_bss, then the two 320 x 240 NV21 capture destinations and the 240 x 320 panel frame
 *   0x022e0000  CODEC_RAM 1152K  .jpeg_buffer (NOLOAD; the name the manifest writer claims this window by): the 320 x 240 RGB565
 *                                viewfinder, the frozen scene, the 384 x 500 receipt, the sound buffer
 *   0x02080000  LOW_RAM    512K  .large_buffer (NOLOAD): the 640 x 480 NV21 photograph, as photo-print
 *
 * All six windows are the DOOM image's / photo-print's (tools/ramlaunch.py WINDOWS); the launcher zeroes them.
 */
ENTRY(_start)
MEMORY { RUNTIME (rwx) : ORIGIN = 0x02180000, LENGTH = 128K
         STACK (rw) : ORIGIN = 0x02200000, LENGTH = 16K
         LCD_DMA (rw) : ORIGIN = 0x02210000, LENGTH = 64K
         EXTRA_RAM (rwx) : ORIGIN = 0x02220000, LENGTH = 768K
         CODEC_RAM (rw) : ORIGIN = 0x022e0000, LENGTH = 1152K
         LOW_RAM (rw) : ORIGIN = 0x02080000, LENGTH = 512K }
__heap_size = DEFINED(APX_HEAP_SIZE) ? APX_HEAP_SIZE : 12K;
SECTIONS {
 .peripheral_code : ALIGN(4) { *uart.o(.text .text.*) *adc.o(.text .text.*) *audio.o(.text .text.*) } > EXTRA_RAM
 .peripheral_tables : ALIGN(4) { *uart.o(.rodata .rodata.*) *adc.o(.rodata .rodata.*) *audio.o(.rodata .rodata.*) } > EXTRA_RAM
 .usb_code : ALIGN(4) { *usb_all.o(.text .text.*) } > EXTRA_RAM
 .usb_tables : ALIGN(4) { *usb_all.o(.rodata .rodata.*) } > EXTRA_RAM
 .rust_code : ALIGN(4) { __rust_code_start = .; *libvpc_pd1000.a:*(.text .text.*) } > EXTRA_RAM
 .rust_tables : ALIGN(4) { *libvpc_pd1000.a:*(.rodata .rodata.*) __rust_code_end = .; } > EXTRA_RAM
 .extra_bss (NOLOAD) : ALIGN(32) {
    __extra_bss_start = .; *(.extra_bss .extra_bss.*)
    *usb_all.o(.bss .bss.* COMMON)
    __extra_bss_end = .;
 } > EXTRA_RAM
 .screen_buffer (NOLOAD) : ALIGN(32) { *(.screen_buffer .screen_buffer.*) . = ALIGN(32); __screen_buffer_end = .; } > EXTRA_RAM
 __extra_ram_start = ORIGIN(EXTRA_RAM); __extra_ram_end = __screen_buffer_end;
 .jpeg_buffer (NOLOAD) : ALIGN(32) { __jpeg_buffer_start = .; *(.jpeg_buffer .jpeg_buffer.*) . = ALIGN(32); __jpeg_buffer_end = .; } > CODEC_RAM
 .text : ALIGN(4) { FILL(0x00000015) KEEP(*(.text.entry)) *(.text .text.*) } > RUNTIME
 .rodata : ALIGN(4) { *(.rodata .rodata.*) } > RUNTIME
 .data : ALIGN(4) { __data_start = .; *(.data .data.* .sdata .sdata.*) __data_end = .; } > RUNTIME
 __data_source = LOADADDR(.data);
 .bss (NOLOAD) : ALIGN(8) { __bss_start = .; *(.bss .bss.* .sbss .sbss.* COMMON) __bss_end = .; } > RUNTIME
 .noinit (NOLOAD) : ALIGN(8) { *(.noinit .noinit.*) } > RUNTIME
 .heap (NOLOAD) : ALIGN(8) { __heap_start = .; . += __heap_size; __heap_end = .; } > RUNTIME
 __runtime_used_end = .;
 .large_buffer (NOLOAD) : ALIGN(32) { __large_buffer_start = .; *(.large_buffer) . = ALIGN(32); __large_buffer_end = .; } > LOW_RAM
 .display_dma (NOLOAD) : ALIGN(32) { __display_dma_start = .; *(.display_dma) __display_dma_end = .; } > LCD_DMA
 .stack (NOLOAD) : { __stack_bottom = .; . += LENGTH(STACK); __stack_top = .; } > STACK
 /DISCARD/ : { *(.eh_frame*) *(.comment) *(.note*) }
}
ASSERT(__runtime_used_end <= ORIGIN(RUNTIME)+LENGTH(RUNTIME), "runtime window exceeded")
ASSERT(__screen_buffer_end <= ORIGIN(EXTRA_RAM)+LENGTH(EXTRA_RAM), "extra bank exceeded")
ASSERT(__jpeg_buffer_end <= ORIGIN(CODEC_RAM)+LENGTH(CODEC_RAM), "codec bank exceeded")
ASSERT(__large_buffer_end <= ORIGIN(LOW_RAM)+LENGTH(LOW_RAM), "application buffer window exceeded")
