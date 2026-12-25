/* Where our Rust programs are in the RAM: the only linker script they need (`vpc` gives it to ld). The launcher has its own.
 *
 *   0x023f9000                  the card launcher's kernel, which stays there and brings the launcher back when the program ends
 *                               (../launcher/README.md): not ours to touch
 *   0x023eb000  STACK      56K  the kernel uses it too, before the program starts and after it ends
 *   0x023e9000              8K  what brings the camera application back from the flash (../launcher/kernel/kernel.ld), if it started
 *                               the program: not ours to touch either, but the camera then only restarts
 *   0x02000000  PROGRAM  4004K  code, constants, variables, big buffers included: all that is in the program's file, and what is
 *                               cleared when it starts; above them the heap, up to the stack
 *
 * `vpc` leaves out of the file, and does not have cleared, .stack and .noinit. */
ENTRY(_start)
MEMORY { PROGRAM (rwx) : ORIGIN = 0x02000000, LENGTH = 4004K
         STACK (rw) : ORIGIN = 0x023eb000, LENGTH = 56K }
SECTIONS {
 .text : ALIGN(4) { FILL(0x00000015) KEEP(*(.text.entry)) *(.text .text.*) } > PROGRAM
 .rodata : ALIGN(4) { *(.rodata .rodata.*) } > PROGRAM
 .data : ALIGN(4) { __data_start = .; *(.data .data.* .sdata .sdata.*) __data_end = .; } > PROGRAM
 __data_source = LOADADDR(.data);
 .bss (NOLOAD) : ALIGN(32) { __bss_start = .; *(.bss .bss.* .sbss .sbss.* COMMON)
    __bss_end = .; } > PROGRAM
 .noinit (NOLOAD) : ALIGN(8) { *(.noinit .noinit.*) } > PROGRAM
 __program_end = .;
 __heap_start = ALIGN(8); __heap_end = ORIGIN(PROGRAM) + LENGTH(PROGRAM);
 .stack (NOLOAD) : { __stack_bottom = .; . += LENGTH(STACK); __stack_top = .; } > STACK
 /DISCARD/ : { *(.eh_frame*) *(.comment) *(.note*) }
}
ASSERT(__heap_end - __heap_start >= 64K, "less than 64 KB left for the heap")
__program_start = ORIGIN(PROGRAM);
/* What the debug link does not let anyone write (the SDK's debug.c): all of it. */
__app_window_start = ORIGIN(PROGRAM); __app_window_end = ORIGIN(STACK) + LENGTH(STACK);
/* Ranges of the SDK's own memory map, which its code asks about: none here. */
__extra_bss_start = __bss_end; __extra_bss_end = __bss_end;
__display_dma_start = 0; __display_dma_end = 0;
__extra_ram_start = 0; __extra_ram_end = 0;
__large_buffer_start = 0; __large_buffer_end = 0;
__jpeg_buffer_start = 0; __jpeg_buffer_end = 0;
