/* Memory map of the launcher, which lists the programs on the card and starts the one chosen: one block at the top of the RAM.
 *
 * It is up here so that a program can be read from the card straight to its place while the launcher is still running: none of ours has
 * data above 0x02358000. (Data that did would be kept aside until the end by apx_app_launch, appotech-sdk/src/app_launch.c.)
 *
 * Only the first part is in LAUNCHER.APX, to be loaded or cleared. The rest may start with anything in it: the program fills its buffers
 * before using them, and the stack is whatever is left up to the end of the RAM. */
ENTRY(_start)
MEMORY { RAM (rwx) : ORIGIN = 0x02358000, LENGTH = 0x02400000 - 0x02358000 }
PHDRS { loaded PT_LOAD; working PT_NULL; }
SECTIONS {
 .text : ALIGN(4) { FILL(0x00000015) KEEP(*(.text.entry)) *(.text .text.*) } > RAM :loaded
 .rodata : ALIGN(4) { *(.rodata .rodata.*) } > RAM
 .data : ALIGN(4) { __data_start = .; *(.data .data.* .sdata .sdata.*) __data_end = .; } > RAM
 __data_source = LOADADDR(.data);
 .bss (NOLOAD) : ALIGN(8) { __bss_start = .; *(.bss .bss.* .sbss .sbss.* COMMON) __bss_end = .; } > RAM
 .extra_bss (NOLOAD) : ALIGN(32) { __extra_bss_start = .; *(.extra_bss .extra_bss.*) __extra_bss_end = .; } > RAM
 .noinit (NOLOAD) : ALIGN(8) { *(.noinit .noinit.*) . = ALIGN(16); __app_loaded_end = .; } > RAM

 .heap (NOLOAD) : ALIGN(8) { __heap_start = .; . += APX_HEAP_SIZE; __heap_end = .; } > RAM :working
 .display_dma (NOLOAD) : ALIGN(32) { __display_dma_start = .; *(.display_dma) __display_dma_end = .; } > RAM
 .screen_buffer (NOLOAD) : ALIGN(32) { *(.screen_buffer .screen_buffer.*) } > RAM
 .stack (NOLOAD) : ALIGN(16) { __stack_bottom = .; . = ORIGIN(RAM) + LENGTH(RAM); __stack_top = .; } > RAM
 /DISCARD/ : { *(.eh_frame*) *(.comment) *(.note*) }
}
ASSERT(__stack_top - __stack_bottom >= 16K, "less than 16 KB left for the stack")
/* What the running launcher keeps intact while it reads a program, and does not let the debug link write: all of it, stack included. */
__app_window_start = ORIGIN(RAM); __app_window_end = ORIGIN(RAM) + LENGTH(RAM);
/* Ranges other programs have, which the SDK asks about. */
__extra_ram_start = 0; __extra_ram_end = 0;
__large_buffer_start = 0; __large_buffer_end = 0;
__jpeg_buffer_start = 0; __jpeg_buffer_end = 0;
