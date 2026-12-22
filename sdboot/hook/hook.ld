/* The boot hook, loaded by the BootROM at HOOK_BASE (the header's load address) and entered at hook_entry (the bootstrap's
 * patched call at flash 0x528). Everything the BootROM loads must fit in the flash the stock firmware never writes:
 * 0x1fa000..0x1fffff, 24 KiB (../README.md). .bss and the stack are after it, not loaded. */
ENTRY(hook_entry)
HOOK_BASE = 0x02180000;
HOOK_FLASH_ROOM = 24 * 1024;
SECTIONS {
  . = HOOK_BASE;
  .text : { KEEP(*(.text.entry)) *(.text .text.*) }
  .rodata : { *(.rodata .rodata.*) }
  .data : { *(.data .data.*) *(.sdata .sdata.*) }
  . = ALIGN(512);
  __load_end = .;
  .bss (NOLOAD) : { __bss_start = .; *(.bss .bss.* .sbss .sbss.* COMMON) . = ALIGN(4); __bss_end = .; }
  .stack (NOLOAD) : { . = ALIGN(16); . += 8192; hook_stack_top = .; }
  /DISCARD/ : { *(.comment) *(.note*) *(.eh_frame*) }
}
ASSERT(__load_end - HOOK_BASE <= HOOK_FLASH_ROOM, "the hook does not fit in the 24 KiB at flash 0x1fa000")
ASSERT(hook_stack_top < 0x02200000, "the hook's RAM overlaps what an .apx load expects to be free")
