/* The kernel, linked on its own: any name it does not find in itself stops the link, so nothing it does can depend on the menu.
 * 24 KB at the top of the RAM, below the 32 KB of the stack (../launcher.ld). */
MEMORY { KERNEL (rwx) : ORIGIN = 0x023f2000, LENGTH = 24K }
SECTIONS {
 __kernel_start = ORIGIN(KERNEL);
 .record : { KEEP(*(.record)) } > KERNEL
 .text : { *(.text .text.*) } > KERNEL
 .rodata : ALIGN(4) { *(.rodata .rodata.*) . = ALIGN(4); __kernel_fixed_end = .; } > KERNEL
 .data : ALIGN(4) { *(.data .data.* .sdata .sdata.*) } > KERNEL
 .bss (NOLOAD) : ALIGN(16) { __kernel_variables = .; *(.bss .bss.* .sbss .sbss.* COMMON) . = ALIGN(16); __kernel_end = .; } > KERNEL
 /DISCARD/ : { *(.eh_frame*) *(.comment) *(.note*) }
}
ASSERT(SIZEOF(.record) == 32, "the record is not at the kernel's first byte (src/record.rs)")
ASSERT(SIZEOF(.data) == 0, "a variable of the kernel does not start as zero: kernel_return only clears them")
