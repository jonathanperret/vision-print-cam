/* Memory map of the devices image: ../pd1000/pd1000.ld's windows, all of them the launcher's (tools/ramlaunch.py WINDOWS).
 *
 *   0x02180000  RUNTIME    128K  startup, SDK core, libc, photo-print's sensor/capture/printer C, the heap
 *   0x02200000  STACK       16K
 *   0x02210000  LCD_DMA     64K  the display driver's workspace
 *   0x02220000  EXTRA_RAM  768K  UART, ADC, flash, card and FatFs code, TinyUSB, the Rust code and tables, the SDK's .extra_bss,
 *                                then apx's screen buffers (77 + 230 KB) and the two live pictures (230 KB)
 *   0x022e0000  CODEC_RAM 1152K  .jpeg_buffer (NOLOAD): the page for the printer (192 KB); the rest is free
 *   0x02080000  LOW_RAM    512K  .large_buffer (NOLOAD): the 640 x 480 photo and the flash driver's 4 KB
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
 .peripheral_code : ALIGN(4) { *uart.o(.text .text.*) *adc.o(.text .text.*)
    *spi.o(.text .text.*) *sd.o(.text .text.*) *storage.o(.text .text.*) *fatfs_diskio.o(.text .text.*) *ff.o(.text .text.*) *ffunicode.o(.text .text.*) } > EXTRA_RAM
 .peripheral_tables : ALIGN(4) { *uart.o(.rodata .rodata.*) *adc.o(.rodata .rodata.*)
    *spi.o(.rodata .rodata.*) *sd.o(.rodata .rodata.*) *storage.o(.rodata .rodata.*) *fatfs_diskio.o(.rodata .rodata.*) *ff.o(.rodata .rodata.*) *ffunicode.o(.rodata .rodata.*) } > EXTRA_RAM
 .usb_code : ALIGN(4) { *usb_all.o(.text .text.*) } > EXTRA_RAM
 .usb_tables : ALIGN(4) { *usb_all.o(.rodata .rodata.*) } > EXTRA_RAM
 .rust_code : ALIGN(4) { __rust_code_start = .; *libvpc_devices.a:*(.text .text.*) } > EXTRA_RAM
 .rust_tables : ALIGN(4) { *libvpc_devices.a:*(.rodata .rodata.*) __rust_code_end = .; } > EXTRA_RAM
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
