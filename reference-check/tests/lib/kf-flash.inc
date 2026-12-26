# The SPI flash through its controller (docs/hardware/soc/spi-flash.md: "Set-up",
# "One command"; the commands are camera/flash.md "Commands"; the pins are gpio.md).
# Written by the keys-flash group. Routines are called with l.jal and return with l.jr r9.
# Uses r3..r6 and the stack. r13 counts the waits that timed out (the caller reads it).
#
# Knobs for the mistake tests, given as .set before the .include:
#   KF_NO_PINS      the flash's pins are not routed or set up (selector 5 and 0x8100)
#   KF_GATE_CLOSED  the flash clock gates are closed (bit 20 of 0x8840, bit 3 of 0x8844)

flash_setup:
    l.addi  r1, r1, -4
    l.sw    0(r1), r9
.ifdef KF_GATE_CLOSED
    SETBITS 0x8840, 0x100000          # flash SPI gate closed (bit 20)
    SETBITS 0x8844, 0x8               # flash clock gate closed (bit 3)
.else
    CLRBITS 0x8840, 0x100000          # flash SPI gate open
    CLRBITS 0x8844, 0x8               # flash clock gate open
.endif
    CLRBITS 0x8850, 0xf0000000
    SETBITS 0x8850, 0x30000000        # bits 31:28 = 3 (spi-flash.md, step 1)
.ifdef KF_NO_PINS
    CLRBITS 0x8344, 0x300000          # selector 5 = 0: nowhere (the launch leaves it at 1)
    CLRBITS 0x8100, 0xd00             # PA8, PA10, PA11 back to the program's
.else
    CLRBITS 0x8344, 0x300000
    SETBITS 0x8344, 0x100000          # selector 5 = 1: PA8, PA10, PA11
    SETBITS 0x8000, 0x400             # PA10 (chip select, low selects) high first
    SETBITS 0x8100, 0xd00             # PA8, PA10, PA11 to the peripheral (mask d00)
    SETBITS 0x8380, 0xd00             # in use
    CLRBITS 0x8040, 0xd00             # outputs
.endif
    SETSPR  0x9000, 0x01115005        # control: on, deselected
    SETSPR  0x9004, 0
    SETSPR  0x9008, 0
    SETSPR  0x900c, 0
    SETSPR  0x9244, 0x03ff0000        # set-up value (spi-flash.md, step 4)
    SETSPR  0x9248, 0
    SETSPR  0x924c, 5                 # divider: 6 MHz
    SETSPR  0x9250, 0
    SETSPR  0x9254, 0
    SETSPR  0x9258, 0
    SETSPR  0x925c, 0
    SETSPR  0x9260, 0xffff
    SETSPR  0x9264, 0xffffffff
    SETSPR  0x9268, 0
    SETSPR  0x926c, 0x0fffffff
    SETSPR  0x9270, 0x0fffffff
    SETSPR  0x9274, 0
    SETSPR  0x9278, 0
    SETSPR  0x927c, 0
    l.lwz   r9, 0(r1)
    l.addi  r1, r1, 4
    l.jr    r9
    l.nop

flash_select:                         # chip select low: bit 14 of 0x9000 clear
    CLRBITS 0x9000, 0x4000
    l.jr    r9
    l.nop

flash_deselect:                       # chip select high: bit 14 set; the command ends
    SETBITS 0x9000, 0x4000
    l.jr    r9
    l.nop

# flash_wait: waits for bit 0 of 0x9248 (the byte is done). At most 20000 polls, then r13 + 1.
flash_wait:
    l.movhi r4, hi(20000)
    l.ori   r4, r4, lo(20000)
1:  l.mfspr r6, r0, 0x9248
    l.andi  r6, r6, 1
    l.sfnei r6, 0
    l.bf    2f
    l.nop
    l.addi  r4, r4, -1
    l.sfnei r4, 0
    l.bf    1b
    l.nop
    l.addi  r13, r13, 1               # timed out
2:  l.jr    r9
    l.nop

# flash_put: r3 = a byte to send (control bit 7 clear). Uses r3, r4, r6.
flash_put:
    l.addi  r1, r1, -8
    l.sw    0(r1), r9
    l.sw    4(r1), r3
    CLRBITS 0x9000, 0x80             # send
    l.lwz   r3, 4(r1)
    l.mtspr r0, r3, 0x9250           # the byte
    l.ori   r4, r0, 1
    l.mtspr r0, r4, 0x9244           # start: one byte
    l.jal   flash_wait
    l.nop
    l.lwz   r9, 0(r1)
    l.addi  r1, r1, 8
    l.jr    r9
    l.nop

# flash_get: r3 = the byte received (control bit 7 set; 0xff sent). Uses r3, r4, r6.
flash_get:
    l.addi  r1, r1, -4
    l.sw    0(r1), r9
    SETBITS 0x9000, 0x80             # receive
    l.ori   r3, r0, 0xff
    l.mtspr r0, r3, 0x9250
    l.ori   r4, r0, 1
    l.mtspr r0, r4, 0x9244
    l.jal   flash_wait
    l.nop
    l.mfspr r3, r0, 0x9250
    l.andi  r3, r3, 0xff
    l.lwz   r9, 0(r1)
    l.addi  r1, r1, 4
    l.jr    r9
    l.nop
