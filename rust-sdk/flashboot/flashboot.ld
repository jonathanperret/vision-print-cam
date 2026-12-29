/* apx.ld moved up: the program that is loaded has everything below 0x02340000. */
ENTRY(_start)
MEMORY { PROGRAM (rwx) : ORIGIN = 0x02380000, LENGTH = 256K
         PICTURES (rw) : ORIGIN = 0x02340000, LENGTH = 256K
         CHOOSER (rx) : ORIGIN = 0x02010418, LENGTH = 0x5e8
         REHEARSAL (rx) : ORIGIN = 0x02010c00, LENGTH = 0x200
         STACK (rw) : ORIGIN = 0x023c0000, LENGTH = 64K }
SECTIONS {
 /* The first instructions and the chooser run where the BootROM puts them: flash 0x12618. This program is in two parts, flash 0x003000..0x012000 and 0x013000..0x01e000
  * (tools/flash_image.py; the flash from 0x2200 on goes to 0x02000000). */
 .chooser : ALIGN(4) { KEEP(*(.chooser)) } > CHOOSER
 .rehearsal : ALIGN(4) { KEEP(*(.rehearsal)) } > REHEARSAL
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
 .pictures (NOLOAD) : { *(.pictures) } > PICTURES
 .stack (NOLOAD) : { __stack_bottom = .; . += LENGTH(STACK); __stack_top = .; } > STACK
 /DISCARD/ : { *(.eh_frame*) *(.comment) *(.note*) }
}
ASSERT(__blob_end - __blob <= 0xf000 + 0xaff0, "larger than its two parts of the flash")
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
