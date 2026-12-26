# The power chip over its bus (docs/hardware/camera/power.md: "The bus", "Turning
# on"). Routines return with l.jr r9 and are called with l.jal. The bus routines
# keep r9 on the stack. Uses r3..r5 and the stack (r1).

# pm_xfer: r3 = byte to send; r3 = the byte read back. Uses r4.
pm_xfer:
    l.mtspr r0, r3, 0x88ec            # write the byte
1:  l.mfspr r4, r0, 0x88e0
    l.andi  r4, r4, 0x8               # bit 3: busy
    l.sfnei r4, 0
    l.bf    1b
    l.nop
    l.mfspr r3, r0, 0x88ec            # the answer
    l.jr    r9
    l.nop

# pm_write: r3 = register, r4 = value. Command = register + 1, then the value.
pm_write:
    l.addi  r1, r1, -16
    l.sw    0(r1), r9
    l.sw    4(r1), r3
    l.sw    8(r1), r4
    SETBITS 0x88e0, 0x100             # selected (bit 8)
    l.lwz   r3, 4(r1)
    l.addi  r3, r3, 1
    l.jal   pm_xfer
    l.nop
    l.lwz   r3, 8(r1)
    l.jal   pm_xfer
    l.nop
    CLRBITS 0x88e0, 0x100             # done
    l.lwz   r9, 0(r1)
    l.addi  r1, r1, 16
    l.jr    r9
    l.nop

# pm_read: r3 = register; r3 = its value. Command = register, then a 0 byte.
pm_read:
    l.addi  r1, r1, -8
    l.sw    0(r1), r9
    l.sw    4(r1), r3
    SETBITS 0x88e0, 0x100
    l.lwz   r3, 4(r1)
    l.jal   pm_xfer                   # r3 = register (command)
    l.nop
    l.ori   r3, r0, 0
    l.jal   pm_xfer                   # r3 = the value
    l.nop
    l.sw    4(r1), r3                 # keep the value across the clear
    CLRBITS 0x88e0, 0x100
    l.lwz   r3, 4(r1)
    l.lwz   r9, 0(r1)
    l.addi  r1, r1, 8
    l.jr    r9
    l.nop

# pm_bus_open: the bus's clock gate (bit 17 of 0x8840), and bit 6 of 0x88e0, once.
pm_bus_open:
    CLRBITS 0x8840, 0x20000
    SETBITS 0x88e0, 0x40
    l.jr    r9
    l.nop

# pm_on: the steps of power.md "Turning on" that a camera needs for its screen:
# steps 1 to 7 (the sensors' and the microphone's steps 8 to 10 are not here).
# The bus is opened first, as the "Bus" section says (see the test for the other order).
pm_on:
    l.addi  r1, r1, -4
    l.sw    0(r1), r9
    PIN_OUT 0, 9, 0                   # step 1: PA9 (print head strobe) low, an output
    PIN_OUT 1, 6, 0                   #         PB6 (print head supply) low, an output
    l.jal   pm_bus_open               # the bus (step 2 and the "Bus" section)
    l.nop
    l.ori   r3, r0, 0x40
    l.ori   r4, r0, 0x06
    l.jal   pm_write                  # step 3: 40 = 06, keeps the camera on
    l.nop
    l.ori   r3, r0, 0x42
    l.ori   r4, r0, 0xe0
    l.jal   pm_write                  # step 4: 42 = e0, 44 = 00
    l.nop
    l.ori   r3, r0, 0x44
    l.ori   r4, r0, 0x00
    l.jal   pm_write
    l.nop
    l.ori   r3, r0, 0x58              # step 5: bit 3 of 58; bit 4 of 40; 5a = 08
    l.jal   pm_read
    l.nop
    l.ori   r4, r3, 0x08
    l.ori   r3, r0, 0x58
    l.jal   pm_write
    l.nop
    l.ori   r3, r0, 0x40
    l.jal   pm_read
    l.nop
    l.ori   r4, r3, 0x10
    l.ori   r3, r0, 0x40
    l.jal   pm_write
    l.nop
    l.ori   r3, r0, 0x5a
    l.ori   r4, r0, 0x08
    l.jal   pm_write
    l.nop
    SETSPR  0x88e0, 0x240             # step 6: the bus's registers (bit 6 kept)
    SETSPR  0x88e4, 7                 # clear a pending alarm
    l.ori   r3, r0, 0x42              # step 7: bits 7:5 of 42; 54 = 01, then bit 5 of 54
    l.jal   pm_read
    l.nop
    l.ori   r4, r3, 0xe0
    l.ori   r3, r0, 0x42
    l.jal   pm_write
    l.nop
    l.ori   r3, r0, 0x54
    l.ori   r4, r0, 0x01
    l.jal   pm_write
    l.nop
    l.ori   r3, r0, 0x54
    l.jal   pm_read
    l.nop
    l.ori   r4, r3, 0x20
    l.ori   r3, r0, 0x54
    l.jal   pm_write
    l.nop
    l.lwz   r9, 0(r1)
    l.addi  r1, r1, 4
    l.jr    r9
    l.nop

# pm_backlight_on: bit 6 of register 54 (power.md, "Lamp and status LED"; screen.md, "Backlight").
pm_backlight_on:
    l.addi  r1, r1, -4
    l.sw    0(r1), r9
    l.ori   r3, r0, 0x54
    l.jal   pm_read
    l.nop
    l.ori   r4, r3, 0x40
    l.ori   r3, r0, 0x54
    l.jal   pm_write
    l.nop
    l.lwz   r9, 0(r1)
    l.addi  r1, r1, 4
    l.jr    r9
    l.nop
