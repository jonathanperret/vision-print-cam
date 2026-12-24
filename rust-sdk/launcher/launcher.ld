/* Memory map of the launcher: one block at the top of the RAM, so that a program can be read from the card straight to its place.
 *
 *   WORK    heap, screen buffers: may start with anything in them
 *   MENU    the menu and the SDK
 *   KERNEL  what reads the card and starts a program (kernel/, linked on its own by kernel/kernel.ld)
 *   STACK   32 KB, up to the end of the RAM
 *
 * A program may take the place of everything below the kernel. MENU and KERNEL are in LAUNCHER.APX; WORK and STACK are not. */
ENTRY(_start)
MEMORY { WORK (rw) : ORIGIN = 0x02358000, LENGTH = 0x023bc000 - 0x02358000
         MENU (rwx) : ORIGIN = 0x023bc000, LENGTH = 0x023f2000 - 0x023bc000
         KERNEL (rwx) : ORIGIN = 0x023f2000, LENGTH = 24K
         STACK (rw) : ORIGIN = 0x023f8000, LENGTH = 32K }
PHDRS { menu PT_LOAD; kernel PT_LOAD; working PT_NULL; }
SECTIONS {
 .text : ALIGN(4) { FILL(0x00000015) KEEP(*(.text.entry)) *(.text .text.*) } > MENU :menu
 .rodata : ALIGN(4) { *(.rodata .rodata.*) } > MENU
 .data : ALIGN(4) { __data_start = .; *(.data .data.* .sdata .sdata.*) __data_end = .; } > MENU
 __data_source = LOADADDR(.data);
 .bss (NOLOAD) : ALIGN(8) { __bss_start = .; *(.bss .bss.* .sbss .sbss.* COMMON) __bss_end = .; } > MENU
 .extra_bss (NOLOAD) : ALIGN(32) { __extra_bss_start = .; *(.extra_bss .extra_bss.*) __extra_bss_end = .; } > MENU
 .noinit (NOLOAD) : ALIGN(8) { *(.noinit .noinit.*) } > MENU

 .kernel : { KEEP(*(.kernel)) } > KERNEL :kernel
 .kernel_bss (NOLOAD) : { . += __kernel_end - __kernel_start - SIZEOF(.kernel); } > KERNEL

 .heap (NOLOAD) : ALIGN(8) { __heap_start = .; . += APX_HEAP_SIZE; __heap_end = .; } > WORK :working
 .display_dma (NOLOAD) : ALIGN(32) { __display_dma_start = .; *(.display_dma) __display_dma_end = .; } > WORK
 .screen_buffer (NOLOAD) : ALIGN(32) { *(.screen_buffer .screen_buffer.*) } > WORK
 .stack (NOLOAD) : { __stack_bottom = .; . += LENGTH(STACK); __stack_top = .; } > STACK
 /DISCARD/ : { *(.eh_frame*) *(.comment) *(.note*) }
}
ASSERT(ADDR(.kernel) == __kernel_start, "the kernel was linked for another address (kernel/kernel.ld)")
/* What LAUNCHER.APX reserves (appotech-sdk/tools/manifest.py), and what the debug link does not let anyone write. */
__app_window_start = ORIGIN(MENU); __app_window_end = ORIGIN(STACK) + LENGTH(STACK); __app_loaded_end = __kernel_end;
/* Ranges other programs have, which the SDK asks about. */
__extra_ram_start = 0; __extra_ram_end = 0;
__large_buffer_start = 0; __large_buffer_end = 0;
__jpeg_buffer_start = 0; __jpeg_buffer_end = 0;
