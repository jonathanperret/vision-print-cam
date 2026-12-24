/* The functions that run from on-chip RAM, copied there by apx::internal::load(). Made by emu/cli/src/bin/code-order.rs: see there. */
MEMORY { INTERNAL (rwx) : ORIGIN = 0x3500, LENGTH = 6912 }
SECTIONS {
 .internal : ALIGN(16) {
  __internal_start = .;
  *(.text._RNCNvNtCs*_3apx5sound4pump0B5_.constprop.0)
  *(.text._RNvCs*_3apx7service)
  *(.text._RNvMNtCs*_10drive_core6rasterNtB2_6Raster4fill)
  *(.text._RNvMNtCs*_11windup_core4gameNtB2_3Car4roll)
  *(.text._RNvMNtCs*_11windup_core4gameNtB2_3Car5speed)
  *(.text._RNvMNtCs*_3apx5soundNtB2_5Synth3mix.constprop.0)
  *(.text._RNvMs1_NtCs*_11windup_core4drawNtB5_4Line3str)
  *(.text._RNvMs_NtCs*_10drive_core7keyiconNtB4_4Icon11from_marker)
  *(.text._RNvMs_NtCs*_11windup_core4drawNtB4_4View4disc)
  *(.text._RNvNtCs*_10drive_core5fixed3cos)
  *(.text._RNvNtCs*_10drive_core5fixed3sin)
  *(.text._RNvNtCs*_10drive_core5fixed7heading)
  . = ALIGN(16); __internal_end = .;
 } > INTERNAL AT> PROGRAM
__internal_source = LOADADDR(.internal);
} INSERT AFTER .rodata;
