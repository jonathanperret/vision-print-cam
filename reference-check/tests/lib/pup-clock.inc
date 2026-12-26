# The power chip's clock and alarm (docs/hardware/camera/power.md, "The clock", "Alarm",
# "The bus"), over pm_xfer of pm.inc. Call with l.jal; they return with l.jr r9.
# They use r3..r6 and the stack, and keep r20 and up.

# pup_read32: r3 = command (e0: the clock, 50: the alarm); returns r3 = the four bytes, high first.
pup_read32:
    l.addi  r1, r1, -16
    l.sw    0(r1), r9
    l.sw    4(r1), r5
    l.sw    8(r1), r6
    l.sw    12(r1), r3                 # the command
    SETBITS 0x88e0, 0x100              # selected
    l.lwz   r3, 12(r1)
    l.jal   pm_xfer                    # the command
    l.nop
    l.ori   r5, r0, 0
    l.ori   r6, r0, 4
1:  l.ori   r3, r0, 0                  # to read a byte, send 0
    l.jal   pm_xfer
    l.nop
    l.slli  r5, r5, 8
    l.andi  r3, r3, 0xff
    l.or    r5, r5, r3
    l.addi  r6, r6, -1
    l.sfnei r6, 0
    l.bf    1b
    l.nop
    CLRBITS 0x88e0, 0x100              # done
    l.or    r3, r5, r0
    l.lwz   r5, 4(r1)
    l.lwz   r6, 8(r1)
    l.lwz   r9, 0(r1)
    l.addi  r1, r1, 16
    l.jr    r9
    l.nop

# pup_write32: r3 = command (f0: set the clock, 51: set the alarm), r4 = the value, high byte first.
pup_write32:
    l.addi  r1, r1, -16
    l.sw    0(r1), r9
    l.sw    4(r1), r5
    l.sw    8(r1), r6
    l.sw    12(r1), r3                 # the command
    l.or    r5, r4, r0                 # the value
    SETBITS 0x88e0, 0x100              # selected
    l.lwz   r3, 12(r1)
    l.jal   pm_xfer                    # the command
    l.nop
    l.ori   r6, r0, 4
1:  l.srli  r3, r5, 24
    l.jal   pm_xfer
    l.nop
    l.slli  r5, r5, 8
    l.addi  r6, r6, -1
    l.sfnei r6, 0
    l.bf    1b
    l.nop
    CLRBITS 0x88e0, 0x100              # done
    l.lwz   r5, 4(r1)
    l.lwz   r6, 8(r1)
    l.lwz   r9, 0(r1)
    l.addi  r1, r1, 16
    l.jr    r9
    l.nop
