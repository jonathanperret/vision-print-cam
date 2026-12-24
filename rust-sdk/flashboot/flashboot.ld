/* apx.ld moved up: the program that is loaded has everything below 0x02380000. */
ENTRY(_start)
MEMORY { PROGRAM (rwx) : ORIGIN = 0x02380000, LENGTH = 256K
         BOOT (rx) : ORIGIN = 0x02036398, LENGTH = 256
         STACK (rw) : ORIGIN = 0x023c0000, LENGTH = 64K }
SECTIONS {
 /* Where the stock start-up's first call goes (flash 0x38598). The rest of this program lies behind it in the flash. */
 .prologue : ALIGN(4) { KEEP(*(.prologue)) } > BOOT
 __blob_source = ORIGIN(BOOT) + SIZEOF(.prologue);
 .text : ALIGN(4) { FILL(0x00000015) KEEP(*(.text.entry)) *(.text .text.*) } > PROGRAM
 .rodata : ALIGN(4) { *(.rodata .rodata.*) } > PROGRAM
 .data : ALIGN(4) { __data_start = .; *(.data .data.* .sdata .sdata.*) __data_end = .; } > PROGRAM
 __data_source = LOADADDR(.data);
 .bss (NOLOAD) : ALIGN(32) { __bss_start = .; *(.bss .bss.* .sbss .sbss.* COMMON)
    __bss_end = .; } > PROGRAM
 .noinit (NOLOAD) : ALIGN(8) { *(.noinit .noinit.*) } > PROGRAM
 __program_end = .;
 __blob = ORIGIN(PROGRAM); __blob_end = ALIGN(__data_end, 4);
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
