/* The receiver runs at the top of the RAM, where no program but the launcher has anything in its file (../apx/apx.ld): what it takes may go anywhere
 * below. The computer writes it there while another program still runs, so its file is in two parts:
 *
 *   0x023e9000  LOW     32K  8 KB that programs leave alone, then the bottom of the running program's stack: the computer looks first whether
 *                            that was ever used
 *   0x023f1000  WORK    32K  the rest of that stack: only variables and a stack, once that program is over
 *   0x023f9000  HIGH    28K  the launcher's kernel, which a running program needs only to go back to the launcher */
ENTRY(_start)
MEMORY { LOW (rwx) : ORIGIN = 0x023e9000, LENGTH = 32K
         WORK (rw) : ORIGIN = 0x023f1000, LENGTH = 16K
         STACK (rw) : ORIGIN = 0x023f5000, LENGTH = 16K
         HIGH (rwx) : ORIGIN = 0x023f9000, LENGTH = 28K }
SECTIONS {
 .high : ALIGN(4) { *libcore*:*(.text .text.*) *libcompiler_builtins*:*(.text .text.*)
    *(.text.*exception* .text.*console* .text.*rt_start* .text.*usb5debug* .text.*3spr* .text.*jt52952pm* .text.*4keys* .text.*4gpio* .text.*5clock* .text.*3end* .text.*4time*) } > HIGH
 .text : ALIGN(4) { FILL(0x00000015) KEEP(*(.text.entry)) *(.text .text.*) } > LOW
 .rodata : ALIGN(4) { *(.rodata .rodata.*) } > HIGH
 .data : ALIGN(4) { __data_start = .; *(.data .data.* .sdata .sdata.*) . = ALIGN(4); __data_end = .; } > HIGH
 __data_source = LOADADDR(.data);
 .bss (NOLOAD) : ALIGN(32) { __bss_start = .; *(.bss .bss.* .sbss .sbss.* COMMON)
    __bss_end = .; } > WORK
 .noinit (NOLOAD) : ALIGN(8) { *(.noinit .noinit.*) } > WORK
 __program_end = .;
 __heap_start = ALIGN(8); __heap_end = ORIGIN(WORK) + LENGTH(WORK);
 .stack (NOLOAD) : { __stack_bottom = .; . += LENGTH(STACK); __stack_top = .; } > STACK
 /DISCARD/ : { *(.eh_frame*) *(.comment) *(.note*) }
}
__program_start = ORIGIN(LOW);
