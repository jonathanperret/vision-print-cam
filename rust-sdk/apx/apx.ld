/* The memory map and the placement of code and data shared by all our Rust programs. A program's own linker script says which of the two
 * optional ranges below it uses, then includes this file.
 *
 *   0x02180000  RUNTIME    128K  start-up, SDK core, libc, the program's small variables, the heap
 *   0x02200000  STACK       16K
 *   0x02210000  LCD_DMA     64K  the display driver's working memory
 *   0x02220000  EXTRA_RAM  768K  what does not fit in RUNTIME: some SDK drivers, TinyUSB, the Rust code and tables, the SDK's .extra_bss,
 *                                then the screen buffers
 *   0x022e0000  CODEC_RAM 1096K  optional: .jpeg_buffer, any large buffer (the name is the SDK's)
 *   0x02080000  LOW_RAM    512K  optional: .large_buffer
 *
 * From 0x023f2000 to the end of the RAM is the card launcher's kernel, which stays there and brings the launcher back when the program ends
 * (../launcher/README.md).
 *
 * A program without an optional range gives it a length of 0: the section stays empty, and putting something in it by mistake fails
 * the link. .bss and .extra_bss are cleared. The other NOLOAD sections are not: they start with whatever was in the RAM, and so does a Rust
 * static put in one of them, whatever its initial value says. The list is in tools/program_file.py. */
ENTRY(_start)
MEMORY { RUNTIME (rwx) : ORIGIN = 0x02180000, LENGTH = 128K
         STACK (rw) : ORIGIN = 0x02200000, LENGTH = 16K
         LCD_DMA (rw) : ORIGIN = 0x02210000, LENGTH = 64K
         EXTRA_RAM (rwx) : ORIGIN = 0x02220000, LENGTH = 768K }
__heap_size = DEFINED(APX_HEAP_SIZE) ? APX_HEAP_SIZE : 12K;
SECTIONS {
 /* SDK files by name; those a program does not link match nothing. */
 .peripheral_code : ALIGN(4) { *uart.o(.text .text.*) *adc.o(.text .text.*) *audio.o(.text .text.*)
    *spi.o(.text .text.*) *sd.o(.text .text.*) *storage.o(.text .text.*) *fatfs_diskio.o(.text .text.*) *ff.o(.text .text.*) *ffunicode.o(.text .text.*) } > EXTRA_RAM
 .peripheral_tables : ALIGN(4) { *uart.o(.rodata .rodata.*) *adc.o(.rodata .rodata.*) *audio.o(.rodata .rodata.*)
    *spi.o(.rodata .rodata.*) *sd.o(.rodata .rodata.*) *storage.o(.rodata .rodata.*) *fatfs_diskio.o(.rodata .rodata.*) *ff.o(.rodata .rodata.*) *ffunicode.o(.rodata .rodata.*) } > EXTRA_RAM
 .usb_code : ALIGN(4) { *usb_all.o(.text .text.*) } > EXTRA_RAM
 .usb_tables : ALIGN(4) { *usb_all.o(.rodata .rodata.*) } > EXTRA_RAM
 /* The Rust library, whatever its name: cargo puts it in target/or1k-appotech-none/. It holds the program, core, alloc,
  * compiler_builtins and the crates used. */
 .rust_code : ALIGN(4) { __rust_code_start = .; *or1k-appotech-none/*.a:*(.text .text.*) } > EXTRA_RAM
 .rust_tables : ALIGN(4) { *or1k-appotech-none/*.a:*(.rodata .rodata.*) __rust_code_end = .; } > EXTRA_RAM
 .extra_bss (NOLOAD) : ALIGN(32) {
    __extra_bss_start = .; *(.extra_bss .extra_bss.*)
    *usb_all.o(.bss .bss.* COMMON)
    __extra_bss_end = .;
 } > EXTRA_RAM
 .screen_buffer (NOLOAD) : ALIGN(32) { *(.screen_buffer .screen_buffer.*) . = ALIGN(32); __screen_buffer_end = .; } > EXTRA_RAM
 /* What the debug link refuses to overwrite (the SDK's debug.c). A program can set __extra_ram_end otherwise, after including this file. */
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
ASSERT(__runtime_used_end <= ORIGIN(RUNTIME)+LENGTH(RUNTIME), "RUNTIME exceeded")
ASSERT(__screen_buffer_end <= ORIGIN(EXTRA_RAM)+LENGTH(EXTRA_RAM), "EXTRA_RAM exceeded")
ASSERT(__jpeg_buffer_end <= ORIGIN(CODEC_RAM)+LENGTH(CODEC_RAM), "CODEC_RAM exceeded")
ASSERT(ORIGIN(CODEC_RAM)+LENGTH(CODEC_RAM) <= 0x023f2000, "CODEC_RAM reaches into the launcher's kernel")
ASSERT(__large_buffer_end <= ORIGIN(LOW_RAM)+LENGTH(LOW_RAM), "LOW_RAM exceeded")
