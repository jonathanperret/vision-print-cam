# The image sensors, as docs/hardware/camera/sensors.md "Pins and clock" and
# "Start" give them, with power.md "Turning on" (steps 8 and 9) and the chip's
# supplies (clocks-power.md). Needs pm.inc (pm_on), vpc.inc (delay_ms, timer0_start),
# sj-i2c.inc and sj-flags.inc. Calls: l.jal, return with l.jr r9. Uses r3..r9 and the stack.
# r24: flag word of the test (bits in sj-flags.inc).

# sj_wait_ms: r3 = milliseconds, in pieces of 300 (delay_ms cannot count past
# half a second: the timer's counter turns over then). Uses r3..r6, r9.
sj_wait_ms:
    l.addi  r1, r1, -8
    l.sw    0(r1), r9
    l.sw    4(r1), r3
1:  l.lwz   r3, 4(r1)
    l.sfgtui r3, 300
    l.bnf   2f
    l.nop
    l.ori   r3, r0, 300
    l.jal   delay_ms
    l.nop
    l.lwz   r4, 4(r1)
    l.addi  r4, r4, -300
    l.sw    4(r1), r4
    l.j     1b
    l.nop
2:  l.lwz   r3, 4(r1)
    l.jal   delay_ms
    l.nop
    l.lwz   r9, 0(r1)
    l.addi  r1, r1, 8
    l.jr    r9
    l.nop

# sj_supplies: power.md "Turning on" steps 1 to 7 (pm_on), then steps 8 and 9: the
# analog supplies, and selector 0 (the sensors' supply) at level 10, which must be
# on 525 ms before a sensor answers (M, Julien Dorra). The wait is 525 ms here.
sj_supplies:
    l.addi  r1, r1, -4
    l.sw    0(r1), r9
    CLRBITS 0x8868, 0x20              # selector 0 off, as after power-up (the emulator starts it on)
    l.jal   pm_on
    l.nop
    SETBITS 0x8868, 0x8000            # step 8: bit 15 on, bits 14:13 = 2, 40 ms
    CLRBITS 0x8868, 0x6000
    SETBITS 0x8868, 0x4000
    l.ori   r3, r0, 40
    l.jal   sj_wait_ms
    l.nop
    IFFLAG  F_NOSEL0, 1f
    CLRBITS 0x8868, 0x1f              # step 9: bits 4:0 = 10, then bit 5 on
    SETBITS 0x8868, 0x10
    SETBITS 0x8868, 0x20
1:  l.ori   r3, r0, 525
    IFNOTFLAG F_SHORT, 2f
    l.ori   r3, r0, 100
2:  l.jal   sj_wait_ms
    l.nop
    l.lwz   r9, 0(r1)
    l.addi  r1, r1, 4
    l.jr    r9
    l.nop

# SJ_PINS: the sensor's pins: data and sync PD2-9, 11, 12, 14 inputs (sensors.md),
# the clock PD10 an output (gpio.md selector 15 sets the function). Each one is also
# marked in use (gpio.md, "A pin of a peripheral"). Uses r3, r4.
.macro SJ_PINS
    SETBITS 0x838c, 0x5ffc
    SETBITS 0x810c, 0x5ffc
    CLRBITS 0x804c, 0x400             # PD10 output
    SETBITS 0x804c, 0x5bfc            # data and sync inputs
.endm

# sj_clock: r3 = the sensor clock's field (288 MHz / f - 1: 0x11 for 16 MHz, 0x0b for 24).
# Sets PD10's selector, the clock's source bit and divider (sensors.md "Clock").
# Not run with F_NOCLOCK. Uses r3..r6, r9.
sj_clock:
    l.addi  r1, r1, -8
    l.sw    0(r1), r9
    l.sw    4(r1), r3
    IFFLAG  F_NOCLOCK, 1f
    CLRBITS 0x8850, 0x04000000        # bit 26: clear, then set
    SETBITS 0x8850, 0x04000000
    CLRBITS 0x8348, 0xc00             # selector 15 (bits 11:10) = 2: sensor clock on PD10
    SETBITS 0x8348, 0x800
    CLRBITS 0x8848, 0x20              # bit 5 clear
    CLRBITS 0x884c, 0x1f00            # bits 12:8 = 288 MHz / f - 1
    l.lwz   r4, 4(r1)
    l.slli  r4, r4, 8
    l.mfspr r3, r0, 0x884c
    l.or    r3, r3, r4
    l.mtspr r0, r3, 0x884c
1:  l.lwz   r9, 0(r1)
    l.addi  r1, r1, 8
    l.jr    r9
    l.nop

# sj_index0: sensors.md "Start" steps 2 and 3 for index 0 (the front lens): its
# power-down line PD1 (active high) and the selfie's line (0x8868 bit 12). Then the
# clock at 16 MHz, I2C at 200 kHz with a stop, 20 ms. Uses r3..r9.
sj_index0:
    l.addi  r1, r1, -4
    l.sw    0(r1), r9
    SETBITS 0x8868, 0x1000            # bit 12 on: selfie lens down
    l.ori   r3, r0, 50
    l.jal   sj_wait_ms
    l.nop
    PIN_OUT 3, 1, 0                   # PD1 an output, low
    l.ori   r3, r0, 50
    l.jal   sj_wait_ms
    l.nop
    SETBITS 0x800c, 0x2               # PD1 high
    l.ori   r3, r0, 20
    l.jal   sj_wait_ms
    l.nop
    CLRBITS 0x800c, 0x2               # PD1 low
    l.ori   r3, r0, 50
    l.jal   sj_wait_ms
    l.nop
    SJ_PINS
    l.ori   r3, r0, 0x11              # 16 MHz
    l.jal   sj_clock
    l.nop
    l.jal   i2c_init
    l.nop
    l.jal   i2c_stop                  # a stop on the bus
    l.nop
    l.ori   r3, r0, 20
    l.jal   sj_wait_ms
    l.nop
    l.lwz   r9, 0(r1)
    l.addi  r1, r1, 4
    l.jr    r9
    l.nop

# sj_table_write: writes the 349 pairs of sj-table.inc in order (sensors.md step 6), with
# a wait of 10 ms after the first. Returns r3 = pairs not acknowledged. Uses r3..r9,
# r25..r27 (the sensor's table pointer, its end, the count).
sj_table_write:
    l.addi  r1, r1, -4
    l.sw    0(r1), r9
    l.ori   r27, r0, 0
    l.movhi r25, hi(sj_table)
    l.ori   r25, r25, lo(sj_table)
    l.movhi r26, hi(sj_table_end)
    l.ori   r26, r26, lo(sj_table_end)
2:  l.sfgeu r25, r26
    l.bf    3f
    l.nop
    l.ori   r3, r0, 0x42
    l.lbz   r4, 0(r25)
    l.lbz   r5, 1(r25)
    l.jal   i2c_write_reg
    l.nop
    l.sfeqi r3, 0
    l.bf    4f
    l.nop
    l.addi  r27, r27, 1
4:  l.movhi r4, hi(sj_table)
    l.ori   r4, r4, lo(sj_table)
    l.sfeq  r25, r4                   # the first pair?
    l.addi  r25, r25, 2
    l.bnf   5f
    l.nop
    l.ori   r3, r0, 10
    l.jal   sj_wait_ms
    l.nop
5:  l.j     2b
    l.nop
3:  l.ori   r3, r27, 0
    l.lwz   r9, 0(r1)
    l.addi  r1, r1, 4
    l.jr    r9
    l.nop
