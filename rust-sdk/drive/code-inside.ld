/* The functions that run from on-chip RAM, copied there by apx::internal::load(). Made by emu/cli/src/bin/code-order.rs: see there. */
MEMORY { INTERNAL (rwx) : ORIGIN = 0x3500, LENGTH = 6144 }
SECTIONS {
 .internal : ALIGN(16) {
  __internal_start = .;
  *(.text._RNCNvCs*_5drive4mains_0B3_)
  *(.text._RNvMNtCs*_10drive_core6rasterNtB2_6Raster4fill)
  *(.text._RNvMNtCs*_10drive_core6renderNtB2_5Frame5moved)
  *(.text._RNvMs0_NtCs*_10drive_core6renderNtB5_3Pen4post)
  *(.text._RNvMs0_NtCs*_10drive_core6renderNtB5_3Pen5block)
  *(.text._RNvMs0_NtCs*_10drive_core6renderNtB5_3Pen5shell)
  *(.text._RNvMs_NtCs*_10drive_core6renderNtB4_7Skyline4sees)
  *(.text._RNvNtCs*_10drive_core3map13heading_ahead)
  *(.text._RNvNtCs*_10drive_core3map5ahead)
  *(.text._RNvNtCs*_10drive_core3map5polys)
  *(.text._RNvNtCs*_10drive_core5fixed3sin)
  *(.text._RNvNtCs*_10drive_core6raster4edge)
  . = ALIGN(16); __internal_end = .;
 } > INTERNAL AT> PROGRAM
__internal_source = LOADADDR(.internal);
} INSERT AFTER .rodata;
