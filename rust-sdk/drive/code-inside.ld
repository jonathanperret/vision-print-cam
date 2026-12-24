/* The functions that run from on-chip RAM, copied there by apx::internal::load(). Made by emu/cli/src/bin/code-order.rs: see there. */
MEMORY { INTERNAL (rwx) : ORIGIN = 0x5000, LENGTH = 8192 }
SECTIONS {
 .internal : ALIGN(16) {
  __internal_start = .;
  *(.text._RNCNvCs*_9vpc_drive4mains_0B3_)
  *(.text._RNvMNtCs*_10drive_core6rasterNtB2_6Raster4fill)
  *(.text._RNvMNtCs*_10drive_core6renderNtB2_5Frame5moved)
  *(.text._RNvMNtCs*_3apx4timeNtB2_7Instant11ticks_since)
  *(.text._RNvMs0_NtCs*_10drive_core6renderNtB5_3Pen4disc)
  *(.text._RNvMs0_NtCs*_10drive_core6renderNtB5_3Pen5block)
  *(.text._RNvMs0_NtCs*_10drive_core6renderNtB5_3Pen5shell)
  *(.text._RNvNtCs*_10drive_core3map5ahead)
  *(.text._RNvNtCs*_10drive_core3map7corners)
  *(.text._RNvNtCs*_10drive_core3map7tile_at)
  *(.text._RNvNtCs*_10drive_core5fixed3sin)
  *(.text._RNvNtCs*_10drive_core5fixed7heading)
  *(.text._RNvNtCs*_10drive_core6raster4edge)
  *(.text._RNvNtCs*_10drive_core6render5place)
  *(.text._RNvXs4_NtCs*_10drive_core3hudNtB5_4LineNtNtCs*_4core3fmt5Write9write_str)
  . = ALIGN(16); __internal_end = .;
 } > INTERNAL AT> PROGRAM
__internal_source = LOADADDR(.internal);
} INSERT AFTER .rodata;
