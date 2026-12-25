/* The functions that run from on-chip RAM, copied there by apx::internal::load(). Made by emu/cli/src/bin/code-order.rs: see there. */
MEMORY { INTERNAL (rwx) : ORIGIN = 0x3500, LENGTH = 6144 }
SECTIONS {
 .internal : ALIGN(16) {
  __internal_start = .;
  *(.text._RNvMNtCs*_11windup_core4gameNtB2_3Car4fits)
  *(.text._RNvMNtCs*_11windup_core4gameNtB2_3Car4roll)
  *(.text._RNvMNtCs*_3apx5soundNtB2_5Synth3mix.constprop.0)
  *(.text._RNvMs_NtCs*_10drive_core7keyiconNtB4_4Icon11from_marker)
  *(.text._RNvMs_NtCs*_11windup_core4drawNtB4_4View4wall)
  *(.text._RNvNtCs*_10drive_core5fixed3cos)
  *(.text._RNvNtCs*_10drive_core5fixed3sin)
  *(.text._RNvNtCs*_10drive_core5fixed7heading)
  *(.text._RNvNtCs*_3apx9multikeys7reading)
  *(.text._RNvXs0_NtCs*_11windup_core4drawNtB5_4LineNtNtCs*_4core3fmt5Write9write_str)
  . = ALIGN(16); __internal_end = .;
 } > INTERNAL AT> PROGRAM
__internal_source = LOADADDR(.internal);
} INSERT AFTER .rodata;
