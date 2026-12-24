/* Memory map of the launcher: one block at the top of the RAM, so that a program can be read from the card straight to its place.
 *
 *   KERNEL  what reads the card and starts a program (kernel/, linked on its own by kernel/kernel.ld), up to the end of the RAM
 *   STACK   64 KB: the menu's, the kernel's, and that of the programs (../apx/apx.ld), one after the other
 *   MENU    the menu and the SDK
 *   WORK    heap, variables (screen buffers included), which are cleared at the start
 *
 * A program may take the place of everything below the stack. MENU and KERNEL are in launcher.elf; WORK and STACK are not. */
ENTRY(_start)
MEMORY { WORK (rw) : ORIGIN = 0x02347000, LENGTH = 0x023b3000 - 0x02347000
         MENU (rwx) : ORIGIN = 0x023b3000, LENGTH = 0x023e9000 - 0x023b3000
         KERNEL (rwx) : ORIGIN = 0x023f9000, LENGTH = 28K
         STACK (rw) : ORIGIN = 0x023e9000, LENGTH = 64K }
PHDRS { menu PT_LOAD; kernel PT_LOAD; working PT_NULL; }
SECTIONS {
 .text : ALIGN(4) { FILL(0x00000015) KEEP(*(.text.entry)) *(.text .text.*) } > MENU :menu
 .rodata : ALIGN(4) { *(.rodata .rodata.*) } > MENU
 .data : ALIGN(4) { __data_start = .; *(.data .data.* .sdata .sdata.*) __data_end = .; } > MENU
 __data_source = LOADADDR(.data);
 .extra_bss (NOLOAD) : ALIGN(32) { __extra_bss_start = .; *(.extra_bss .extra_bss.*) __extra_bss_end = .; } > MENU
 .noinit (NOLOAD) : ALIGN(8) { *(.noinit .noinit.*) } > MENU

 .kernel : { KEEP(*(.kernel)) } > KERNEL :kernel
 .kernel_bss (NOLOAD) : { . += __kernel_end - __kernel_start - SIZEOF(.kernel); } > KERNEL

 .heap (NOLOAD) : ALIGN(8) { __heap_start = .; . += APX_HEAP_SIZE; __heap_end = .; } > WORK :working
 .bss (NOLOAD) : ALIGN(32) { __bss_start = .; *(.bss .bss.* .sbss .sbss.* COMMON .display_dma) __bss_end = .; } > WORK
 .stack (NOLOAD) : { __stack_bottom = .; . += LENGTH(STACK); __stack_top = .; } > STACK
 /DISCARD/ : { *(.eh_frame*) *(.comment) *(.note*) }
}
ASSERT(ADDR(.kernel) == __kernel_start, "the kernel was linked for another address (kernel/kernel.ld)")
/* What the debug link does not let anyone write. */
__app_window_start = ORIGIN(MENU); __app_window_end = ORIGIN(KERNEL) + LENGTH(KERNEL);
/* Ranges other programs have, which the SDK asks about. */
__extra_ram_start = 0; __extra_ram_end = 0;
__display_dma_start = 0; __display_dma_end = 0;
__large_buffer_start = 0; __large_buffer_end = 0;
__jpeg_buffer_start = 0; __jpeg_buffer_end = 0;
