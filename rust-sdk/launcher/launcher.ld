/* Memory map of the launcher: one block at the top of the RAM, so that a program can be read from the card straight to its place.
 *
 *   WORK    variables (screen buffers included), which are cleared at the start, then the heap
 *   MENU    the menu
 *   KERNEL  what reads the card and starts a program (kernel/, linked on its own by kernel/kernel.ld)
 *   STACK   32 KB, up to the end of the RAM
 *
 * A program may take the place of everything below the kernel. MENU and KERNEL are in launcher.elf; WORK and STACK are not. */
ENTRY(_start)
MEMORY { WORK (rw) : ORIGIN = 0x02330000, LENGTH = 0x023bc000 - 0x02330000
         MENU (rwx) : ORIGIN = 0x023bc000, LENGTH = 0x023f2000 - 0x023bc000
         KERNEL (rwx) : ORIGIN = 0x023f2000, LENGTH = 24K
         STACK (rw) : ORIGIN = 0x023f8000, LENGTH = 32K }
PHDRS { menu PT_LOAD; kernel PT_LOAD; working PT_NULL; }
SECTIONS {
 .text : ALIGN(4) { FILL(0x00000015) KEEP(*(.text.entry)) *(.text .text.*) } > MENU :menu
 .rodata : ALIGN(4) { *(.rodata .rodata.*) } > MENU
 .data : ALIGN(4) { __data_start = .; *(.data .data.* .sdata .sdata.*) __data_end = .; } > MENU
 .noinit (NOLOAD) : ALIGN(8) { *(.noinit .noinit.*) } > MENU

 .kernel : { KEEP(*(.kernel)) } > KERNEL :kernel
 .kernel_bss (NOLOAD) : { . += __kernel_end - __kernel_start - SIZEOF(.kernel); } > KERNEL

 .bss (NOLOAD) : ALIGN(32) { __bss_start = .; *(.bss .bss.* .sbss .sbss.* COMMON) . = ALIGN(8); __bss_end = .; } > WORK :working
 __heap_start = __bss_end; __heap_end = ORIGIN(WORK) + LENGTH(WORK);
 .stack (NOLOAD) : { __stack_bottom = .; . += LENGTH(STACK); __stack_top = .; } > STACK
 /DISCARD/ : { *(.eh_frame*) *(.comment) *(.note*) }
}
ASSERT(ADDR(.kernel) == __kernel_start, "the kernel was linked for another address (kernel/kernel.ld)")
ASSERT(__heap_end - __heap_start >= 160K, "too little is left for the heap")
__program_start = ORIGIN(MENU);
