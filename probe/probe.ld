ENTRY(_start)
SECTIONS {
 . = 0x2000;
 .text : { KEEP(*(.text.entry)) *(.text .text.*) }
 .rodata : { *(.rodata .rodata.*) }
 .data : { *(.data .data.* .sdata .sdata.*) }
 .bss (NOLOAD) : { *(.bss .bss.* .sbss .sbss.* COMMON) }
 /DISCARD/ : { *(.eh_frame*) *(.comment) *(.note*) }
}
ASSERT(SIZEOF(.rodata) == 0 && SIZEOF(.data) == 0 && SIZEOF(.bss) == 0, "the probe must not use data")
ASSERT(SIZEOF(.text) <= 0x800, "the probe must stay well below its stack")
