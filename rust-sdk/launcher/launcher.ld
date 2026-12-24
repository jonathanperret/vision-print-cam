/* Memory map of the launcher, which lists the programs on the card and starts the one chosen.
 *
 * Nothing is below 0x02151e00: a video clip that starts the launcher can only fill the RAM from there up (re/video/mkcodelaunch.py).
 *
 * Keep it small. The launcher is still running while it reads the chosen program from the card, so the parts of that program that belong
 * where the launcher sits wait in low RAM until the end. There is room for 504 KB of them (apx_app_launch, appotech-sdk/src/app_launch.c). */
ENTRY(_start)
MEMORY { RUNTIME (rwx) : ORIGIN = 0x02180000, LENGTH = 128K
         STACK (rw) : ORIGIN = 0x02200000, LENGTH = 16K
         LCD_DMA (rw) : ORIGIN = 0x02210000, LENGTH = 64K
         EXTRA_RAM (rwx) : ORIGIN = 0x02220000, LENGTH = 768K
         }
__heap_size = DEFINED(APX_HEAP_SIZE) ? APX_HEAP_SIZE : 12K;
SECTIONS {
 .peripheral_code : ALIGN(4) { *uart.o(.text .text.*) *adc.o(.text .text.*)
    *sd.o(.text .text.*) *storage.o(.text .text.*) *fatfs_diskio.o(.text .text.*) *ff.o(.text .text.*) *ffunicode.o(.text .text.*) } > EXTRA_RAM
 .peripheral_tables : ALIGN(4) { *uart.o(.rodata .rodata.*) *adc.o(.rodata .rodata.*)
    *sd.o(.rodata .rodata.*) *storage.o(.rodata .rodata.*) *fatfs_diskio.o(.rodata .rodata.*) *ff.o(.rodata .rodata.*) *ffunicode.o(.rodata .rodata.*) } > EXTRA_RAM
 .usb_code : ALIGN(4) { *usb_all.o(.text .text.*) } > EXTRA_RAM
 .usb_tables : ALIGN(4) { *usb_all.o(.rodata .rodata.*) } > EXTRA_RAM
 .rust_code : ALIGN(4) { __rust_code_start = .; *libvpc_launcher.a:*(.text .text.*) } > EXTRA_RAM
 .rust_tables : ALIGN(4) { *libvpc_launcher.a:*(.rodata .rodata.*) __rust_code_end = .; } > EXTRA_RAM
 .extra_bss (NOLOAD) : ALIGN(32) {
    __extra_bss_start = .; *(.extra_bss .extra_bss.*)
    *usb_all.o(.bss .bss.* COMMON)
    __extra_bss_end = .;
 } > EXTRA_RAM
 .screen_buffer (NOLOAD) : ALIGN(32) { *(.screen_buffer .screen_buffer.*) . = ALIGN(32); __screen_buffer_end = .; } > EXTRA_RAM
 __extra_ram_start = ORIGIN(EXTRA_RAM); __extra_ram_end = __extra_bss_end;
 /* The screen buffers are left out on purpose: in EXTRA_RAM, only what lies below __extra_ram_end is kept intact while the chosen program is
  * read. With the buffers kept too, DOOM.APX would need more than the 504 KB. Nothing is drawn meanwhile, and after a failure the
  * picture is drawn anew. */
 .text : ALIGN(4) { FILL(0x00000015) KEEP(*(.text.entry)) *(.text .text.*) } > RUNTIME
 .rodata : ALIGN(4) { *(.rodata .rodata.*) } > RUNTIME
 .data : ALIGN(4) { __data_start = .; *(.data .data.* .sdata .sdata.*) __data_end = .; } > RUNTIME
 __data_source = LOADADDR(.data);
 .bss (NOLOAD) : ALIGN(8) { __bss_start = .; *(.bss .bss.* .sbss .sbss.* COMMON) __bss_end = .; } > RUNTIME
 .noinit (NOLOAD) : ALIGN(8) { *(.noinit .noinit.*) } > RUNTIME
 .heap (NOLOAD) : ALIGN(8) { __heap_start = .; . += __heap_size; __heap_end = .; } > RUNTIME
 __runtime_used_end = .;
 __large_buffer_start = 0; __large_buffer_end = 0;
 __jpeg_buffer_start = 0; __jpeg_buffer_end = 0;
 .display_dma (NOLOAD) : ALIGN(32) { __display_dma_start = .; *(.display_dma) __display_dma_end = .; } > LCD_DMA
 .stack (NOLOAD) : { __stack_bottom = .; . += LENGTH(STACK); __stack_top = .; } > STACK
 /DISCARD/ : { *(.eh_frame*) *(.comment) *(.note*) }
}
ASSERT(__runtime_used_end <= ORIGIN(RUNTIME)+LENGTH(RUNTIME), "runtime window exceeded")
ASSERT(__screen_buffer_end <= ORIGIN(EXTRA_RAM)+LENGTH(EXTRA_RAM), "extra bank exceeded")
