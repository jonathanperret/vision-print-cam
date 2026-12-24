/* Where our Rust programs are in the RAM: the only linker script they need (-T../apx/apx.ld). The launcher has its own.
 *
 *   0x02000000  BUFFERS  1536K  .screen_buffer, .large_buffer, the display driver's memory, the heap
 *   0x02180000  PROGRAM  2440K  code, constants, variables: all that is in the program's file, and what is cleared when it starts;
 *                               then .jpeg_buffer
 *   0x023e2000  STACK      64K
 *   0x023f2000                  the card launcher's kernel, which stays there and brings the launcher back when the program ends
 *                               (../launcher/README.md): not ours to touch
 *
 * PROGRAM starts where it does so that a program also fits in a video clip, which fills the RAM from 0x02151e08 (re/video/mkcodelaunch.py).
 *
 * A Rust static put in .screen_buffer, .large_buffer or .jpeg_buffer (the names are the SDK's, any big buffer can go there) starts with
 * whatever was in the RAM, whatever its initial value says. If the link says BUFFERS is full, .jpeg_buffer has the room that the program
 * leaves. tools/program_file.py leaves out of the file, and does not have cleared, .buffers, .jpeg_buffer, .heap, .stack and .noinit. */
ENTRY(_start)
MEMORY { BUFFERS (rw) : ORIGIN = 0x02000000, LENGTH = 1536K
         PROGRAM (rwx) : ORIGIN = 0x02180000, LENGTH = 2440K
         STACK (rw) : ORIGIN = 0x023e2000, LENGTH = 64K }
SECTIONS {
 .text : ALIGN(4) { FILL(0x00000015) KEEP(*(.text.entry)) *(.text .text.*) } > PROGRAM
 .rodata : ALIGN(4) { *(.rodata .rodata.*) } > PROGRAM
 .data : ALIGN(4) { __data_start = .; *(.data .data.* .sdata .sdata.*) __data_end = .; } > PROGRAM
 __data_source = LOADADDR(.data);
 .bss (NOLOAD) : ALIGN(32) { __bss_start = .; *(.bss .bss.* .sbss .sbss.* COMMON .extra_bss .extra_bss.*) __bss_end = .; } > PROGRAM
 .noinit (NOLOAD) : ALIGN(8) { *(.noinit .noinit.*) } > PROGRAM
 __program_end = .;
 .jpeg_buffer (NOLOAD) : ALIGN(32) { __more_buffers_start = .; *(.jpeg_buffer .jpeg_buffer.*) . = ALIGN(32); __more_buffers_end = .; } > PROGRAM
 .buffers (NOLOAD) : ALIGN(32) {
    *(.display_dma .screen_buffer .screen_buffer.* .large_buffer .large_buffer.*)
    . = ALIGN(32);
 } > BUFFERS
 .heap (NOLOAD) : ALIGN(8) { __heap_start = .; . += APX_HEAP_SIZE; __heap_end = .; } > BUFFERS
 .stack (NOLOAD) : { __stack_bottom = .; . += LENGTH(STACK); __stack_top = .; } > STACK
 /DISCARD/ : { *(.eh_frame*) *(.comment) *(.note*) }
}
__program_start = ORIGIN(PROGRAM);
__buffers_start = ORIGIN(BUFFERS);
/* What the debug link does not let anyone write (the SDK's debug.c): all of it. */
__app_window_start = ORIGIN(BUFFERS); __app_window_end = ORIGIN(STACK) + LENGTH(STACK);
/* Ranges of the SDK's own memory map, which its code asks about: none here. */
__extra_bss_start = __bss_end; __extra_bss_end = __bss_end;
__display_dma_start = 0; __display_dma_end = 0;
__extra_ram_start = 0; __extra_ram_end = 0;
__large_buffer_start = 0; __large_buffer_end = 0;
__jpeg_buffer_start = 0; __jpeg_buffer_end = 0;
