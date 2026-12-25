/* Memory map of the launcher: one block at the top of the RAM, so that a program can be read from the card straight to its place.
 *
 *   KERNEL  what reads the card and starts a program (kernel/, linked on its own by kernel/kernel.ld), up to the end of the RAM
 *   STACK   64 KB: the menu's, the kernel's, and that of the programs (../apx/apx.ld), one after the other
 *   MENU    the menu
 *   WORK    variables, which are cleared at the start, those that are not (screen buffers), then the heap
 *
 * A program may take the place of everything below the stack. MENU and KERNEL are in launcher.elf; WORK and STACK are not. */
ENTRY(_start)
MEMORY { WORK (rw) : ORIGIN = 0x02327000, LENGTH = 0x023b3000 - 0x02327000
         MENU (rwx) : ORIGIN = 0x023b3000, LENGTH = 0x023e9000 - 0x023b3000
         KERNEL (rwx) : ORIGIN = 0x023f9000, LENGTH = 28K
         STACK (rw) : ORIGIN = 0x023e9000, LENGTH = 64K }
PHDRS { menu PT_LOAD; kernel PT_LOAD; working PT_NULL; }
SECTIONS {
 .text : ALIGN(4) { FILL(0x00000015) KEEP(*(.text.entry)) *(.text .text.*) } > MENU :menu
 .rodata : ALIGN(4) { *(.rodata .rodata.*) } > MENU
 .data : ALIGN(4) { __data_start = .; *(.data .data.* .sdata .sdata.*) __data_end = .; } > MENU

 .kernel : { KEEP(*(.kernel)) } > KERNEL :kernel
 .kernel_bss (NOLOAD) : { . += __kernel_end - __kernel_start - SIZEOF(.kernel); } > KERNEL

 .bss (NOLOAD) : ALIGN(32) { __bss_start = .; *(.bss .bss.* .sbss .sbss.* COMMON) . = ALIGN(8); __bss_end = .; } > WORK :working
 .noinit (NOLOAD) : ALIGN(64) { *(.noinit .noinit.*) . = ALIGN(8); __noinit_end = .; } > WORK
 __heap_start = __noinit_end; __heap_end = ORIGIN(WORK) + LENGTH(WORK);
 .stack (NOLOAD) : { __stack_bottom = .; . += LENGTH(STACK); __stack_top = .; } > STACK
 /DISCARD/ : { *(.eh_frame*) *(.comment) *(.note*) }
}
ASSERT(ADDR(.kernel) == __kernel_start, "the kernel was linked for another address (kernel/kernel.ld)")
ASSERT(__heap_end - __heap_start >= 160K, "too little is left for the heap")
__program_start = ORIGIN(MENU);
