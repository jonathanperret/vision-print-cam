/* The functions that run from on-chip RAM, copied there by apx::internal::load(). Made by emu/cli/src/bin/code-order.rs: see there. */
MEMORY { INTERNAL (rwx) : ORIGIN = 0x3500, LENGTH = 6912 }
SECTIONS {
 .internal : ALIGN(16) {
  __internal_start = .;
  *(.text._RNvMNtCs*_10drive_core6rasterNtB2_6Raster4fill)
  *(.text._RNvMNtCs*_3apx4timeNtB2_7Instant11ticks_since)
  *(.text._RNvMs0_NtCs*_10drive_core6renderNtB5_3Pen4post)
  *(.text._RNvMs0_NtCs*_10drive_core6renderNtB5_3Pen5shell)
  *(.text._RNvNtCs*_10drive_core3map13heading_ahead)
  *(.text._RNvNtCs*_10drive_core3map2on)
  *(.text._RNvNtCs*_10drive_core3map5go_on)
  *(.text._RNvNtCs*_10drive_core3map7corners)
  *(.text._RNvNtCs*_10drive_core3map7objects)
  *(.text._RNvNtCs*_10drive_core5fixed3sin)
  *(.text._RNvNtCs*_10drive_core6raster4edge)
  *(.text._RNvNtCs*_10drive_core6render5place)
  . = ALIGN(16); __internal_end = .;
 } > INTERNAL AT> PROGRAM
__internal_source = LOADADDR(.internal);
} INSERT AFTER .rodata;
