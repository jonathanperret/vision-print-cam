/* The kernel, linked on its own: any name it does not find in itself stops the link, so nothing it does can depend on the menu.
 * 28 KB at the very top of the RAM, above the stack (../launcher.ld). */
/* LOADER: what brings the camera application back from the flash, and the message meanwhile (src/flash.rs, src/screen.rs), for which the kernel has no
 * room. Only the camera application puts it in the RAM, when it starts a program: 8 KB at the bottom of what was the stack's 64 KB
 * (../../apx/apx.ld). The kernel looks at its checksum before it goes there. */
MEMORY { KERNEL (rwx) : ORIGIN = 0x023f9000, LENGTH = 28K
         LOADER (rx) : ORIGIN = 0x023e9000, LENGTH = 8K }
SECTIONS {
 .loader : { __loader_start = .;
    *(.text.*launcher_kernel5flash*) *(.text.*launcher_kernel6screen*) *(.text.*launcher_kernel3app*from_memory*)
    . = ALIGN(4); __loader_end = .; } > LOADER
 __kernel_start = ORIGIN(KERNEL);
 .record : { KEEP(*(.record)) } > KERNEL
 .text : { *(.text .text.*) } > KERNEL
 .rodata : ALIGN(4) { *(.rodata .rodata.*) . = ALIGN(4); __kernel_fixed_end = .; } > KERNEL
 .data : ALIGN(4) { *(.data .data.* .sdata .sdata.*) } > KERNEL
 .bss (NOLOAD) : ALIGN(16) { __kernel_variables = .; *(.bss .bss.* .sbss .sbss.* COMMON) . = ALIGN(16); __kernel_end = .; } > KERNEL
 /DISCARD/ : { *(.eh_frame*) *(.comment) *(.note*) }
}
ASSERT(__kernel_end - __kernel_variables >= 1800, "a message does not fit over the variables (src/record.rs)")
ASSERT(SIZEOF(.record) == 32, "the record is not at the kernel's first byte (src/record.rs)")
ASSERT(SIZEOF(.data) == 0, "a variable of the kernel does not start as zero: kernel_return only clears them")
