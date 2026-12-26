# The print head and the motor, macros (docs/hardware/camera/printer.md). Included before
# the program's code. The routines are in pup-head-routines.inc (included after it).
# Pins: PA9 strobe (level 0x8000 bit 9), PB6 supply (0x8004 bit 6), PB5 latch (0x8004 bit 5),
# PD13 clock and PD15 data (0x800c bits 13, 15), motor PD0 (0x800c bit 0), PE10 and PE11
# (0x8010 bits 10, 11), PA3 (0x8000 bit 3).

# Steps 1 to 4 of "A job": the head is off, its pins are set, PB6 on, the shift register's
# pins low, then 833 us. Uses r3, r4. Needs pup-util.inc (WAIT_US).
.macro HEAD_START
    PIN_OUT 0, 9, 0                    # step 1: PA9 low, an output
    CLRBITS 0x8348, 0x7                # the I2C off (bits 2:0 of 0x8348 = 0)
    CLRBITS 0x9094, 0x80               # and bit 7 of 0x9094
    CLRBITS 0x8340, 0x3e0              # step 2: PA7 leaves the UART (selector 2 = 0)
    CLRBITS 0x8100, 0x80               # PA7 not a peripheral's
    CLRBITS 0x8080, 0x80               # PA7 without pulls
    CLRBITS 0x80c0, 0x80
    SETBITS 0x8040, 0x80               # PA7 an input
    SETBITS 0x8080, 0x40               # PA6 an input with pull-up
    SETBITS 0x8040, 0x40
    PIN_OUT 1, 6, 1                    # step 3: PB6 high (the head's supply)
    WAIT_US 83                         # step 4
    PIN_OUT 3, 15, 0                   # PD15, then PD13: outputs, low
    PIN_OUT 3, 13, 0
    WAIT_US 833
.endm

# Step 9 of "A job": PA9 low, motor phases 0, PB6 low, in this order. Uses r3, r4, r9, r20 and
# the stack (it calls motor_set). The I2C and PD13/PD15 are not given back (a gap in the page).
.macro HEAD_STOP
    CLRBITS 0x8000, 0x200              # PA9 low
    l.ori   r20, r0, 0
    l.jal   motor_set
    l.nop
    CLRBITS 0x8004, 0x40               # PB6 low
.endm

# One motor phase: bit bitv of r20 (the nibble) to the pin at level register spr, mask. Uses r3, r4.
.macro PHASE spr, mask, bitv
    l.andi  r4, r20, \bitv
    l.sfeqi r4, 0
    l.bf    1f
    l.nop
    SETBITS \spr, \mask
    l.j     2f
    l.nop
1:  CLRBITS \spr, \mask
2:
.endm
