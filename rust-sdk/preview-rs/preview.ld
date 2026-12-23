/* Memory map of the preview-rs image (../demo/demo.ld with ../../c-programs/preview/preview.ld's buffers): the DOOM image's "flat" layout (firmware/linker/doom.ld) without the engine.
 *
 *   0x02180000  RUNTIME    128K  startup, SDK core, libc, this program
 *   0x02200000  STACK       16K
 *   0x02210000  LCD_DMA     64K  the display driver's workspace
 *   0x02220000  EXTRA_RAM  768K  UART, ADC and TinyUSB code placed by object name as in doom.ld, the Rust code and tables, the SDK's .extra_bss, the screen planes
 *
 * Same reservations as the DOOM image minus the codec bank, so the same loader accepts it.
 */
ENTRY(_start)
MEMORY { RUNTIME (rwx) : ORIGIN = 0x02180000, LENGTH = 128K
         STACK (rw) : ORIGIN = 0x02200000, LENGTH = 16K
         LCD_DMA (rw) : ORIGIN = 0x02210000, LENGTH = 64K
         EXTRA_RAM (rwx) : ORIGIN = 0x02220000, LENGTH = 768K }
__heap_size = DEFINED(APX_HEAP_SIZE) ? APX_HEAP_SIZE : 12K;
SECTIONS {
 .peripheral_code : ALIGN(4) { *uart.o(.text .text.*) *adc.o(.text .text.*) } > EXTRA_RAM
 .peripheral_tables : ALIGN(4) { *uart.o(.rodata .rodata.*) *adc.o(.rodata .rodata.*) } > EXTRA_RAM
 .usb_code : ALIGN(4) { *usb_all.o(.text .text.*) } > EXTRA_RAM
 .usb_tables : ALIGN(4) { *usb_all.o(.rodata .rodata.*) } > EXTRA_RAM
 /* The Rust half (the program, core, alloc, compiler_builtins and the crates it uses) goes to the big bank: with a crate such as
  * embedded-graphics it no longer fits beside the SDK in the 128K runtime window. */
 .rust_code : ALIGN(4) { __rust_code_start = .; *libvpc_preview.a:*(.text .text.*) } > EXTRA_RAM
 .rust_tables : ALIGN(4) { *libvpc_preview.a:*(.rodata .rodata.*) __rust_code_end = .; } > EXTRA_RAM
 .extra_bss (NOLOAD) : ALIGN(32) {
    __extra_bss_start = .; *(.extra_bss .extra_bss.*)
    *usb_all.o(.bss .bss.* COMMON)
    __extra_bss_end = .;
 } > EXTRA_RAM
 /* The five buffers of src/lib.rs (preview's): two capture destinations, the message screen, the copy for fetch_frame.py (320 x 240 NV21, 115200 bytes each) and the 240 x 320 frame sent to the screen (122880 bytes). Cleared by the launcher only. */
 .screen_buffer (NOLOAD) : ALIGN(32) { *(.screen_buffer .screen_buffer.*) . = ALIGN(32); __screen_buffer_end = .; } > EXTRA_RAM
 /* SDK bookkeeping (src/debug.c): what the debug link refuses to overwrite. */
 __extra_ram_start = ORIGIN(EXTRA_RAM); __extra_ram_end = __screen_buffer_end;
 __jpeg_buffer_start = 0; __jpeg_buffer_end = 0;
 __large_buffer_start = 0; __large_buffer_end = 0;
 .text : ALIGN(4) { FILL(0x00000015) KEEP(*(.text.entry)) *(.text .text.*) } > RUNTIME
 .rodata : ALIGN(4) { *(.rodata .rodata.*) } > RUNTIME
 .data : ALIGN(4) { __data_start = .; *(.data .data.* .sdata .sdata.*) __data_end = .; } > RUNTIME
 __data_source = LOADADDR(.data);
 .bss (NOLOAD) : ALIGN(8) { __bss_start = .; *(.bss .bss.* .sbss .sbss.* COMMON) __bss_end = .; } > RUNTIME
 .noinit (NOLOAD) : ALIGN(8) { *(.noinit .noinit.*) } > RUNTIME
 .heap (NOLOAD) : ALIGN(8) { __heap_start = .; . += __heap_size; __heap_end = .; } > RUNTIME
 __runtime_used_end = .;
 .display_dma (NOLOAD) : ALIGN(32) { __display_dma_start = .; *(.display_dma) __display_dma_end = .; } > LCD_DMA
 .stack (NOLOAD) : { __stack_bottom = .; . += LENGTH(STACK); __stack_top = .; } > STACK
 /DISCARD/ : { *(.eh_frame*) *(.comment) *(.note*) }
}
ASSERT(__runtime_used_end <= ORIGIN(RUNTIME)+LENGTH(RUNTIME), "runtime window exceeded")
ASSERT(__screen_buffer_end <= ORIGIN(EXTRA_RAM)+LENGTH(EXTRA_RAM), "extra bank exceeded")
