/* The functions that run from on-chip RAM, copied there by apx::internal::load(). Made by emu/cli/src/bin/code-order.rs: see there. */
MEMORY { INTERNAL (rwx) : ORIGIN = 0x3500, LENGTH = 6912 }
SECTIONS {
 .internal : ALIGN(16) {
  __internal_start = .;
  *(.text._RINvNtCs*_6jt52955cache10each_blockNCNvB2_5clean0EB4_)
  *(.text._RNvMNtCs*_10drive_core6rasterNtB2_6Raster4fill)
  *(.text._RNvMNtCs*_11windup_core4gameNtB2_3Car4fits)
  *(.text._RNvMNtCs*_11windup_core4gameNtB2_3Car5speed)
  *(.text._RNvMNtCs*_3apx5soundNtB2_5Synth3mix.constprop.0)
  *(.text._RNvMs1_NtCs*_11windup_core4drawNtB5_4Line3str)
  *(.text._RNvMs_NtCs*_10drive_core7keyiconNtB4_4Icon11from_marker)
  *(.text._RNvNtCs*_10drive_core5fixed3cos)
  *(.text._RNvNtCs*_10drive_core5fixed3sin)
  *(.text._RNvNtCs*_10drive_core5fixed7heading)
  *(.text._RNvNtCs*_10drive_core6raster4edge)
  *(.text._RNvNtCs*_10drive_core6raster4rect)
  *(.text._RNvNtCs*_3apx9multikeys12next_reading)
  *(.text._RNvNtCs*_6jt52955cache5clean)
  *(.text._RNvNtCs*_6jt52957service3run)
  *(.text._RNvNtCs*_6jt52957service4main)
  *(.text._RNvNtNtCs*_6jt52955audio7speaker5ready)
  *(.text._RNvXs0_NtCs*_11windup_core4drawNtB5_4LineNtNtCs*_4core3fmt5Write9write_str)
  *(.text._RNvXs8_NtNtNtCs*_4core3fmt3num3impmNtB9_7Display3fmt)
  . = ALIGN(16); __internal_end = .;
 } > INTERNAL AT> PROGRAM
__internal_source = LOADADDR(.internal);
} INSERT AFTER .rodata;
